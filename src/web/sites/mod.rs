//! Mapping request hosts to subdomains. Which sites exist, and the folder of
//! each, is set in `www/config/website_structure.json` (see `web::config`).
//!
//! - `root` (furred.site, api.furred.site, localhost): about-me profile
//! - `bot` (bot.furred.site): bot dashboard; not ported yet
//! - `minecraft` (minecraft.furred.site): game dashboard; not ported yet
//!
//! Later candidates from the archive: `journal`, and `excel` (expense tracker).

/// The lowercase host name of a `Host` header value (or the part of an
/// `Origin` after `scheme://`), without its port, brackets, or trailing dot:
/// `"Bot.LocalHost:3000"` -> `"bot.localhost"`, `"[::1]:3000"` -> `"::1"`.
pub fn host_name(host: &str) -> String {
    let host = host.trim();
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    name.trim_end_matches('.').to_ascii_lowercase()
}

/// True for host names that always mean this machine: `localhost`,
/// `*.localhost`, `127.0.0.1`, and `::1`. Takes a name from `host_name`.
pub fn is_local_host(name: &str) -> bool {
    matches!(name, "localhost" | "127.0.0.1" | "::1") || name.ends_with(".localhost")
}

/// True for `furred.site` and `<name>.furred.site` (one label). Takes a name
/// from `host_name`.
pub fn is_furred_host(name: &str) -> bool {
    name == "furred.site"
        || name
            .strip_suffix(".furred.site")
            .is_some_and(|label| !label.is_empty() && !label.contains('.'))
}

/// Splits an `Origin` header value (`scheme://host[:port]`) into its scheme
/// and host name, or `None` if it is not one (for example `null`).
pub fn parse_origin(origin: &str) -> Option<(&str, String)> {
    let (scheme, rest) = origin.split_once("://")?;
    if rest.is_empty() || rest.contains(['/', '@', '?', '#']) {
        return None;
    }
    Some((scheme, host_name(rest)))
}

/// Returns the subdomain of a `Host` header value: `""` for the main domain
/// (furred.site, api.furred.site, localhost, 127.0.0.1, ::1), `<name>` for
/// `<name>.furred.site`, or `None` for unknown hosts.
///
/// `<name>.localhost` maps to `<name>` so subdomains can be tested locally
/// (browsers resolve `*.localhost` to this machine).
pub fn subdomain_for_host(host: &str) -> Option<String> {
    let host = host_name(host);

    if matches!(
        host.as_str(),
        "localhost" | "127.0.0.1" | "::1" | "furred.site" | "api.furred.site"
    ) {
        return Some(String::new());
    }

    host.strip_suffix(".furred.site")
        .or_else(|| host.strip_suffix(".localhost"))
        .filter(|subdomain| !subdomain.is_empty() && !subdomain.contains('.'))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_hosts_to_subdomains() {
        assert_eq!(subdomain_for_host("furred.site"), Some(String::new()));
        assert_eq!(subdomain_for_host("localhost:3000"), Some(String::new()));
        assert_eq!(subdomain_for_host("[::1]:3000"), Some(String::new()));
        assert_eq!(subdomain_for_host("api.furred.site"), Some(String::new()));
        assert_eq!(
            subdomain_for_host("minecraft.furred.site"),
            Some("minecraft".to_owned())
        );
        assert_eq!(
            subdomain_for_host("bot.localhost:3000"),
            Some("bot".to_owned())
        );
    }

    #[test]
    fn rejects_unknown_hosts() {
        assert_eq!(subdomain_for_host("example.com"), None);
        assert_eq!(subdomain_for_host(".furred.site"), None);
        assert_eq!(subdomain_for_host("a.b.furred.site"), None);
    }

    #[test]
    fn reads_host_names_and_origins() {
        assert_eq!(host_name("Bot.LocalHost:3000"), "bot.localhost");
        assert_eq!(host_name("[::1]:3000"), "::1");
        assert!(is_local_host("127.0.0.1") && is_local_host("bot.localhost"));
        assert!(!is_local_host("localhost.evil.com") && !is_local_host("127.0.0.2"));
        assert!(is_furred_host("furred.site") && is_furred_host("bot.furred.site"));
        assert!(!is_furred_host("evilfurred.site") && !is_furred_host("a.b.furred.site"));
        assert_eq!(
            parse_origin("http://localhost:3000"),
            Some(("http", "localhost".to_owned()))
        );
        assert_eq!(parse_origin("null"), None);
        assert_eq!(parse_origin("https://furred.site@evil.com"), None);
    }
}
