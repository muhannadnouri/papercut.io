//! Shared HTML parsing helpers for translation.
//!
//! Kuchikiki's parser returns a sink wrapper whose `document_node` is the DOM
//! most translation code wants to work with. Keeping that detail here lets the
//! renderer and quality gates accept `NodeRef` consistently instead of leaking
//! parser internals into every call site.

use kuchikiki::{parse_html, traits::TendrilSink, NodeRef};

/// Parse reader/generated HTML into the document node used by DOM transforms.
pub(crate) fn parse_html_document(html: impl Into<String>) -> NodeRef {
    parse_html().one(html.into()).document_node
}

// Only the experiment supplies a verified page URL before the ordinary sanitizer.
#[cfg(test)]
pub(super) fn publisher_markup(markup: &str, publisher: Option<&tauri::Url>) -> NodeRef {
    let source = parse_html_document(markup);
    if let Some(base) = publisher {
        for link in source.select("a[href]").unwrap() {
            let mut attrs = link.attributes.borrow_mut();
            let href = attrs.get("href").unwrap();
            if href.is_empty()
                || href.starts_with(['#', '\\'])
                || href.starts_with("//")
                || href.trim() != href
                || tauri::Url::parse(href).is_ok()
            {
                continue;
            }
            if let Ok(url) = base.join(href) {
                if url.origin() == base.origin() {
                    attrs.insert("href", url.to_string());
                }
            }
        }
    }
    source
}
