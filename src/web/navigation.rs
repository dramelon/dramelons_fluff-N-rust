//! A site's top navbar and sidebar, from `<site folder>/config/navigation.json`.
//!
//! The template parts `topnavbar` and `sidebar` (in
//! `www/shared/template/<part>/`) have placeholders that `fill` replaces with
//! HTML built from this config. A missing or empty file, or a missing
//! section, gives the defaults: a top navbar with search, the account widget
//! (login button or profile), and notifications, and an empty sidebar.

use serde::Deserialize;

use crate::web::{html::escape_html, middleware::auth};

/// Where each site keeps its navigation, relative to the site folder.
pub const NAVIGATION_FILE: &str = "config/navigation.json";

/// Shown as the sidebar brand image when the config names none.
const DEFAULT_BRAND_IMAGE: &str = "https://cdn.discordapp.com/embed/avatars/0.png";

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Navigation {
    pub topnavbar: TopNavbar,
    pub sidebar: Sidebar,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TopNavbar {
    /// The bar's heading. The page's `name` when absent.
    pub title: Option<String>,
    pub search: Search,
    /// Buttons between the search bar and the account widget.
    pub links: Vec<NavLink>,
    /// The login button, or the user's card when signed in.
    pub account: bool,
    pub notifications: bool,
}

impl Default for TopNavbar {
    fn default() -> Self {
        Self {
            title: None,
            search: Search::default(),
            links: Vec::new(),
            account: true,
            notifications: true,
        }
    }
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Search {
    pub enabled: bool,
    pub placeholder: String,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            enabled: true,
            placeholder: "Search...".to_owned(),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Sidebar {
    pub brand: Option<Brand>,
    pub links: Vec<NavLink>,
    /// The account widget at the bottom. Off by default, because the top
    /// navbar has one.
    pub account: bool,
    pub footer: Option<SidebarFooter>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brand {
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default = "home_href")]
    pub href: String,
    /// Image URL. Discord's default avatar when absent.
    #[serde(default)]
    pub image: Option<String>,
    /// Show the bot's avatar, name, and online dot from the status API.
    #[serde(default)]
    pub bot_status: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SidebarFooter {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub link: Option<FooterLink>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FooterLink {
    pub label: String,
    pub href: String,
}

/// A button in the top navbar or the sidebar.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavLink {
    pub label: String,
    pub href: String,
    /// Material Symbols icon name, such as `dashboard`.
    #[serde(default)]
    pub icon: Option<String>,
    /// Open in a new tab.
    #[serde(default)]
    pub external: bool,
    /// Highlighted style (top navbar only).
    #[serde(default)]
    pub primary: bool,
    /// Who sees the link: an access level as in `routes.json`.
    #[serde(default = "default_auth")]
    pub auth: String,
    /// More paths on which the link counts as the current page. A link is
    /// already current on its own `href` and on paths below it.
    #[serde(default)]
    pub active_on: Vec<String>,
}

/// What the placeholders need to know about the request.
pub struct RenderContext<'a> {
    pub request_path: &'a str,
    pub page_name: &'a str,
    /// Whether the visitor has an access level (`auth` on a link).
    pub allows: &'a dyn Fn(&str) -> bool,
}

/// Parses and checks a `navigation.json`. Blank contents give the defaults.
pub fn parse(contents: &[u8]) -> Result<Navigation, String> {
    if contents.iter().all(u8::is_ascii_whitespace) {
        return Ok(Navigation::default());
    }
    let navigation: Navigation =
        serde_json::from_slice(contents).map_err(|error| format!("invalid JSON: {error}"))?;
    navigation.check()?;
    Ok(navigation)
}

impl Navigation {
    fn check(&self) -> Result<(), String> {
        for (section, links) in [
            ("topnavbar", &self.topnavbar.links),
            ("sidebar", &self.sidebar.links),
        ] {
            for link in links {
                if link.label.trim().is_empty() {
                    return Err(format!("a {section} link has an empty label"));
                }
                check_href(&link.href).map_err(|error| format!("{section} link: {error}"))?;
                if !auth::is_known_level(&link.auth) {
                    return Err(format!(
                        "{section} link '{}' has unknown auth '{}'",
                        link.label, link.auth
                    ));
                }
            }
        }
        if let Some(brand) = &self.sidebar.brand {
            check_href(&brand.href).map_err(|error| format!("sidebar brand: {error}"))?;
            if let Some(image) = &brand.image {
                check_href(image).map_err(|error| format!("sidebar brand image: {error}"))?;
            }
        }
        if let Some(link) = self.sidebar.footer.as_ref().and_then(|f| f.link.as_ref()) {
            check_href(&link.href).map_err(|error| format!("sidebar footer: {error}"))?;
        }
        Ok(())
    }
}

/// Links must be site paths or http(s) URLs, so a config can't add
/// `javascript:` links.
fn check_href(href: &str) -> Result<(), String> {
    let allowed = href.starts_with('/')
        || href.starts_with('#')
        || href.starts_with("https://")
        || href.starts_with("http://");
    if allowed {
        Ok(())
    } else {
        Err(format!(
            "href '{href}' must start with '/', '#', 'https://', or 'http://'"
        ))
    }
}

/// Replaces the navigation placeholders in a template's HTML. Run it before
/// the page's own HTML goes in, so a page can't add placeholders.
pub fn fill(html: &str, navigation: &Navigation, context: &RenderContext) -> String {
    let top = &navigation.topnavbar;
    let title = top.title.as_deref().unwrap_or(context.page_name);
    let replacements = [
        ("{{NAV_TITLE}}", escape_html(title)),
        ("<!-- NAV_ITEMS -->", topnavbar_items(top, context)),
        ("<!-- SIDEBAR_BRAND -->", sidebar_brand(&navigation.sidebar)),
        (
            "<!-- SIDEBAR_LINKS -->",
            sidebar_links(&navigation.sidebar, context),
        ),
        (
            "<!-- SIDEBAR_ACCOUNT -->",
            if navigation.sidebar.account {
                "<div id=\"sidebarAccount\" class=\"sidebar-user-section\" data-account></div>"
                    .to_owned()
            } else {
                String::new()
            },
        ),
        (
            "<!-- SIDEBAR_FOOTER -->",
            sidebar_footer(&navigation.sidebar),
        ),
    ];
    let mut html = html.to_owned();
    for (mark, value) in replacements {
        if html.contains(mark) {
            html = html.replace(mark, &value);
        }
    }
    html
}

/// Search bar, links, account widget, notifications: in that order.
fn topnavbar_items(top: &TopNavbar, context: &RenderContext) -> String {
    let mut out = String::new();
    if top.search.enabled {
        let placeholder = escape_html(&top.search.placeholder);
        out.push_str(&format!(
            "<div class=\"navbar-search\" role=\"search\">\
             <span class=\"material-symbols-outlined navbar-search-icon\" aria-hidden=\"true\">search</span>\
             <input type=\"search\" id=\"navbarSearchInput\" class=\"navbar-search-input\" \
             placeholder=\"{placeholder}\" aria-label=\"{placeholder}\" autocomplete=\"off\"></div>"
        ));
    }
    for link in visible(&top.links, context) {
        let active = is_active(link, context.request_path);
        let mut class = "nav-action-btn".to_owned();
        if link.primary {
            class.push_str(" primary");
        }
        if active {
            class.push_str(" active");
        }
        out.push_str(&format!(
            "<a class=\"{class}\"{}>{}<span>{}</span></a>",
            link_attributes(link, active),
            icon(link, "material-symbols-outlined"),
            escape_html(&link.label)
        ));
    }
    if top.account {
        out.push_str("<div id=\"navbarAccount\" class=\"navbar-account\" data-account></div>");
    }
    if top.notifications {
        out.push_str(
            "<button type=\"button\" id=\"navbarNotificationsBtn\" class=\"nav-icon-btn\" \
             title=\"Notifications\" aria-label=\"Notifications\">\
             <span class=\"material-symbols-outlined\" aria-hidden=\"true\">notifications</span>\
             <span class=\"notification-badge\" hidden></span></button>",
        );
    }
    out
}

fn sidebar_brand(sidebar: &Sidebar) -> String {
    let Some(brand) = &sidebar.brand else {
        return String::new();
    };
    let title = escape_html(&brand.title);
    let image = escape_html(brand.image.as_deref().unwrap_or(DEFAULT_BRAND_IMAGE));
    let (status_attr, status_dot) = if brand.bot_status {
        (
            " data-bot-status",
            "<div id=\"sidebarStatusDot\" class=\"sidebar-status-dot\"></div>",
        )
    } else {
        ("", "")
    };
    let subtitle = brand
        .subtitle
        .as_deref()
        .map(|subtitle| {
            format!(
                "<span class=\"sidebar-brand-subtitle\">{}</span>",
                escape_html(subtitle)
            )
        })
        .unwrap_or_default();
    format!(
        "<a href=\"{}\" class=\"sidebar-brand\" title=\"{title}\"{status_attr}>\
         <div class=\"sidebar-avatar-wrapper\">\
         <img id=\"botAvatar\" src=\"{image}\" alt=\"\" class=\"sidebar-bot-avatar\">{status_dot}</div>\
         <div class=\"sidebar-brand-info\">\
         <span id=\"botTagName\" class=\"sidebar-brand-title\">{title}</span>{subtitle}</div></a>",
        escape_html(&brand.href)
    )
}

fn sidebar_links(sidebar: &Sidebar, context: &RenderContext) -> String {
    visible(&sidebar.links, context)
        .map(|link| {
            let active = is_active(link, context.request_path);
            format!(
                "<a class=\"sidebar-nav-item{}\"{}>{}<span class=\"sidebar-nav-label\">{}</span></a>",
                if active { " active" } else { "" },
                link_attributes(link, active),
                icon(link, "material-symbols-outlined sidebar-nav-icon"),
                escape_html(&link.label)
            )
        })
        .collect()
}

fn sidebar_footer(sidebar: &Sidebar) -> String {
    let Some(footer) = &sidebar.footer else {
        return String::new();
    };
    let link = footer
        .link
        .as_ref()
        .map(|link| {
            format!(
                " <a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                escape_html(&link.href),
                escape_html(&link.label)
            )
        })
        .unwrap_or_default();
    format!(
        "<div class=\"sidebar-footer-info\"><p>{}{link}</p></div>",
        escape_html(&footer.text)
    )
}

fn visible<'a>(
    links: &'a [NavLink],
    context: &'a RenderContext,
) -> impl Iterator<Item = &'a NavLink> {
    links.iter().filter(|link| (context.allows)(&link.auth))
}

/// ` href="..."`, plus a new-tab target and `aria-current` when they apply.
fn link_attributes(link: &NavLink, active: bool) -> String {
    let mut attributes = format!(" href=\"{}\"", escape_html(&link.href));
    if link.external {
        attributes.push_str(" target=\"_blank\" rel=\"noopener noreferrer\"");
    }
    if active {
        attributes.push_str(" aria-current=\"page\"");
    }
    attributes
}

fn icon(link: &NavLink, class: &str) -> String {
    link.icon
        .as_deref()
        .map(|name| {
            format!(
                "<span class=\"{class}\" aria-hidden=\"true\">{}</span>",
                escape_html(name)
            )
        })
        .unwrap_or_default()
}

/// A site link is current on its own path, on paths below it, and on its
/// `active_on` paths.
fn is_active(link: &NavLink, request_path: &str) -> bool {
    if link.active_on.iter().any(|path| path == request_path) {
        return true;
    }
    if !link.href.starts_with('/') {
        return false;
    }
    let href = link.href.split(['?', '#']).next().unwrap_or_default();
    request_path == href
        || (href != "/"
            && request_path
                .strip_prefix(href)
                .is_some_and(|rest| rest.starts_with('/')))
}

fn home_href() -> String {
    "/".to_owned()
}

fn default_auth() -> String {
    "none".to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context<'a>(path: &'a str, allows: &'a dyn Fn(&str) -> bool) -> RenderContext<'a> {
        RenderContext {
            request_path: path,
            page_name: "Page <1>",
            allows,
        }
    }

    #[test]
    fn blank_file_gives_search_account_and_notifications() {
        let navigation = parse(b"  \n").unwrap();
        let open = |_: &str| true;
        let html = fill(
            "<h2>{{NAV_TITLE}}</h2><!-- NAV_ITEMS --><!-- SIDEBAR_LINKS -->",
            &navigation,
            &context("/", &open),
        );
        assert!(html.starts_with("<h2>Page &lt;1&gt;</h2><div class=\"navbar-search\""));
        let search = html.find("navbarSearchInput").unwrap();
        let account = html.find("data-account").unwrap();
        let notifications = html.find("navbarNotificationsBtn").unwrap();
        assert!(search < account && account < notifications);
        assert!(!html.contains("SIDEBAR_LINKS"));
    }

    #[test]
    fn links_are_escaped_marked_current_and_hidden_by_auth() {
        let navigation = parse(
            br#"{ "topnavbar": { "search": { "enabled": false }, "account": false, "notifications": false,
                                 "links": [ { "label": "A&B", "href": "/my_server", "icon": "dns" } ] },
                  "sidebar": { "links": [
                      { "label": "Home", "href": "/dashboard", "active_on": ["/"] },
                      { "label": "Admin", "href": "/admin_panel", "auth": "admin" } ] } }"#,
        )
        .unwrap();
        let only_public = |level: &str| level == "none";
        let html = fill(
            "<!-- NAV_ITEMS -->|<!-- SIDEBAR_LINKS -->",
            &navigation,
            &context("/my_server/123", &only_public),
        );
        let (top, side) = html.split_once('|').unwrap();
        assert_eq!(
            top,
            "<a class=\"nav-action-btn active\" href=\"/my_server\" aria-current=\"page\">\
             <span class=\"material-symbols-outlined\" aria-hidden=\"true\">dns</span><span>A&amp;B</span></a>"
        );
        assert!(side.contains(">Home<") && !side.contains("Admin"));
        assert!(!side.contains("active"));

        let html = fill(
            "<!-- SIDEBAR_LINKS -->",
            &navigation,
            &context("/", &only_public),
        );
        assert!(html.contains("sidebar-nav-item active"));
    }

    #[test]
    fn rejects_bad_links_and_unknown_fields() {
        assert!(parse(br#"{ "sidebar": { "links": [ { "label": "x", "href": "javascript:alert(1)" } ] } }"#).is_err());
        assert!(parse(br#"{ "sidebar": { "links": [ { "label": "x", "href": "/x", "auth": "boss" } ] } }"#).is_err());
        assert!(parse(br#"{ "topnavbar": { "serch": {} } }"#).is_err());
    }

    #[test]
    fn current_link_needs_a_path_boundary() {
        let link = |href: &str| NavLink {
            label: "x".to_owned(),
            href: href.to_owned(),
            icon: None,
            external: false,
            primary: false,
            auth: default_auth(),
            active_on: Vec::new(),
        };
        assert!(is_active(&link("/my_server"), "/my_server"));
        assert!(is_active(&link("/my_server"), "/my_server/1"));
        assert!(!is_active(&link("/my_server"), "/my_servers"));
        assert!(!is_active(&link("/"), "/x"));
        assert!(!is_active(&link("https://furred.site/x"), "/x"));
    }
}
