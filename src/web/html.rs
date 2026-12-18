//! Small helpers for editing page HTML as text.

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn insert_before_head_end(html: &mut String, markup: &str) {
    insert_before_tag(html, "</head>", markup);
}

pub fn insert_before_body_end(html: &mut String, markup: &str) {
    insert_before_tag(html, "</body>", markup);
}

/// Inserts `markup` before the last `tag`, or appends it if `tag` is absent.
fn insert_before_tag(html: &mut String, tag: &str, markup: &str) {
    if markup.is_empty() {
        return;
    }
    match html.to_ascii_lowercase().rfind(tag) {
        Some(index) => html.insert_str(index, markup),
        None => html.push_str(markup),
    }
}

/// Replaces the text of the first `<title>`, or adds a `<title>` to `<head>`.
pub fn replace_title(html: &mut String, title: &str) {
    let lower = html.to_ascii_lowercase();
    if let Some(start) = lower.find("<title") {
        if let Some(open_end) = lower[start..].find('>') {
            let content_start = start + open_end + 1;
            if let Some(content_len) = lower[content_start..].find("</title>") {
                html.replace_range(
                    content_start..content_start + content_len,
                    &escape_html(title),
                );
                return;
            }
        }
    }
    insert_before_head_end(html, &format!("<title>{}</title>", escape_html(title)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_metadata_before_inserting_it_into_html() {
        assert_eq!(
            escape_html("<script a=\"b\">&'"),
            "&lt;script a=&quot;b&quot;&gt;&amp;&#39;"
        );
    }

    #[test]
    fn replaces_the_existing_page_title() {
        let mut html = "<head><title>Old title</title></head>".to_owned();
        replace_title(&mut html, "New title");
        assert_eq!(html, "<head><title>New title</title></head>");
    }

    #[test]
    fn adds_a_title_when_missing() {
        let mut html = "<head></head>".to_owned();
        replace_title(&mut html, "A & B");
        assert_eq!(html, "<head><title>A &amp; B</title></head>");
    }
}
