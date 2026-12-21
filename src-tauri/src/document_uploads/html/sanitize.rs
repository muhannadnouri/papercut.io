//! Parser-based HTML sanitization and text normalization.

use std::borrow::Cow;
use std::collections::HashSet;

use ammonia::Builder;
use kuchikiki::{parse_html, traits::TendrilSink, NodeRef};

use crate::document_uploads::parsed::is_reader_asset_file_name;

/// Sanitize an untrusted HTML document and retain only reader-safe metadata.
///
/// Ammonia is the security boundary: it parses browser-style HTML, allowlists
/// elements/attributes, and validates decoded URL schemes. Rebuilding the outer
/// document keeps title/language/direction metadata without retaining an
/// untrusted head, stylesheet, or document-level attribute.
pub(crate) fn sanitize_html(html: &str) -> String {
    sanitize_reader(html, true)
}

/// External documents cannot opt out of search or narration using saved-draft markers.
pub(in crate::document_uploads) fn sanitize_source_html(html: &str) -> String {
    sanitize_reader(html, false)
}

fn sanitize_reader(html: &str, saved_reader: bool) -> String {
    let document = parse_html().one(html).document_node;
    rewrite_pdf_source_links(&document);
    let title = selected_text(&document, "title");
    let root_language = selected_attribute(&document, "html", "lang").and_then(valid_language);
    let root_direction = selected_attribute(&document, "html", "dir").and_then(valid_direction);
    let body_language = selected_attribute(&document, "body", "lang").and_then(valid_language);
    let body_direction = selected_attribute(&document, "body", "dir").and_then(valid_direction);
    let root_translate = selected_attribute(&document, "html", "translate")
        .and_then(|value| valid_translate(&value));
    let body_translate = selected_attribute(&document, "body", "translate")
        .and_then(|value| valid_translate(&value));
    let body = document
        .select_first("body")
        .ok()
        .map(|node| node.as_node().clone())
        .unwrap_or_else(|| document.clone());

    let mut builder = Builder::default();
    builder
        .add_tags(&["main", "section", "aside", "nav"])
        .add_generic_attributes(&[
            "dir",
            "id",
            "name",
            "data-papercut-section",
            "data-papercut-translation-review",
            "data-papercut-retention-reason",
            "role",
            "epub:type",
            "translate",
        ])
        .add_tag_attributes("a", &["aria-label"])
        .add_tag_attributes("aside", &["aria-label"])
        .add_tag_attributes("p", &["data-papercut-formatting-review"])
        .add_tag_attributes("blockquote", &["data-papercut-formatting-review"])
        .add_tag_attributes(
            "img",
            &[
                "data-papercut-asset",
                "data-papercut-image-error",
                "loading",
                "decoding",
            ],
        )
        .add_allowed_classes("section", &["epub-chapter"])
        .add_tag_attributes("span", &["class"])
        .url_schemes(HashSet::from(["data", "http", "https", "mailto", "tel"]))
        .attribute_filter(move |element, attribute, value| {
            if !saved_reader
                && matches!(
                    attribute,
                    "data-papercut-translation-review"
                        | "data-papercut-retention-reason"
                        | "data-papercut-formatting-review"
                )
            {
                return None;
            }
            filter_reader_attribute(element, attribute, value)
        });
    let safe_body = builder.clean(&serialize_children(&body)).to_string();

    let mut safe = String::from("<!doctype html><html");
    push_document_attributes(
        &mut safe,
        root_language.as_deref(),
        root_direction.as_deref(),
        root_translate,
    );
    safe.push_str("><head>");
    if let Some(title) = title.filter(|title| !title.is_empty()) {
        safe.push_str("<title>");
        safe.push_str(&escape_html_text(&title));
        safe.push_str("</title>");
    }
    safe.push_str("</head><body");
    push_document_attributes(
        &mut safe,
        body_language.as_deref(),
        body_direction.as_deref(),
        body_translate,
    );
    safe.push('>');
    safe.push_str(&safe_body);
    safe.push_str("</body></html>");
    safe
}

// An exported companion link becomes an app-only fragment. The renderer
// resolves it against content-addressed PDFs already in the user's Library.
fn rewrite_pdf_source_links(document: &NodeRef) {
    if let Ok(links) = document.select("a[data-papercut-pdf-link]") {
        for link in links {
            let mut attributes = link.attributes.borrow_mut();
            let Some((id, page)) = attributes
                .get("data-papercut-pdf-link")
                .and_then(|value| value.split_once(':'))
            else {
                continue;
            };
            if id.len() != 64
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                || !page
                    .parse::<u32>()
                    .is_ok_and(|number| (1..=2000).contains(&number) && page == number.to_string())
            {
                continue;
            }
            let href = attributes.get("href");
            if (page == "1" && href == Some("original.pdf"))
                || href == Some(&format!("original.pdf#page={page}"))
            {
                let fragment = format!("#papercut-pdf-{id}:{page}");
                attributes.insert("href", fragment);
            }
        }
    }
}

/// Keep only URLs that the app reader knows how to handle.
///
/// Ammonia validates decoded schemes before this callback. The extra policy
/// rejects cross-file relative links and remote images while retaining local
/// footnotes and the bounded raster data URLs generated by the EPUB importer.
fn filter_reader_attribute<'a>(
    element: &str,
    attribute: &str,
    value: &'a str,
) -> Option<Cow<'a, str>> {
    match (element, attribute) {
        ("span", "class") => line_label_class(value).map(Cow::Borrowed),
        ("p" | "blockquote", "data-papercut-formatting-review") => {
            matches!(value, "true" | "simplified").then_some(Cow::Borrowed(value))
        }
        (_, "translate") => valid_translate(value).map(Cow::Borrowed),
        (_, "data-papercut-translation-review") if matches!(value, "original" | "label") => {
            Some(Cow::Borrowed(value))
        }
        (_, "data-papercut-translation-review") => None,
        (_, "data-papercut-retention-reason") => matches!(
            value,
            "unsupported-source"
                | "protected-destination"
                | "input-limit"
                | "output-limit"
                | "timed-out"
                | "invalid-draft"
                | "reference-label"
                | "formatting"
        )
        .then_some(Cow::Borrowed(value)),
        (_, "role" | "epub:type") => {
            super::super::search_content::safe_role(attribute, value).map(Cow::Owned)
        }
        ("img", "data-papercut-image-error")
            if crate::document_uploads::parsed::IMAGE_ERROR_REASONS.contains(&value) =>
        {
            Some(Cow::Borrowed(value))
        }
        ("img", "data-papercut-image-error") => None,
        (_, "data-papercut-section") if is_section_ordinal(value) => Some(Cow::Borrowed(value)),
        (_, "data-papercut-section") => None,
        ("a", "href") if is_reader_href(value) => Some(Cow::Borrowed(value)),
        ("a", "href") => None,
        ("img", "src") if is_safe_raster_data_url(value) => Some(Cow::Borrowed(value)),
        ("img", "src") => None,
        ("img", "data-papercut-asset") if is_reader_asset_file_name(value) => {
            Some(Cow::Borrowed(value))
        }
        ("img", "data-papercut-asset") => None,
        ("img", "loading") if value == "lazy" => Some(Cow::Borrowed(value)),
        ("img", "loading") => None,
        ("img", "decoding") if value == "async" => Some(Cow::Borrowed(value)),
        ("img", "decoding") => None,
        (_, _) if value.trim_start().to_ascii_lowercase().starts_with("data:") => None,
        _ => Some(Cow::Borrowed(value)),
    }
}

pub(crate) fn line_label_class(value: &str) -> Option<&'static str> {
    value
        .split_ascii_whitespace()
        .any(|c| c == "linenum")
        .then_some("linenum")
}

/// The explicit publisher class supplies the meaning. The shape check prevents
/// a mislabeled sentence or range with units from disappearing from a draft.
pub(crate) fn is_line_label_text(value: &str) -> bool {
    let mut parts = value.trim().split(['-', '–']);
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    parts.next().is_some_and(numeric) && parts.next().is_none_or(numeric) && parts.next().is_none()
}

fn is_section_ordinal(value: &str) -> bool {
    value
        .parse::<usize>()
        .is_ok_and(|ordinal| value == ordinal.to_string())
}

pub(crate) fn is_reader_href(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.starts_with('#')
        || lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
}

fn is_safe_raster_data_url(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    [
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/gif;base64,",
        "data:image/webp;base64,",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

fn selected_text(document: &NodeRef, selector: &str) -> Option<String> {
    document
        .select_first(selector)
        .ok()
        .map(|node| normalize_text(&node.text_contents()))
}

/// Read a local-name attribute regardless of whether parsed XHTML namespaced it.
fn selected_attribute(document: &NodeRef, selector: &str, attribute: &str) -> Option<String> {
    let node = document.select_first(selector).ok()?;
    let attributes = node.attributes.borrow();
    attributes
        .map
        .iter()
        .find(|(name, _)| name.local.as_ref().eq_ignore_ascii_case(attribute))
        .map(|(_, value)| value.value.to_string())
}

fn valid_language(value: String) -> Option<String> {
    let value = value.trim();
    (value.len() <= 64
        && !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-'))
    .then(|| value.to_string())
}

fn valid_direction(value: String) -> Option<String> {
    let value = value.trim().to_ascii_lowercase();
    matches!(value.as_str(), "ltr" | "rtl" | "auto").then_some(value)
}

/// Canonical inert values only; an empty HTML translate attribute means yes.
pub(crate) fn valid_translate(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_lowercase().as_str() {
        "no" => Some("no"),
        "yes" | "" => Some("yes"),
        _ => None,
    }
}

fn push_document_attributes(
    html: &mut String,
    language: Option<&str>,
    direction: Option<&str>,
    translate: Option<&str>,
) {
    if let Some(language) = language {
        html.push_str(" lang=\"");
        html.push_str(language);
        html.push('"');
    }
    if let Some(direction) = direction {
        html.push_str(" dir=\"");
        html.push_str(direction);
        html.push('"');
    }
    if let Some(value) = translate {
        html.push_str(" translate=\"");
        html.push_str(value);
        html.push('"');
    }
}

fn escape_html_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn serialize_children(node: &NodeRef) -> String {
    let mut bytes = Vec::new();
    for child in node.children() {
        if child.serialize(&mut bytes).is_err() {
            return String::new();
        }
    }
    String::from_utf8(bytes).unwrap_or_default()
}

/// Strip all tags to plain text and decode entities.
///
/// Inline markup must not become a word boundary: many EPUBs style drop caps or
/// emphasis as adjacent inline tags, e.g. `<b>C</b><b>ORNELIA</b>`, and the FTS
/// index needs to see the same word a reader sees. Block-like tags still add a
/// separator so neighboring paragraphs do not collapse together.
pub(crate) fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut pos = 0usize;

    while let Some(start_rel) = html[pos..].find('<') {
        let start = pos + start_rel;
        out.push_str(&html[pos..start]);

        let Some(end_rel) = html[start..].find('>') else {
            pos = html.len();
            break;
        };
        let end = start + end_rel;
        if tag_separates_text(&html[start + 1..end]) {
            out.push(' ');
        }
        pos = end + 1;
    }

    out.push_str(&html[pos..]);
    decode_entities(&out)
}

/// Decide whether removing a tag should leave a word boundary in indexed text.
///
/// The list is intentionally a small block/row/line-break set. Inline tags like
/// `b`, `i`, `span`, and `a` are omitted so styled words remain searchable as
/// the continuous text users see.
pub(super) fn tag_separates_text(tag: &str) -> bool {
    matches!(
        tag_name(tag).as_str(),
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "br"
            | "caption"
            | "dd"
            | "div"
            | "dl"
            | "dt"
            | "figcaption"
            | "figure"
            | "footer"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "li"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "td"
            | "th"
            | "tr"
            | "ul"
    )
}

/// Pull the element name out of a raw tag body from the lightweight text scanner.
fn tag_name(tag: &str) -> String {
    tag.trim()
        .trim_start_matches('/')
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

/// Decode the small set of HTML entities that appear in extracted text.
pub(crate) fn decode_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// Collapse all runs of whitespace into single spaces and trim the result.
pub(crate) fn normalize_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_translation_review_markers_survive_resanitization() {
        let safe = sanitize_html("<p data-papercut-translation-review='original'>Source</p><p data-papercut-translation-review='label'>Original</p><p data-papercut-translation-review='translation' onclick='alert(1)'>Target</p>");
        let document = parse_html().one(sanitize_html(&safe)).document_node;
        assert_eq!(
            document
                .select("[data-papercut-translation-review='original']")
                .unwrap()
                .count(),
            1
        );
        assert_eq!(
            document
                .select("[data-papercut-translation-review='label']")
                .unwrap()
                .count(),
            1
        );
        assert_eq!(
            document
                .select("[data-papercut-translation-review='translation'], [onclick]")
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn formatting_review_survives_on_paragraphs_and_blockquotes() {
        let safe = sanitize_html("<p data-papercut-formatting-review='true'>English.</p><blockquote data-papercut-formatting-review='true'>Quote.</blockquote><p data-papercut-formatting-review='false'>Plain.</p><div data-papercut-formatting-review='true'>Other.</div>");
        let twice = sanitize_html(&safe);
        assert_eq!(twice.matches("data-papercut-formatting-review").count(), 2);
        assert!(twice
            .contains("<blockquote data-papercut-formatting-review=\"true\">Quote.</blockquote>"));
        assert!(twice.contains("<p data-papercut-formatting-review=\"true\">English.</p>"));
    }

    #[test]
    fn protection_and_marker_metadata_survive_without_active_attributes() {
        let safe = sanitize_html(
            r#"<html translate="NO" onload="alert(1)"><body translate="Yes">
            <p translate=" no ">user_id</p><p translate="">Translatable</p>
            <span translate="javascript:alert(1)">Invalid</span>
            <a role="button doc-noteref" href='#n' onclick="alert(1)">1</a>
            <a role="doc-backlink" href='#r'>Back</a><a epub:type="noteref" href='#n'>2</a>
            <script>alert(1)</script></body></html>"#,
        );
        let document = parse_html().one(safe.clone()).document_node;
        for (selector, expected) in [("html", "no"), ("body", "yes"), ("p", "no")] {
            assert_eq!(
                document
                    .select_first(selector)
                    .unwrap()
                    .attributes
                    .borrow()
                    .get("translate"),
                Some(expected)
            );
        }
        assert_eq!(
            document
                .select_first("p + p")
                .unwrap()
                .attributes
                .borrow()
                .get("translate"),
            Some("yes")
        );
        assert!(document
            .select_first("span")
            .unwrap()
            .attributes
            .borrow()
            .get("translate")
            .is_none());
        assert_eq!(
            document
                .select_first("a")
                .unwrap()
                .attributes
                .borrow()
                .get("role"),
            Some("doc-noteref")
        );
        assert!(!safe.contains("onclick"));
        assert!(!safe.contains("onload"));
        assert!(!safe.contains("<script"));
        assert!(!safe.contains("javascript:"));
        assert_eq!(sanitize_html(&safe), safe);
    }

    #[test]
    fn removes_active_content_and_decoded_script_urls() {
        let html = r##"
            <html><body onload="alert(1)">
              <script>alert(1)</script><style>body{display:none}</style>
              <a href="java&#x73;cript:alert(2)" onclick="alert(3)">Unsafe</a>
              <svg><a><set attributeName="href" to="javascript:alert(4)"></set>SVG</a></svg>
              <math><annotation-xml encoding="text/html"><style><img src=x onerror=alert(5)></style></annotation-xml></math>
              <a href="#note-1">Footnote</a><p id="note-1" style="color:red">Safe</p>
            </body></html>
        "##;
        let sanitized = sanitize_html(html);

        assert!(!sanitized.contains("alert("));
        assert!(!sanitized.contains("style="));
        assert!(!sanitized.contains("javascript:"));
        assert!(!sanitized.contains("<svg"));
        assert!(!sanitized.contains("<math"));
        assert!(sanitized.contains(r##"href="#note-1""##));
        assert!(sanitized.contains(r#"id="note-1""#));
    }

    #[test]
    fn strips_css_url_variants_and_preserves_readable_text() {
        for function in ["url", "URL", "uRl"] {
            let sanitized = sanitize_html(&format!(
                r#"<style>p {{ background-image: {function}("https://tracker.invalid/pixel"); }}</style>
                <p style='background-image: {function}("https://tracker.invalid/pixel"); color: red'>Readable passage.</p>"#
            ));

            assert!(!sanitized.contains("<style"));
            assert!(!sanitized.contains("style="));
            assert!(!sanitized.contains("tracker.invalid"));
            assert!(sanitized.contains("Readable passage."));
        }
    }

    #[test]
    fn keeps_only_generated_images_and_legacy_raster_data() {
        let asset_name = format!("image-{}.png", "a".repeat(64));
        let svg_name = format!("image-{}.svg", "b".repeat(64));
        let sanitized = sanitize_html(&format!(
            r#"<body>
                <img src="https://example.com/track.png" alt="Remote">
                <img src="data:image/svg+xml;base64,PHN2Zz4=" alt="SVG">
                <img src="data:image/png;base64,iVBORw0KGgo=" alt="Cover">
                <img data-papercut-asset="{asset_name}" loading="lazy" decoding="async" alt="Stored">
                <img data-papercut-asset="{svg_name}" loading="lazy" alt="Stored SVG">
                <object data="{svg_name}"></object>
                <iframe src="{svg_name}"></iframe>
                <a href="{svg_name}" data-papercut-asset="{svg_name}">Unsafe SVG document link</a>
                <img data-papercut-asset="../source.html" alt="Unsafe">
            </body>"#
        ));

        assert!(!sanitized.contains("https://example.com/track.png"));
        assert!(!sanitized.contains("image/svg+xml"));
        assert!(sanitized.contains("data:image/png;base64,iVBORw0KGgo="));
        assert!(sanitized.contains(&asset_name));
        assert_eq!(sanitized.matches(&svg_name).count(), 1);
        assert!(sanitized.contains("loading=\"lazy\""));
        assert!(!sanitized.contains("../source.html"));
    }

    #[test]
    fn keeps_only_canonical_section_ordinals() {
        let sanitized = sanitize_html(
            r#"<body>
                <p data-papercut-section="7">Safe</p>
                <p data-papercut-section="07">Noncanonical</p>
                <p data-papercut-section="-1">Negative</p>
            </body>"#,
        );

        assert!(sanitized.contains(r#"data-papercut-section="7""#));
        assert_eq!(sanitized.matches("data-papercut-section=").count(), 1);
    }

    #[test]
    fn strip_tags_keeps_adjacent_inline_text_together() {
        let text = normalize_text(&strip_tags(
            "<div><b>C</b><b>ORNELIA</b> had <i>always</i> loved Saturnalia.</div>",
        ));

        assert_eq!(text, "CORNELIA had always loved Saturnalia.");
    }

    #[test]
    fn strip_tags_separates_blocks_and_line_breaks() {
        let text = normalize_text(&strip_tags("<p>First</p><p>Second<br/>line</p>"));

        assert_eq!(text, "First Second line");
    }

    #[test]
    fn keeps_title_language_direction_and_epub_chapters() {
        let sanitized = sanitize_html(
            r#"<html lang="ar" dir="rtl"><head><title>عنوان آمن</title></head>
               <body lang="ar-SA"><section class="epub-chapter" id="chapter-1">نص آمن</section></body></html>"#,
        );

        assert!(sanitized.contains(r#"<html lang="ar" dir="rtl">"#));
        assert!(sanitized.contains("<title>عنوان آمن</title>"));
        assert!(sanitized.contains(r#"<body lang="ar-SA">"#));
        assert!(sanitized.contains(r#"class="epub-chapter""#));
        assert!(sanitized.contains(r#"id="chapter-1""#));
    }
}
