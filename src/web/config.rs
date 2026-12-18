//! The website's site list and allowlists, loaded at startup.
//!
//! - `www/config/website_structure.json` lists the sites: each one's id,
//!   subdomain, and folder under `WEB_ROOT`.
//! - `<site folder>/config/routes.json` lists that site's pages.
//! - `www/config/*_allowlist.json` list the APIs and files that may be
//!   served.
//!
//! Page routes and API paths may have `{name}` segments (see
//! `route_pattern`).
//!
//! Mistakes in these files stop startup with a message naming the file.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use serde::{Deserialize, de::DeserializeOwned};

use crate::core::AppError;
use crate::web::{
    files,
    navigation::{self, NAVIGATION_FILE, Navigation},
    route_pattern::{self, Params},
};

/// Public URL path -> file path relative to `WEB_ROOT`, grouped by site id.
pub type SiteAllowlist = HashMap<String, HashMap<String, String>>;

/// Where each site keeps its routes, relative to the site folder.
const ROUTES_FILE: &str = "config/routes.json";

/// Master templates live in `<TEMPLATES_DIR>/<name>/<TEMPLATE_FILE>`,
/// relative to `WEB_ROOT`.
pub const TEMPLATES_DIR: &str = "shared/template";
pub const TEMPLATE_FILE: &str = "template.html";

#[derive(Deserialize)]
pub struct ApiAllowlist {
    /// API path (or pattern, such as `/v1/bot/servers/{guild_id}`) ->
    /// allowed HTTP methods.
    #[serde(default)]
    internal: HashMap<String, Vec<String>>,
    /// The keys of `internal` that are patterns, most specific first.
    #[serde(skip)]
    patterns: Vec<String>,
}

impl ApiAllowlist {
    /// Checks the patterns and puts them in matching order.
    fn prepare(&mut self) -> Result<(), String> {
        self.patterns = sorted_patterns(self.internal.keys())?;
        Ok(())
    }

    /// The allowlisted route for a request path (the path itself, or the
    /// pattern it matches), its methods, and the pattern's parameters.
    pub fn find(&self, path: &str) -> Option<(&str, &[String], Params)> {
        if let Some((route, methods)) = self.internal.get_key_value(path) {
            return Some((route, methods, Params::default()));
        }
        self.patterns.iter().find_map(|pattern| {
            let params = route_pattern::matches(pattern, path)?;
            let methods = self.internal.get(pattern)?;
            Some((pattern.as_str(), methods.as_slice(), params))
        })
    }
}

/// The patterns among `routes`, checked, most literal segments first; two
/// patterns with the same shape are an error.
fn sorted_patterns<'a>(routes: impl Iterator<Item = &'a String>) -> Result<Vec<String>, String> {
    let mut patterns: Vec<String> = routes
        .filter(|route| route_pattern::is_pattern(route))
        .cloned()
        .collect();
    let mut shapes = HashSet::new();
    for pattern in &patterns {
        route_pattern::check(pattern)?;
        if !shapes.insert(route_pattern::shape(pattern)) {
            return Err(format!(
                "route '{pattern}' matches the same paths as another route"
            ));
        }
    }
    patterns.sort_by(|a, b| {
        route_pattern::literal_count(b)
            .cmp(&route_pattern::literal_count(a))
            .then_with(|| a.cmp(b))
    });
    Ok(patterns)
}

#[derive(Deserialize, Default)]
pub struct PageComponents {
    /// Stylesheet URL paths to link in `<head>`.
    #[serde(default)]
    pub css: Vec<String>,
    /// Script URL paths to add before `</body>`.
    #[serde(default)]
    pub controller: Vec<String>,
    /// HTML partials from `<site folder>/components/` to add before `</body>`.
    #[serde(default)]
    pub include: Vec<String>,
}

#[derive(Deserialize)]
pub struct PageConfig {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// Page HTML file, relative to `WEB_ROOT`.
    pub html: String,
    #[serde(default = "default_auth")]
    pub auth: String,
    /// Optional master template, by name: `"page"` wraps `html` in
    /// `shared/template/page/template.html`. Without one, `html` is a whole
    /// document.
    #[serde(default)]
    pub template: Option<String>,
    /// Which template parts to show, such as `["topnavbar", "sidebar",
    /// "footer"]`: each fills the template's `<!-- SLOT <part> -->`. All of
    /// them when absent.
    #[serde(default)]
    pub template_parts: Option<Vec<String>>,
    #[serde(default)]
    pub components: PageComponents,
}

impl PageConfig {
    /// The template file, relative to `WEB_ROOT`, if the page uses one.
    pub fn template_file(&self) -> Option<String> {
        self.template
            .as_deref()
            .map(|name| format!("{TEMPLATES_DIR}/{name}/{TEMPLATE_FILE}"))
    }

    /// Whether the page shows template part `name`.
    pub fn shows_part(&self, name: &str) -> bool {
        self.template_parts
            .as_ref()
            .is_none_or(|parts| parts.iter().any(|part| part == name))
    }
}

/// A template part's HTML, relative to `WEB_ROOT`. Its stylesheet and script
/// are served as `/styles/<name>.css` and `/scripts/<name>.js`.
pub fn template_part_file(name: &str) -> String {
    format!("{TEMPLATES_DIR}/{name}/{name}.html")
}

/// `www/config/website_structure.json`.
#[derive(Deserialize)]
struct WebsiteStructure {
    sites: Vec<SiteEntry>,
}

/// One site in `website_structure.json`.
#[derive(Deserialize)]
struct SiteEntry {
    /// Names the site in the allowlists and in API paths (`/v1/<id>/...`).
    id: String,
    /// `""` for furred.site itself (and localhost), else the `<name>` of
    /// `<name>.furred.site`.
    subdomain: String,
    /// The site's folder, relative to `WEB_ROOT`, such as `sites/root`.
    path: String,
}

/// `<site folder>/config/routes.json`.
#[derive(Deserialize)]
struct RoutesFile {
    /// The route served at `/`.
    default_page: String,
    /// Route -> page. A route is the URL path; its leading `/` is optional,
    /// so `"editor"` and `"/editor"` are the same, and `"/"` is the home page.
    #[serde(default)]
    pages: HashMap<String, PageConfig>,
}

/// A site from `website_structure.json` with its routes loaded.
pub struct Site {
    pub id: String,
    pub subdomain: String,
    /// The site's folder, relative to `WEB_ROOT`, without a trailing `/`.
    pub path: String,
    /// Route key of the page served at `/`.
    default_page: String,
    /// Route key (URL path without its leading `/`) -> page.
    pages: HashMap<String, PageConfig>,
    /// Route keys with `{name}` segments, most specific first.
    patterns: Vec<String>,
    /// Top navbar and sidebar for template pages (`config/navigation.json`).
    pub navigation: Navigation,
}

impl Site {
    /// The page for a request path, if the site has one.
    pub fn page(&self, request_path: &str) -> Option<&PageConfig> {
        let key = route_key(request_path);
        let key = if key.is_empty() {
            self.default_page.as_str()
        } else {
            key
        };
        if let Some(page) = self.pages.get(key) {
            return Some(page);
        }
        self.patterns
            .iter()
            .find(|pattern| route_pattern::matches(pattern, key).is_some())
            .and_then(|pattern| self.pages.get(pattern))
    }
}

pub struct WebConfig {
    pub api: ApiAllowlist,
    /// Public URL path -> file path, shared by all sites.
    pub assets: HashMap<String, String>,
    pub scripts: SiteAllowlist,
    pub styles: SiteAllowlist,
    pub sites: Vec<Site>,
}

impl WebConfig {
    /// Loads everything from `root`, the canonical `WEB_ROOT`.
    pub fn load(root: &Path) -> Result<Self, AppError> {
        let config_dir = root.join("config");
        let api_path = config_dir.join("api_allowlist.json");
        let mut api: ApiAllowlist = read_json(&api_path)?;
        api.prepare()
            .map_err(|error| format!("{}: {error}", api_path.display()))?;
        Ok(Self {
            api,
            assets: read_json(&config_dir.join("assets_allowlist.json"))?,
            scripts: read_json(&config_dir.join("scripts_allowlist.json"))?,
            styles: read_json(&config_dir.join("styles_allowlist.json"))?,
            sites: load_sites(root)?,
        })
    }

    pub fn site_for_subdomain(&self, subdomain: &str) -> Option<&Site> {
        self.sites.iter().find(|site| site.subdomain == subdomain)
    }
}

fn load_sites(root: &Path) -> Result<Vec<Site>, AppError> {
    let structure_path = root.join("config").join("website_structure.json");
    let structure: WebsiteStructure = read_json(&structure_path)?;
    check_entries(&structure.sites)
        .map_err(|error| format!("{}: {error}", structure_path.display()))?;

    structure
        .sites
        .into_iter()
        .map(|entry| {
            let routes_path = format!("{}/{ROUTES_FILE}", entry.path.trim_end_matches('/'));
            let contents = files::read_confined(root, &routes_path).map_err(|error| {
                format!(
                    "could not read the routes of site '{}' ({routes_path}): {error}",
                    entry.id
                )
            })?;
            let routes: RoutesFile = serde_json::from_slice(&contents)
                .map_err(|error| format!("invalid JSON in {routes_path}: {error}"))?;
            let navigation = load_navigation(root, &entry)?;
            let mut site =
                build_site(entry, routes).map_err(|error| format!("{routes_path}: {error}"))?;
            site.navigation = navigation;
            Ok(site)
        })
        .collect()
}

/// A site's `config/navigation.json`; missing or empty means the defaults.
fn load_navigation(root: &Path, entry: &SiteEntry) -> Result<Navigation, AppError> {
    let path = format!("{}/{NAVIGATION_FILE}", entry.path.trim_end_matches('/'));
    match files::read_confined(root, &path) {
        Ok(contents) => {
            navigation::parse(&contents).map_err(|error| format!("{path}: {error}").into())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Navigation::default()),
        Err(error) => Err(format!("could not read {path}: {error}").into()),
    }
}

/// Ids and subdomains must be unique, and subdomains must be one DNS label.
fn check_entries(entries: &[SiteEntry]) -> Result<(), String> {
    let mut ids = HashSet::new();
    let mut subdomains = HashSet::new();
    for entry in entries {
        if entry.id.is_empty() {
            return Err("a site has an empty id".to_owned());
        }
        if !ids.insert(entry.id.as_str()) {
            return Err(format!("site id '{}' is listed twice", entry.id));
        }
        let valid_subdomain = entry
            .subdomain
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !valid_subdomain {
            return Err(format!(
                "site '{}' has subdomain '{}'; use lowercase letters, digits, and '-', or \"\" for the main domain",
                entry.id, entry.subdomain
            ));
        }
        if !subdomains.insert(entry.subdomain.as_str()) {
            return Err(format!(
                "subdomain '{}' is used by more than one site",
                entry.subdomain
            ));
        }
    }
    Ok(())
}

fn build_site(entry: SiteEntry, routes: RoutesFile) -> Result<Site, String> {
    let mut pages = HashMap::with_capacity(routes.pages.len());
    for (route, page) in routes.pages {
        if let Some(template) = &page.template {
            check_template_name(template).map_err(|error| format!("route '{route}': {error}"))?;
        }
        for part in page.template_parts.iter().flatten() {
            check_template_name(part).map_err(|error| format!("route '{route}' part: {error}"))?;
        }
        let key = route_key(&route).to_owned();
        if pages.insert(key, page).is_some() {
            return Err(format!(
                "route '{route}' is listed twice (a leading '/' does not make a route different)"
            ));
        }
    }
    let patterns = sorted_patterns(pages.keys())?;
    let default_page = route_key(&routes.default_page).to_owned();
    if route_pattern::is_pattern(&default_page) {
        return Err(format!(
            "default_page '{}' must be a plain path, not a pattern",
            routes.default_page
        ));
    }
    if !pages.is_empty() && !pages.contains_key(&default_page) {
        return Err(format!(
            "default_page '{}' is not one of the pages",
            routes.default_page
        ));
    }
    Ok(Site {
        id: entry.id,
        subdomain: entry.subdomain,
        path: entry.path.trim_end_matches('/').to_owned(),
        default_page,
        pages,
        patterns,
        navigation: Navigation::default(),
    })
}

/// A template or template part name is one folder under `shared/template/`.
pub fn check_template_name(name: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if valid {
        Ok(())
    } else {
        Err(format!(
            "template '{name}' must be a folder name under {TEMPLATES_DIR}/ (lowercase letters, digits, '-', '_')"
        ))
    }
}

/// A route or request path without its leading `/`; `""` for `/`.
fn route_key(path: &str) -> &str {
    path.trim_start_matches('/')
}

fn default_auth() -> String {
    "none".to_owned()
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, AppError> {
    let contents = std::fs::read(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    serde_json::from_slice(&contents)
        .map_err(|error| format!("invalid JSON in {}: {error}", path.display()).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(id: &str, subdomain: &str) -> SiteEntry {
        SiteEntry {
            id: id.to_owned(),
            subdomain: subdomain.to_owned(),
            path: format!("sites/{id}/"),
        }
    }

    fn routes(value: serde_json::Value) -> RoutesFile {
        serde_json::from_value(value).unwrap()
    }

    fn page(html: &str) -> serde_json::Value {
        json!({ "name": "n", "description": "d", "html": html })
    }

    #[test]
    fn finds_pages_with_or_without_a_leading_slash() {
        let site = build_site(
            entry("root", ""),
            routes(json!({
                "default_page": "/",
                "pages": { "/": page("home.html"), "editor": page("editor.html"), "/a": page("a.html") }
            })),
        )
        .unwrap();
        assert_eq!(site.path, "sites/root");
        assert_eq!(site.page("/").unwrap().html, "home.html");
        assert_eq!(site.page("/editor").unwrap().html, "editor.html");
        assert_eq!(site.page("/a").unwrap().html, "a.html");
        assert!(site.page("/missing").is_none());
    }

    #[test]
    fn finds_pages_by_pattern() {
        let site = build_site(
            entry("bot", "bot"),
            routes(json!({
                "default_page": "/servers",
                "pages": {
                    "/servers": page("list.html"),
                    "/servers/{guild_id}/configs": page("guild.html"),
                    "/servers/{guild_id}/configs/{command}": page("command.html"),
                    "/servers/new/configs": page("new.html")
                }
            })),
        )
        .unwrap();
        assert_eq!(site.page("/").unwrap().html, "list.html");
        assert_eq!(site.page("/servers/12/configs").unwrap().html, "guild.html");
        assert_eq!(
            site.page("/servers/12/configs/theme").unwrap().html,
            "command.html"
        );
        assert_eq!(site.page("/servers/new/configs").unwrap().html, "new.html");
        assert!(site.page("/servers/12").is_none());
        assert!(site.page("/servers/12/configs/theme/x").is_none());

        let clash = build_site(
            entry("bot", "bot"),
            routes(json!({
                "default_page": "/a",
                "pages": { "/a": page("a"), "/x/{a}": page("b"), "/x/{b}": page("c") }
            })),
        );
        assert!(clash.is_err());
        let pattern_home = build_site(
            entry("bot", "bot"),
            routes(json!({ "default_page": "/x/{a}", "pages": { "/x/{a}": page("b") } })),
        );
        assert!(pattern_home.is_err());
    }

    #[test]
    fn api_allowlist_matches_patterns() {
        let mut api: ApiAllowlist = serde_json::from_value(json!({
            "internal": {
                "/v1/bot/servers": ["GET"],
                "/v1/bot/servers/{guild_id}": ["GET"],
                "/v1/bot/servers/{guild_id}/configs/{command}": ["GET", "POST"]
            }
        }))
        .unwrap();
        api.prepare().unwrap();
        let (route, methods, params) = api.find("/v1/bot/servers/5/configs/theme").unwrap();
        assert_eq!(route, "/v1/bot/servers/{guild_id}/configs/{command}");
        assert_eq!(methods, ["GET", "POST"]);
        assert_eq!(params.get("command"), Some("theme"));
        assert_eq!(api.find("/v1/bot/servers").unwrap().0, "/v1/bot/servers");
        assert!(api.find("/v1/bot/servers/5/configs").is_none());
    }

    #[test]
    fn page_templates_are_folder_names() {
        let mut with_template = page("dash.html");
        with_template["template"] = json!("page");
        let site = build_site(
            entry("bot", "bot"),
            routes(json!({ "default_page": "/", "pages": { "/": with_template } })),
        )
        .unwrap();
        assert_eq!(
            site.page("/").unwrap().template_file().as_deref(),
            Some("shared/template/page/template.html")
        );

        for bad in ["../page", "page/x", "", "Page"] {
            let mut bad_page = page("dash.html");
            bad_page["template"] = json!(bad);
            let result = build_site(
                entry("bot", "bot"),
                routes(json!({ "default_page": "/", "pages": { "/": bad_page } })),
            );
            assert!(result.is_err(), "{bad}");
        }
    }

    #[test]
    fn default_page_serves_the_home_route() {
        let site = build_site(
            entry("root", ""),
            routes(json!({ "default_page": "about_me", "pages": { "about_me": page("a.html") } })),
        )
        .unwrap();
        assert_eq!(site.page("/").unwrap().html, "a.html");
        assert_eq!(site.page("/about_me").unwrap().html, "a.html");
    }

    #[test]
    fn rejects_broken_routes() {
        let twice = build_site(
            entry("root", ""),
            routes(
                json!({ "default_page": "/", "pages": { "/": page("a"), "/x": page("b"), "x": page("c") } }),
            ),
        );
        assert!(twice.is_err());
        let no_default = build_site(
            entry("root", ""),
            routes(json!({ "default_page": "/home", "pages": { "/": page("a") } })),
        );
        assert!(no_default.is_err());
        // A site with no pages yet is allowed.
        assert!(build_site(entry("bot", "bot"), routes(json!({ "default_page": "/" }))).is_ok());
    }

    #[test]
    fn rejects_clashing_or_invalid_sites() {
        assert!(check_entries(&[entry("root", ""), entry("bot", "bot")]).is_ok());
        assert!(check_entries(&[entry("root", ""), entry("root", "bot")]).is_err());
        assert!(check_entries(&[entry("root", ""), entry("bot", "")]).is_err());
        assert!(check_entries(&[entry("bot", "Bot")]).is_err());
        assert!(check_entries(&[entry("bot", "a.b")]).is_err());
        assert!(check_entries(&[entry("", "x")]).is_err());
    }
}
