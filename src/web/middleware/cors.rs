//! CORS for the `/v<N>/...` APIs. furred.site pages call api.furred.site,
//! so the APIs answer other origins, but only as far as needed:
//!
//! - `GET` and `HEAD` answers are public data: any origin may read them
//!   (`Access-Control-Allow-Origin: *`, no credentials).
//! - Preflights (`OPTIONS`) and other methods are allowed only for the
//!   site's own origins (`is_allowed_origin`), so other websites cannot send
//!   `POST`s with JSON. `api::handle` also refuses such a request outright.
//!
//! Page, script, style, and asset responses get no CORS headers.

use hyper::{
    HeaderMap, Method,
    header::{
        ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
        ACCESS_CONTROL_MAX_AGE, HeaderValue, VARY,
    },
};

use crate::web::sites;

/// `https://furred.site` and its subdomains, and this machine over http or
/// https (`localhost`, `*.localhost`, `127.0.0.1`, `[::1]`, any port).
pub fn is_allowed_origin(origin: &str) -> bool {
    match sites::parse_origin(origin) {
        Some(("https", host)) => sites::is_furred_host(&host) || sites::is_local_host(&host),
        Some(("http", host)) => sites::is_local_host(&host),
        _ => false,
    }
}

/// Adds the CORS headers for an API response to a `method` request from
/// `origin`.
pub fn apply(headers: &mut HeaderMap, method: &Method, origin: Option<&str>) {
    if method == Method::GET || method == Method::HEAD {
        headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
        return;
    }
    headers.insert(VARY, HeaderValue::from_static("origin"));
    let Some(origin) = origin.filter(|origin| is_allowed_origin(origin)) else {
        return;
    };
    let Ok(origin) = HeaderValue::from_str(origin) else {
        return;
    };
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    headers.insert(
        ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("content-type"),
    );
    headers.insert(ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_only_the_sites_own_origins() {
        for origin in [
            "https://furred.site",
            "https://bot.furred.site",
            "http://localhost:3000",
            "http://bot.localhost:3000",
            "http://127.0.0.1:3000",
            "http://[::1]:3000",
        ] {
            assert!(is_allowed_origin(origin), "{origin}");
        }
        for origin in [
            "http://furred.site",
            "https://evil.example",
            "https://furred.site.evil.example",
            "https://evilfurred.site",
            "null",
            "file://",
        ] {
            assert!(!is_allowed_origin(origin), "{origin}");
        }
    }

    #[test]
    fn reads_are_public_and_writes_are_not() {
        let mut get = HeaderMap::new();
        apply(&mut get, &Method::GET, Some("https://evil.example"));
        assert_eq!(get[ACCESS_CONTROL_ALLOW_ORIGIN], "*");

        let mut evil = HeaderMap::new();
        apply(&mut evil, &Method::OPTIONS, Some("https://evil.example"));
        assert!(!evil.contains_key(ACCESS_CONTROL_ALLOW_ORIGIN));

        let mut own = HeaderMap::new();
        apply(&mut own, &Method::OPTIONS, Some("https://furred.site"));
        assert_eq!(own[ACCESS_CONTROL_ALLOW_ORIGIN], "https://furred.site");
        assert_eq!(own[ACCESS_CONTROL_ALLOW_HEADERS], "content-type");
    }
}
