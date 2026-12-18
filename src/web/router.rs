//! Top-level request routing: the site from `Host`, then preflight, API,
//! static files, and pages. Also decides who the viewer is
//! (`middleware::auth::Viewer`), adds CORS headers to API responses, and
//! answers 304 when the browser's cached copy is current.

use std::{collections::HashMap, net::SocketAddr};

use hyper::{
    Method, Request, StatusCode,
    body::Incoming,
    header::{HOST, IF_NONE_MATCH, ORIGIN},
};

use crate::web::{
    WebState, api, files,
    middleware::{auth::Viewer, cors},
    pages,
    response::{self, CACHE_ASSET, CACHE_REVALIDATE, HttpResponse},
    sites,
};

pub async fn handle(
    state: &WebState,
    request: Request<Incoming>,
    peer: SocketAddr,
) -> HttpResponse {
    let method = request.method().clone();
    let is_api = api::is_versioned_path(request.uri().path());
    let origin = request
        .headers()
        .get(ORIGIN)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);

    let mut response = route(state, request, peer).await;
    if is_api {
        cors::apply(response.headers_mut(), &method, origin.as_deref());
    }
    response
}

async fn route(state: &WebState, request: Request<Incoming>, peer: SocketAddr) -> HttpResponse {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();

    let host = match request.headers().get(HOST).map(|value| value.to_str()) {
        Some(Ok(host)) => host.to_owned(),
        Some(Err(_)) => return response::text(StatusCode::BAD_REQUEST, "Invalid Host header"),
        None => "localhost".to_owned(),
    };
    // Unknown hosts get nothing, APIs included, so a page on another domain
    // that resolves to this server (DNS rebinding) cannot use it.
    let Some(site) = sites::subdomain_for_host(&host)
        .and_then(|subdomain| state.config.site_for_subdomain(&subdomain))
    else {
        return response::text(StatusCode::NOT_FOUND, "Unknown site");
    };
    let viewer = Viewer::from_request(state.local_access, peer.ip(), request.headers());

    if method == Method::OPTIONS {
        return response::text(StatusCode::NO_CONTENT, "");
    }
    if api::is_versioned_path(&path) {
        return api::handle(state, viewer, request).await;
    }
    // Hyper leaves the body out of HEAD answers.
    if method != Method::GET && method != Method::HEAD {
        return response::text(
            StatusCode::METHOD_NOT_ALLOWED,
            "Only GET is supported for pages and static files",
        );
    }

    let site_id = site.id.as_str();
    let response = if path.starts_with("/scripts/") {
        serve_site_file(state, "script", site_id, &path, &state.config.scripts)
    } else if path.starts_with("/styles/") {
        serve_site_file(state, "stylesheet", site_id, &path, &state.config.styles)
    } else if state.config.assets.contains_key(&path)
        || path.starts_with("/assets/")
        || path.starts_with("/.well-known/")
        || looks_like_asset(&path)
    {
        serve_asset(state, &path)
    } else {
        pages::render(state, site, viewer, &host, &path)
    };
    response::not_modified(response, request.headers().get(IF_NONE_MATCH))
}

fn serve_site_file(
    state: &WebState,
    kind: &str,
    site_id: &str,
    path: &str,
    allowlist: &HashMap<String, HashMap<String, String>>,
) -> HttpResponse {
    match allowlist.get(site_id).and_then(|entries| entries.get(path)) {
        Some(relative_path) => files::serve(&state.root, relative_path, CACHE_REVALIDATE),
        None => {
            eprintln!("Blocked {kind} that is not allowlisted for site '{site_id}': {path}");
            response::text(StatusCode::NOT_FOUND, "File is not allowlisted")
        }
    }
}

fn serve_asset(state: &WebState, path: &str) -> HttpResponse {
    match state.config.assets.get(path) {
        Some(relative_path) => files::serve(&state.root, relative_path, CACHE_ASSET),
        None => {
            eprintln!("Blocked asset that is not allowlisted: {path}");
            response::text(StatusCode::NOT_FOUND, "Asset is not allowlisted")
        }
    }
}

fn looks_like_asset(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "avif" | "gif" | "ico" | "jpeg" | "jpg" | "png" | "svg" | "webp" | "woff" | "woff2"
            )
        })
}
