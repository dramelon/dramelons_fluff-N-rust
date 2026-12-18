//! Renders a configured page: its HTML plus title, description, icon,
//! stylesheets, includes, and scripts from the site's `config/routes.json`.
//! A page with a `template` is an HTML fragment that goes into that template,
//! with the template parts it shows (see `wrap_in_template`). Every page,
//! with or without a template, also gets the parts in `EVERY_PAGE_PARTS`.
//! A path that isn't in `routes.json` gets the shared 404 page.

use hyper::StatusCode;

use crate::web::{
    WebState,
    config::{self, PageConfig, Site},
    files,
    html::{escape_html, insert_before_body_end, insert_before_head_end, replace_title},
    middleware::auth::Viewer,
    navigation::{self, RenderContext},
    response::{self, HttpResponse},
};

/// The 404 page every site shows, relative to `WEB_ROOT`. Its stylesheet and
/// script (`/styles/404.css`, `/scripts/404.js`) must be allowlisted under
/// each site.
const NOT_FOUND_PAGE: &str = "shared/404page/404.html";

/// Where a template takes the page's own HTML.
const PAGE_CONTENT_MARK: &str = "<!-- PAGE_CONTENT -->";
/// `<!-- SLOT name -->` in a template is replaced by the template part
/// `www/shared/template/<name>/<name>.html` if the page shows it.
const SLOT_START: &str = "<!-- SLOT ";
const COMMENT_END: &str = "-->";

/// Template parts added to every page, before `</body>`, with their
/// `/styles/<part>.css` and `/scripts/<part>.js` ahead of the page's own:
/// `modal` is `window.CustomModal` (dialogs and toasts).
const EVERY_PAGE_PARTS: [&str; 1] = ["modal"];

pub fn render(
    state: &WebState,
    site: &Site,
    viewer: Viewer,
    host: &str,
    request_path: &str,
) -> HttpResponse {
    let site_id = site.id.as_str();
    let Some(page) = site.page(request_path) else {
        eprintln!("Page is not in site '{site_id}' routes.json: {request_path}");
        return not_found(state, host, request_path);
    };
    if !viewer.allows(&page.auth) {
        return response::text(
            StatusCode::NOT_IMPLEMENTED,
            "Authentication is not implemented for this page",
        );
    }

    let mut html = match read_text(state, &page.html) {
        Ok(html) => html,
        Err(response) => return response,
    };
    // Each template part shown brings /styles/<part>.css and /scripts/<part>.js.
    let mut template_parts = Vec::new();
    if let Some(template_file) = page.template_file() {
        (html, template_parts) = match wrap_in_template(
            state,
            site,
            page,
            viewer,
            &template_file,
            request_path,
            &html,
        ) {
            Ok(wrapped) => wrapped,
            Err(response) => return response,
        };
    }
    for part in EVERY_PAGE_PARTS {
        match read_text(state, &config::template_part_file(part)) {
            Ok(markup) => insert_before_body_end(&mut html, &markup),
            Err(response) => return response,
        }
    }
    let parts: Vec<String> = EVERY_PAGE_PARTS
        .iter()
        .map(|part| (*part).to_owned())
        .chain(template_parts)
        .collect();
    let mut stylesheets: Vec<String> = parts
        .iter()
        .map(|part| format!("/styles/{part}.css"))
        .collect();
    let mut scripts: Vec<String> = parts
        .iter()
        .map(|part| format!("/scripts/{part}.js"))
        .collect();
    stylesheets.extend(page.components.css.iter().cloned());
    scripts.extend(page.components.controller.iter().cloned());

    for component in &page.components.include {
        let component_path = format!("{}/components/{component}", site.path);
        match read_text(state, &component_path) {
            Ok(markup) => insert_before_body_end(&mut html, &markup),
            Err(response) => return response,
        }
    }

    let mut head = format!(
        "<meta name=\"description\" content=\"{}\">",
        escape_html(&page.description)
    );
    if let Some(icon) = &page.icon {
        if state.config.assets.contains_key(icon) {
            head.push_str(&format!(
                "<link rel=\"icon\" href=\"{}\">",
                escape_html(icon)
            ));
        } else {
            eprintln!("Page icon is not allowlisted: {icon}");
        }
    }
    for stylesheet in &stylesheets {
        if !is_allowlisted(&state.config.styles, site_id, stylesheet) {
            eprintln!("Page stylesheet is not allowlisted for site '{site_id}': {stylesheet}");
            continue;
        }
        let href = escape_html(stylesheet);
        let attribute = format!("href=\"{href}\"");
        if !html.contains(&attribute) && !head.contains(&attribute) {
            head.push_str(&format!("<link rel=\"stylesheet\" {attribute}>"));
        }
    }
    insert_before_head_end(&mut html, &head);
    replace_title(&mut html, &page.name);

    let mut body = String::new();
    for script in &scripts {
        if !is_allowlisted(&state.config.scripts, site_id, script) {
            eprintln!("Page script is not allowlisted for site '{site_id}': {script}");
            continue;
        }
        let src = escape_html(script);
        let attribute = format!("src=\"{src}\"");
        if !html.contains(&attribute) && !body.contains(&attribute) {
            body.push_str(&format!("<script {attribute}></script>"));
        }
    }
    insert_before_body_end(&mut html, &body);

    response::cached(
        "text/html; charset=utf-8",
        html.into_bytes(),
        response::CACHE_REVALIDATE,
    )
}

/// Puts a page fragment into a master template, in three steps:
/// 1. Each `<!-- SLOT name -->` becomes that template part's HTML if the page
///    shows the part (`template_parts`), else nothing.
/// 2. The navigation placeholders in the parts are filled from the site's
///    `navigation.json`.
/// 3. `<!-- PAGE_CONTENT -->` becomes the fragment.
///
/// Returns the HTML and the parts it shows, in template order.
fn wrap_in_template(
    state: &WebState,
    site: &Site,
    page: &PageConfig,
    viewer: Viewer,
    template_file: &str,
    request_path: &str,
    content: &str,
) -> Result<(String, Vec<String>), HttpResponse> {
    let template = read_text(state, template_file)?;
    let (template, parts) = expand_slots(&template, |name| {
        if !page.shows_part(name) {
            return Ok(None);
        }
        if config::check_template_name(name).is_err() {
            eprintln!("Template '{template_file}' has a bad slot name: {name}");
            return Ok(None);
        }
        read_text(state, &config::template_part_file(name)).map(Some)
    })?;
    for part in page.template_parts.iter().flatten() {
        if !parts.contains(part) {
            eprintln!("Template '{template_file}' has no slot for part '{part}'");
        }
    }

    let allows = |level: &str| viewer.allows(level);
    let context = RenderContext {
        request_path,
        page_name: &page.name,
        allows: &allows,
    };
    let template = navigation::fill(&template, &site.navigation, &context);

    if !template.contains(PAGE_CONTENT_MARK) {
        eprintln!(
            "Template '{template_file}' has no {PAGE_CONTENT_MARK}; adding the page before </body>"
        );
    }
    Ok((fill_content(template, content), parts))
}

/// Replaces each `<!-- SLOT name -->` with `read(name)`, or with nothing when
/// that is `None`. Returns the names that were filled. Parts are not searched
/// for more slots.
fn expand_slots<E>(
    template: &str,
    mut read: impl FnMut(&str) -> Result<Option<String>, E>,
) -> Result<(String, Vec<String>), E> {
    let mut output = String::with_capacity(template.len());
    let mut filled = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find(SLOT_START) {
        let after_start = &rest[start + SLOT_START.len()..];
        let Some(end) = after_start.find(COMMENT_END) else {
            break;
        };
        output.push_str(&rest[..start]);
        let name = after_start[..end].trim();
        if let Some(markup) = read(name)? {
            output.push_str(&markup);
            filled.push(name.to_owned());
        }
        rest = &after_start[end + COMMENT_END.len()..];
    }
    output.push_str(rest);
    Ok((output, filled))
}

/// Puts `content` at the template's first `<!-- PAGE_CONTENT -->`, or before
/// `</body>` if it has none.
fn fill_content(mut template: String, content: &str) -> String {
    match template.find(PAGE_CONTENT_MARK) {
        Some(index) => template.replace_range(index..index + PAGE_CONTENT_MARK.len(), content),
        None => insert_before_body_end(&mut template, content),
    }
    template
}

/// Answers 404 with the shared 404 page, or plain text if it can't be read.
pub fn not_found(state: &WebState, host: &str, request_path: &str) -> HttpResponse {
    match read_text(state, NOT_FOUND_PAGE) {
        Ok(template) => response::html(
            StatusCode::NOT_FOUND,
            fill_not_found(&template, host, request_path),
        ),
        Err(_) => response::text(StatusCode::NOT_FOUND, "Page not found"),
    }
}

/// Puts the escaped request path and host into the 404 page's placeholders.
fn fill_not_found(template: &str, host: &str, request_path: &str) -> String {
    template
        .replace("{{REQUESTED_PATH}}", &escape_html(request_path))
        .replace("{{CURRENT_HOST}}", &escape_html(host))
}

fn is_allowlisted(
    allowlist: &crate::web::config::SiteAllowlist,
    site_id: &str,
    url_path: &str,
) -> bool {
    allowlist
        .get(site_id)
        .is_some_and(|entries| entries.contains_key(url_path))
}

/// Reads a UTF-8 file under the web root, or returns a 500 response.
fn read_text(state: &WebState, relative_path: &str) -> Result<String, HttpResponse> {
    let error_response =
        || response::text(StatusCode::INTERNAL_SERVER_ERROR, "Could not read page");
    let contents = files::read_confined(&state.root, relative_path).map_err(|error| {
        eprintln!("Could not read '{relative_path}': {error}");
        error_response()
    })?;
    String::from_utf8(contents).map_err(|error| {
        eprintln!("'{relative_path}' is not valid UTF-8: {error}");
        error_response()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_filled_or_removed() {
        let template = "<body><!-- SLOT sidebar --><main><!-- PAGE_CONTENT --></main><!-- SLOT  footer  --></body>";
        let (expanded, filled) = expand_slots(template, |name| {
            Ok::<_, ()>((name == "footer").then(|| format!("[{name}]")))
        })
        .unwrap();
        assert_eq!(
            expanded,
            "<body><main><!-- PAGE_CONTENT --></main>[footer]</body>"
        );
        assert_eq!(filled, ["footer"]);
        assert_eq!(
            fill_content(expanded, "<p>hi <!-- SLOT x --></p>"),
            "<body><main><p>hi <!-- SLOT x --></p></main>[footer]</body>"
        );
    }

    #[test]
    fn content_goes_before_body_end_without_a_mark() {
        assert_eq!(
            fill_content("<body><nav></nav></body>".to_owned(), "<p>x</p>"),
            "<body><nav></nav><p>x</p></body>"
        );
    }

    #[test]
    fn not_found_page_escapes_the_path_and_host() {
        let template =
            "<code>{{REQUESTED_PATH}}</code> on <b>{{CURRENT_HOST}}</b> ({{CURRENT_HOST}})";
        assert_eq!(
            fill_not_found(template, "a\"b.localhost", "/<script>"),
            "<code>/&lt;script&gt;</code> on <b>a&quot;b.localhost</b> (a&quot;b.localhost)"
        );
    }
}
