//! Access levels for pages (`auth` in a site's `config/routes.json`), links,
//! and APIs that change data.
//!
//! Login is not ported yet, so a request gets one of two kinds of access:
//! - Everyone: only `none`.
//! - Local (this machine), when `LOCAL_ACCESS` is on: every level, so every
//!   page and feature can be used and tested.
//!
//! A request is local only when all of these hold, so a client elsewhere
//! cannot pass as one by sending `Host: localhost`:
//! - the TCP connection comes from a loopback address (the peer address
//!   comes from the socket, not from a header);
//! - there is exactly one `Host` header, and it names this machine
//!   (`localhost`, `*.localhost`, `127.0.0.1`, `[::1]`);
//! - it has no proxy headers (`X-Forwarded-For`, `Forwarded`, ...), since a
//!   reverse proxy on this machine connects from loopback for clients
//!   elsewhere;
//! - its `Origin`, if any, is also this machine, so a website open in the
//!   local browser cannot send edits.
//!
//! A reverse proxy on the same machine that adds none of those headers
//! would make every request local: keep `LOCAL_ACCESS` off on such a host.
//!
//! When Discord OAuth sessions are ported, `Viewer` will also carry the
//! session's user.

use std::net::IpAddr;

use hyper::{
    HeaderMap,
    header::{HOST, ORIGIN},
};

use crate::web::sites;

/// Every access level a page or link may name.
const LEVELS: [&str; 6] = ["none", "user", "admin", "owner", "web_dev", "guild_admin"];

/// Headers that reverse proxies and CDNs add to say who the real client is.
const PROXY_HEADERS: [&str; 8] = [
    "forwarded",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-real-ip",
    "x-client-ip",
    "cf-connecting-ip",
    "true-client-ip",
    "fastly-client-ip",
];

pub fn is_known_level(level: &str) -> bool {
    LEVELS.contains(&level)
}

/// Who sent a request, decided once per request in `router`.
#[derive(Clone, Copy, Debug)]
pub struct Viewer {
    local: bool,
}

impl Viewer {
    /// `local_access` is the `LOCAL_ACCESS` setting; `peer` is the address
    /// of the TCP connection.
    pub fn from_request(local_access: bool, peer: IpAddr, headers: &HeaderMap) -> Self {
        Self {
            local: local_access && is_local_request(peer, headers),
        }
    }

    /// Whether this viewer may open a page or link that needs `level`.
    pub fn allows(&self, level: &str) -> bool {
        level == "none" || (self.local && is_known_level(level))
    }

    /// Whether the dashboard shows this viewer every server the bot is in,
    /// with full access to each. Only local requests: once login is ported,
    /// a user sees the servers they share with the bot where they have
    /// Manage Server.
    pub fn sees_every_guild(&self) -> bool {
        self.local
    }
}

fn is_local_request(peer: IpAddr, headers: &HeaderMap) -> bool {
    if !peer.to_canonical().is_loopback() {
        return false;
    }
    if PROXY_HEADERS.iter().any(|name| headers.contains_key(*name)) {
        return false;
    }
    let mut hosts = headers.get_all(HOST).iter();
    let (Some(host), None) = (hosts.next(), hosts.next()) else {
        return false;
    };
    if !host
        .to_str()
        .is_ok_and(|host| sites::is_local_host(&sites::host_name(host)))
    {
        return false;
    }
    match headers.get(ORIGIN) {
        None => true,
        Some(origin) => origin
            .to_str()
            .ok()
            .and_then(sites::parse_origin)
            .is_some_and(|(scheme, host)| {
                matches!(scheme, "http" | "https") && sites::is_local_host(&host)
            }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper::header::HeaderValue;

    const LOOPBACK: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_static(value));
        }
        map
    }

    fn is_local(peer: IpAddr, pairs: &[(&'static str, &'static str)]) -> bool {
        Viewer::from_request(true, peer, &headers(pairs)).local
    }

    #[test]
    fn local_requests_get_every_level() {
        let viewer = Viewer::from_request(true, LOOPBACK, &headers(&[("host", "localhost:3000")]));
        for level in LEVELS {
            assert!(viewer.allows(level), "{level}");
        }
        assert!(!viewer.allows("typo"));
        assert!(is_local(LOOPBACK, &[("host", "bot.localhost:3000")]));
        assert!(is_local("::1".parse().unwrap(), &[("host", "[::1]:3000")]));
        assert!(is_local(
            "::ffff:127.0.0.1".parse().unwrap(),
            &[("host", "127.0.0.1:3000")]
        ));
        assert!(is_local(
            LOOPBACK,
            &[
                ("host", "localhost:3000"),
                ("origin", "http://localhost:3000")
            ]
        ));
    }

    #[test]
    fn others_get_only_public_pages() {
        let remote = Viewer::from_request(
            true,
            "203.0.113.9".parse().unwrap(),
            &headers(&[("host", "localhost")]),
        );
        assert!(remote.allows("none"));
        assert!(!remote.allows("owner"));
        // Turned off.
        assert!(!Viewer::from_request(false, LOOPBACK, &headers(&[("host", "localhost")])).local);
    }

    #[test]
    fn clients_elsewhere_cannot_pass_as_local() {
        // Not from this machine, whatever the headers say.
        assert!(!is_local(
            "203.0.113.9".parse().unwrap(),
            &[("host", "localhost")]
        ));
        // Through a reverse proxy on this machine.
        assert!(!is_local(
            LOOPBACK,
            &[("host", "localhost"), ("x-forwarded-for", "203.0.113.9")]
        ));
        assert!(!is_local(
            LOOPBACK,
            &[("host", "localhost"), ("cf-connecting-ip", "203.0.113.9")]
        ));
        // DNS rebinding: an outside name that resolves to 127.0.0.1.
        assert!(!is_local(LOOPBACK, &[("host", "evil.example:3000")]));
        assert!(!is_local(LOOPBACK, &[("host", "localhost.evil.example")]));
        assert!(!is_local(LOOPBACK, &[]));
        assert!(!is_local(
            LOOPBACK,
            &[("host", "localhost"), ("host", "evil.example")]
        ));
        // A website open in the local browser.
        assert!(!is_local(
            LOOPBACK,
            &[("host", "localhost"), ("origin", "https://evil.example")]
        ));
        assert!(!is_local(
            LOOPBACK,
            &[("host", "localhost"), ("origin", "null")]
        ));
    }
}
