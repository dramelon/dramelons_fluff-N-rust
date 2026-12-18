//! Routes with path parameters: a `{name}` segment matches any one
//! non-empty path segment. Used by page routes in a site's `routes.json`
//! (`"servers/{guild_id}/configs"`) and by `api_allowlist.json`
//! (`"/v1/bot/servers/{guild_id}"`).
//!
//! A path that is listed exactly always wins over a pattern. Matched values
//! are the raw (still percent-encoded) segments: handlers must check them,
//! for example by parsing an id as a number.

/// Values of a matched pattern's `{name}` segments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Params(Vec<(String, String)>);

impl Params {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

pub fn is_pattern(route: &str) -> bool {
    route.contains('{')
}

/// Checks a route: every `{...}` is a whole segment with a name of
/// lowercase letters, digits, and `_`, used once.
pub fn check(route: &str) -> Result<(), String> {
    let mut names = Vec::new();
    for segment in segments(route) {
        match param_name(segment) {
            Some(name) => {
                let valid = !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                if !valid {
                    return Err(format!(
                        "route '{route}' has a bad parameter '{segment}'; use {{lowercase_name}}"
                    ));
                }
                if names.contains(&name) {
                    return Err(format!("route '{route}' uses '{segment}' twice"));
                }
                names.push(name);
            }
            None if segment.contains(['{', '}']) => {
                return Err(format!(
                    "route '{route}': a parameter must be a whole segment, like /{{id}}/"
                ));
            }
            None => {}
        }
    }
    Ok(())
}

/// The route with every parameter replaced by `{}`: two patterns with the
/// same shape match the same paths.
pub fn shape(route: &str) -> String {
    segments(route)
        .map(|segment| {
            if param_name(segment).is_some() {
                "{}"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Matches `path` against `pattern`; both may start with `/`.
pub fn matches(pattern: &str, path: &str) -> Option<Params> {
    let mut pattern_segments = segments(pattern);
    let mut path_segments = segments(path);
    let mut params = Vec::new();
    loop {
        match (pattern_segments.next(), path_segments.next()) {
            (None, None) => return Some(Params(params)),
            (Some(expected), Some(actual)) => match param_name(expected) {
                Some(name) if !actual.is_empty() => {
                    params.push((name.to_owned(), actual.to_owned()));
                }
                Some(_) => return None,
                None if expected == actual => {}
                None => return None,
            },
            _ => return None,
        }
    }
}

/// How specific a pattern is: patterns with more literal segments are
/// tried first.
pub fn literal_count(route: &str) -> usize {
    segments(route)
        .filter(|segment| param_name(segment).is_none())
        .count()
}

fn segments(route: &str) -> std::str::Split<'_, char> {
    route.trim_start_matches('/').split('/')
}

fn param_name(segment: &str) -> Option<&str> {
    segment.strip_prefix('{')?.strip_suffix('}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_parameters() {
        let params = matches(
            "servers/{guild_id}/configs/{command}",
            "/servers/123/configs/theme",
        )
        .unwrap();
        assert_eq!(params.get("guild_id"), Some("123"));
        assert_eq!(params.get("command"), Some("theme"));
        assert!(matches("servers/{guild_id}/configs", "/servers/123/configs/theme").is_none());
        assert!(matches("servers/{guild_id}/configs", "/servers//configs").is_none());
        assert!(matches("servers/{guild_id}/configs", "/servers/1/configs/").is_none());
        assert!(matches("/v1/bot/servers", "/v1/bot/servers").is_some());
        assert!(matches("/v1/bot/servers", "/v1/bot/server").is_none());
    }

    #[test]
    fn checks_patterns() {
        assert!(check("servers/{guild_id}/configs").is_ok());
        assert!(check("/plain/path").is_ok());
        assert!(check("servers/{Guild}").is_err());
        assert!(check("servers/{}").is_err());
        assert!(check("servers/x{id}").is_err());
        assert!(check("a/{id}/b/{id}").is_err());
        assert_eq!(shape("/a/{x}/b"), "a/{}/b");
        assert_eq!(literal_count("/a/{x}/b"), 2);
    }
}
