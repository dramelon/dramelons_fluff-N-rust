//! Versioned JSON API (`/v<N>/<site>/...`). A route must be listed with its
//! methods in `www/config/api_allowlist.json` and have a handler here. A
//! route may have `{name}` segments (`/v1/bot/servers/{guild_id}`); the
//! handler gets their values as `Params`, and `?query` values from
//! `query::parse`.

mod about_me;
mod modal_testing;
mod presence;
mod servers;

use std::time::Duration;

use http_body_util::{BodyExt, LengthLimitError, Limited};
use hyper::{
    Method, Request, StatusCode,
    body::Incoming,
    header::{CONTENT_TYPE, ORIGIN},
};
use serde::de::DeserializeOwned;

use crate::web::{
    WebState,
    middleware::{auth::Viewer, cors},
    query,
    response::{self, HttpResponse},
};

/// Largest request body an API accepts. A 5000-character bio needs at most
/// about 30 KiB of JSON.
const MAX_BODY_BYTES: usize = 64 * 1024;
/// Longest time a client may take to send a request body.
const BODY_READ_TIMEOUT: Duration = Duration::from_secs(10);

/// True for paths whose first segment is `v` followed by digits.
pub fn is_versioned_path(path: &str) -> bool {
    path.split('/')
        .nth(1)
        .and_then(|segment| segment.strip_prefix('v'))
        .is_some_and(|version| !version.is_empty() && version.chars().all(|c| c.is_ascii_digit()))
}

pub async fn handle(state: &WebState, viewer: Viewer, request: Request<Incoming>) -> HttpResponse {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();

    // Browsers send `Origin` with every POST. Refuse writes from other
    // websites even when the browser would let them through (CORS only
    // stops the page from reading the answer).
    if method != Method::GET && method != Method::HEAD {
        let foreign_origin = request
            .headers()
            .get(ORIGIN)
            .is_some_and(|origin| !origin.to_str().is_ok_and(cors::is_allowed_origin));
        if foreign_origin {
            eprintln!("Blocked API request from another website: {method} {path}");
            return response::json_error(
                StatusCode::FORBIDDEN,
                "Requests from other websites are not allowed.",
            );
        }
    }

    let Some((route, allowed_methods, params)) = state.config.api.find(&path) else {
        eprintln!("Blocked API request that is not allowlisted: {method} {path}");
        return response::text(StatusCode::NOT_FOUND, "API route is not allowlisted");
    };
    if !allowed_methods
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(method.as_str()))
    {
        eprintln!("Blocked API method that is not allowlisted: {method} {path}");
        return response::text(
            StatusCode::METHOD_NOT_ALLOWED,
            "API method is not allowlisted",
        );
    }

    let query = query::parse(request.uri().query());
    match (&method, route) {
        (&Method::GET, "/v1/root/presence/owner") => presence::owner(state),
        (&Method::GET, "/v1/root/presence/owner/full") => presence::owner_full(state),
        (&Method::GET, "/v1/root/about_me/events") => about_me::events(state),
        (&Method::POST, "/v1/root/about_me/events") => {
            about_me::update_events(state, viewer, request).await
        }
        (&Method::GET, "/v1/root/about_me/calendar") => about_me::calendar(state),
        (&Method::GET, "/v1/root/about_me/config") => about_me::config(state),
        (&Method::POST, "/v1/root/about_me/config") => {
            about_me::update_config(state, viewer, request).await
        }
        (&Method::POST, "/v1/root/modaltesting/respond") => modal_testing::respond(request).await,
        (&Method::GET, "/v1/bot/servers") => servers::list(state, viewer, &query),
        (&Method::GET, "/v1/bot/servers/{guild_id}") => servers::guild(state, viewer, &params),
        (&Method::GET, "/v1/bot/servers/{guild_id}/configs/{command}") => {
            servers::command_config(state, viewer, &params)
        }
        (&Method::POST, "/v1/bot/servers/{guild_id}/configs/{command}") => {
            servers::update_command_config(state, viewer, &params, request).await
        }
        (&Method::GET, "/v1/bot/servers/{guild_id}/configs/theme/preview") => {
            servers::theme_preview_all(state, viewer, &params, &query)
        }
        (&Method::POST, "/v1/bot/servers/{guild_id}/configs/theme/apply") => {
            servers::apply_theme(state, viewer, &params, request).await
        }
        _ => response::text(
            StatusCode::NOT_IMPLEMENTED,
            "This allowlisted API route does not have a handler yet",
        ),
    }
}

/// Reads a JSON request body of at most `MAX_BODY_BYTES` into `T`, or
/// returns the error response to send instead.
async fn read_json<T: DeserializeOwned>(request: Request<Incoming>) -> Result<T, HttpResponse> {
    let is_json = request
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"));
    if !is_json {
        return Err(response::json_error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "The request body must be JSON.",
        ));
    }

    let body = tokio::time::timeout(
        BODY_READ_TIMEOUT,
        Limited::new(request.into_body(), MAX_BODY_BYTES).collect(),
    )
    .await
    .map_err(|_| {
        response::json_error(
            StatusCode::REQUEST_TIMEOUT,
            "The request took too long to send.",
        )
    })?
    .map_err(|error| {
        if error.downcast_ref::<LengthLimitError>().is_some() {
            response::json_error(StatusCode::PAYLOAD_TOO_LARGE, "The request is too large.")
        } else {
            eprintln!("Could not read API request body: {error}");
            response::json_error(StatusCode::BAD_REQUEST, "The request could not be read.")
        }
    })?
    .to_bytes();

    serde_json::from_slice(&body).map_err(|error| {
        response::json_error(
            StatusCode::BAD_REQUEST,
            &format!("The request is not valid: {error}"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_versioned_api_paths() {
        assert!(is_versioned_path("/v1/root/presence/owner"));
        assert!(is_versioned_path("/v12/root/presence/owner"));
        assert!(!is_versioned_path("/views/profile"));
        assert!(!is_versioned_path("/v/root/presence/owner"));
    }
}
