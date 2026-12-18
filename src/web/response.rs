//! Response builders. Every response gets the default headers from
//! `middleware`, and HTML responses also get its HTML headers.
//!
//! Caching: responses are `Cache-Control: no-store` unless built with
//! `cached`, which adds a cache policy and an `ETag` of the body; the router
//! then turns a repeat request whose `If-None-Match` matches into an empty
//! 304 (`not_modified`).

use std::hash::{DefaultHasher, Hasher};

use bytes::Bytes;
use http_body_util::Full;
use hyper::{
    Response, StatusCode,
    header::{CACHE_CONTROL, CONTENT_TYPE, ETAG, HeaderValue},
};
use serde::Serialize;

use crate::web::middleware;

pub type HttpResponse = Response<Full<Bytes>>;

/// Pages, scripts, and styles: the browser may keep them but must check
/// (cheaply, with the `ETag`) that they are current before each use, so a
/// new deploy shows up at once. Their URLs carry no version to cache them
/// longer.
pub const CACHE_REVALIDATE: &str = "no-cache";
/// Images and fonts: used for a day without checking.
pub const CACHE_ASSET: &str = "public, max-age=86400";
/// API answers, errors, and the 404 page.
const CACHE_NONE: &str = "no-store";

pub fn bytes(status: StatusCode, content_type: &'static str, body: Vec<u8>) -> HttpResponse {
    build(status, content_type, body, CACHE_NONE)
}

/// A 200 that browsers may cache under `cache_control` (`CACHE_REVALIDATE`
/// or `CACHE_ASSET`), with an `ETag` of `body`.
pub fn cached(
    content_type: &'static str,
    body: Vec<u8>,
    cache_control: &'static str,
) -> HttpResponse {
    let etag = etag_of(&body);
    let mut response = build(StatusCode::OK, content_type, body, cache_control);
    response.headers_mut().insert(ETAG, etag);
    response
}

/// Replaces a 200 with an empty 304 when `if_none_match` (the request's
/// `If-None-Match`) names the response's `ETag`.
pub fn not_modified(response: HttpResponse, if_none_match: Option<&HeaderValue>) -> HttpResponse {
    let (Some(if_none_match), Some(etag)) = (if_none_match, response.headers().get(ETAG)) else {
        return response;
    };
    if response.status() != StatusCode::OK || !etag_matches(if_none_match, etag) {
        return response;
    }
    let mut not_modified = Response::new(Full::new(Bytes::new()));
    *not_modified.status_mut() = StatusCode::NOT_MODIFIED;
    for name in [ETAG, CACHE_CONTROL] {
        if let Some(value) = response.headers().get(&name) {
            not_modified.headers_mut().insert(name, value.clone());
        }
    }
    middleware::apply_default_headers(not_modified.headers_mut());
    not_modified
}

fn build(
    status: StatusCode,
    content_type: &'static str,
    body: Vec<u8>,
    cache_control: &'static str,
) -> HttpResponse {
    let mut response = Response::new(Full::new(Bytes::from(body)));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(cache_control));
    middleware::apply_default_headers(headers);
    if content_type.starts_with("text/html") {
        middleware::apply_html_headers(headers);
    }
    response
}

/// A strong `ETag` from the body's length and hash. It only has to stay the
/// same while this process runs, which `DefaultHasher` does.
fn etag_of(body: &[u8]) -> HeaderValue {
    let mut hasher = DefaultHasher::new();
    hasher.write(body);
    let tag = format!("\"{:x}-{:016x}\"", body.len(), hasher.finish());
    HeaderValue::from_str(&tag).unwrap_or_else(|_| HeaderValue::from_static("\"0\""))
}

/// `If-None-Match` is `*` or a comma-separated list of tags, maybe weak
/// (`W/"..."`); for a GET a weak tag matches too.
fn etag_matches(if_none_match: &HeaderValue, etag: &HeaderValue) -> bool {
    let (Ok(list), Ok(etag)) = (if_none_match.to_str(), etag.to_str()) else {
        return false;
    };
    list.split(',')
        .map(str::trim)
        .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
}

pub fn text(status: StatusCode, body: &str) -> HttpResponse {
    bytes(
        status,
        "text/plain; charset=utf-8",
        body.as_bytes().to_vec(),
    )
}

pub fn html(status: StatusCode, body: String) -> HttpResponse {
    bytes(status, "text/html; charset=utf-8", body.into_bytes())
}

pub fn json<T: Serialize>(status: StatusCode, payload: &T) -> HttpResponse {
    match serde_json::to_vec(payload) {
        Ok(body) => bytes(status, "application/json; charset=utf-8", body),
        Err(error) => {
            eprintln!("Failed to serialize JSON response: {error}");
            text(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not serialize response",
            )
        }
    }
}

/// `{ "error": message }`, for API errors a page shows to the user.
pub fn json_error(status: StatusCode, message: &str) -> HttpResponse {
    json(status, &serde_json::json!({ "error": message }))
}

pub fn content_type(path: &str) -> &'static str {
    match mime_guess::from_path(path).first_raw() {
        Some("text/css") => "text/css; charset=utf-8",
        Some("text/javascript" | "application/javascript") => "text/javascript; charset=utf-8",
        Some("text/html") => "text/html; charset=utf-8",
        Some("application/json") => "application/json; charset=utf-8",
        Some("image/svg+xml") => "image/svg+xml",
        Some("image/png") => "image/png",
        Some("image/jpeg") => "image/jpeg",
        Some("image/gif") => "image/gif",
        Some("image/webp") => "image/webp",
        Some("image/x-icon" | "image/vnd.microsoft.icon") => "image/x-icon",
        Some("font/woff") => "font/woff",
        Some("font/woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_304_only_when_the_tag_matches() {
        let response = || {
            cached(
                "text/css; charset=utf-8",
                b"body{}".to_vec(),
                CACHE_REVALIDATE,
            )
        };
        let etag = response().headers()[ETAG].clone();
        assert_eq!(response().headers()[CACHE_CONTROL], "no-cache");

        let hit = not_modified(response(), Some(&etag));
        assert_eq!(hit.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(hit.headers()[ETAG], etag);

        let weak_in_list =
            HeaderValue::from_str(&format!("\"other\", W/{}", etag.to_str().unwrap())).unwrap();
        assert_eq!(
            not_modified(response(), Some(&weak_in_list)).status(),
            StatusCode::NOT_MODIFIED
        );
        let other = HeaderValue::from_static("\"other\"");
        assert_eq!(
            not_modified(response(), Some(&other)).status(),
            StatusCode::OK
        );
        assert_eq!(not_modified(response(), None).status(), StatusCode::OK);

        let changed = cached(
            "text/css; charset=utf-8",
            b"body{x}".to_vec(),
            CACHE_REVALIDATE,
        );
        assert_ne!(changed.headers()[ETAG], etag);
    }

    #[test]
    fn html_gets_page_headers_and_errors_are_not_cached() {
        let page = html(StatusCode::NOT_FOUND, "<p>x</p>".to_owned());
        assert!(page.headers().contains_key("content-security-policy"));
        assert_eq!(page.headers()["x-frame-options"], "DENY");
        assert_eq!(page.headers()[CACHE_CONTROL], "no-store");
        assert!(
            !text(StatusCode::OK, "x")
                .headers()
                .contains_key("content-security-policy")
        );
    }
}
