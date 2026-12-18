//! Request middleware.
//!
//! Done:
//! - default security headers on every response, and a Content Security
//!   Policy and framing ban on every HTML response (this file);
//! - CORS for the APIs (`cors`);
//! - access levels, with full access for requests from this machine
//!   (`auth`).
//!
//! To port: Discord OAuth sessions and the auth levels that pages name in
//! their site's `config/routes.json` (none, user, admin, owner, web_dev,
//! guild_admin).
//! See the OAuth, session, and auth checks in
//! `archived/latest server dashboard/src/dashboard/server.js` and
//! `structureManager.js`. Until then, `auth` decides who may open pages and
//! send edits; pages a viewer may not open answer 501.

pub mod auth;
pub mod cors;

use hyper::{
    HeaderMap,
    header::{
        CONTENT_SECURITY_POLICY, HeaderValue, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS,
        X_FRAME_OPTIONS,
    },
};

/// What pages may load. Scripts only from this site (pages have no inline
/// scripts); inline styles are allowed because the page scripts set them;
/// fonts from Google Fonts; images from anywhere over https (Discord, Spotify,
/// and the bio's own images); API calls to this site and api.furred.site.
/// Nothing may frame a page.
const CONTENT_SECURITY_POLICY_VALUE: &str = "default-src 'self'; \
    script-src 'self'; \
    style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; \
    font-src 'self' https://fonts.gstatic.com; \
    img-src 'self' data: https:; \
    connect-src 'self' https://api.furred.site; \
    object-src 'none'; \
    base-uri 'none'; \
    form-action 'self'; \
    frame-ancestors 'none'";

/// Adds the headers every response carries.
pub fn apply_default_headers(headers: &mut HeaderMap) {
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
}

/// Adds the headers every HTML response carries.
pub fn apply_html_headers(headers: &mut HeaderMap) {
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY_VALUE),
    );
    headers.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
}
