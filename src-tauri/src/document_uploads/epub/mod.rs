//! EPUB import parser.
//!
//! Reads EPUB container metadata and OPF spine order, extracts spine XHTML into a
//! sanitized generated reading HTML document, then reuses the shared section
//! extraction path so search and TTS stay format-agnostic.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

use roxmltree::Document;
use zip::ZipArchive;

use super::html::{
    emphasis::{Normalizer, SourceKind},
    extract_body_inner, normalize_text, parsed_html_document, strip_tags, SOURCE_EMPHASIS_POLICY,
};
use super::parsed::{ParsedDocument, ParsedDocumentCover, SourceFormatting};

mod assets;
mod inline_svg;
mod outline;
mod stored_outline;
#[cfg(feature = "native-tts-core")]
pub(crate) use stored_outline::audiobook_outline;
pub(crate) use stored_outline::{
    normalize_audiobook_outline, read_outline_bytes, upgrade_missing_outline,
    validate_transfer_outline, MAX_OUTLINE_BYTES, OUTLINE_FILE_NAME,
};
pub(super) use stored_outline::{read_outline, store_outline};
mod paths;
mod render;
mod rewrite;
mod stylesheets;

use assets::{load_cover_asset, load_image_assets, LoadedImageAssets, ManifestItem};
use paths::{opf_base_dir, resolve_archive_path};
use render::{render_chapter, render_reading_html};
use rewrite::{collect_fragment_anchors, collect_image_paths, rewrite_epub_fragment};

pub(crate) use assets::externalize_inline_image_assets;

const CONTAINER_PATH: &str = "META-INF/container.xml";
const MAX_MIMETYPE_BYTES: u64 = 128;
const MAX_CONTAINER_XML_BYTES: u64 = 1024 * 1024;
const MAX_OPF_BYTES: u64 = 8 * 1024 * 1024;
const MAX_CHAPTER_TEXT_BYTES: u64 = 20 * 1024 * 1024;
const MAX_TOTAL_CHAPTER_TEXT_BYTES: u64 = 120 * 1024 * 1024;
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";

#[cfg(test)]
mod emphasis_tests;
#[cfg(test)]
mod stylesheet_tests;

/// Parse an EPUB archive into Papercut's format-neutral document shape.
///
/// Search, Find, and narration share the generated reading HTML. Publisher outline
/// entries are returned separately and point to anchors in that reading copy.
pub(crate) fn parse_epub_document(
    bytes: &[u8],
    fallback_title: &str,
) -> Result<ParsedDocument, String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|err| format!("EPUB is not a readable ZIP archive: {err}"))?;
    archive
        .validate_header_consistency()
        .map_err(|err| format!("EPUB ZIP archive is inconsistent: {err}"))?;
    validate_mimetype(&mut archive)?;

    let container = read_zip_text_limited(&mut archive, CONTAINER_PATH, MAX_CONTAINER_XML_BYTES)?;
    let opf_path = parse_container_path(&container)?;
    let opf = read_zip_text_limited(&mut archive, &opf_path, MAX_OPF_BYTES)?;
    let package = parse_opf(&opf, &opf_path, fallback_title)?;

    if package.spine_items.is_empty() {
        return Err("EPUB package has no readable spine items".into());
    }

    let cover =
        load_cover_asset(&mut archive, package.cover.as_ref()).map(|cover| ParsedDocumentCover {
            media_type: cover.media_type,
            file_name: cover.file_name,
            bytes: cover.bytes,
        });
    let mut image_assets = LoadedImageAssets::default();
    let mut chapter_drafts = Vec::new();
    let mut referenced_image_paths = HashSet::new();
    let mut total_chapter_text_bytes = 0u64;
    // One budget spans the complete book; no chapter may reset exhausted CSS work.
    let mut normalizer = Normalizer::default();
    let manifest_css: HashSet<&str> = package.css_paths.iter().map(String::as_str).collect();
    let mut source_formatting = SourceFormatting {
        policy: SOURCE_EMPHASIS_POLICY.into(),
        warnings: Vec::new(),
    };
    for (index, item) in package.spine_items.iter().enumerate() {
        let chapter_path = &item.href;
        let mut raw = read_zip_text_limited(&mut archive, chapter_path, MAX_CHAPTER_TEXT_BYTES)?;
        total_chapter_text_bytes = total_chapter_text_bytes
            .checked_add(raw.len() as u64)
            .ok_or_else(|| "EPUB chapter text is too large to import".to_string())?;
        if total_chapter_text_bytes > MAX_TOTAL_CHAPTER_TEXT_BYTES {
            return Err("EPUB chapter text is too large to import".into());
        }
        let source_kind = if item.media_type.eq_ignore_ascii_case("text/html") {
            SourceKind::Html
        } else {
            SourceKind::Xhtml
        };
        let xml = parse_chapter_xml(&raw);
        let ChapterMetadata {
            language,
            direction,
            body_id,
            translate,
        } = extract_chapter_metadata(&raw, &item.media_type, xml.as_ref());
        let externalized = inline_svg::externalize_inline_svgs(
            &raw,
            xml.as_ref(),
            source_kind,
            chapter_path,
            &mut archive,
            &package.manifest,
            &mut image_assets,
        );
        drop(xml);
        raw = externalized.html;
        // Only XML self-closes non-void tags; HTML must retain its own parsing semantics.
        // Keep the head/html/body through normalization for sheet detection and inheritance.
        let normalized = if let Some(warning) = externalized.stylesheet_warning {
            super::html::emphasis::Normalized {
                html: normalize_empty_xhtml_elements(&raw, source_kind),
                warning: Some(warning),
            }
        } else {
            normalizer.normalize_with(
                &normalize_empty_xhtml_elements(&raw, source_kind),
                source_kind,
                |href| stylesheets::resolve(chapter_path, href, &manifest_css),
                |path, limit| stylesheets::read(&mut archive, path, limit),
            )
        };
        if let Some(warning) = normalized.warning {
            if !source_formatting
                .warnings
                .iter()
                .any(|value| value == warning)
            {
                source_formatting.warnings.push(warning.into());
            }
        }
        let body = extract_body_inner(&normalized.html).unwrap_or(normalized.html.as_str());
        let sanitized = sanitize_epub_fragment(body, source_kind);
        let image_paths = collect_image_paths(&sanitized, chapter_path);
        if normalize_text(&strip_tags(&sanitized)).is_empty()
            && image_paths.is_empty()
            && !sanitized.contains("data-papercut-image-error=")
        {
            continue;
        }
        referenced_image_paths.extend(image_paths.iter().cloned());
        chapter_drafts.push(ChapterDraft {
            index,
            path: chapter_path.clone(),
            anchors: collect_fragment_anchors(&sanitized, body_id),
            sanitized,
            image_paths,
            language,
            direction,
            translate,
        });
    }

    load_image_assets(
        &mut archive,
        &package.manifest,
        &referenced_image_paths,
        &mut image_assets,
    );
    if !chapter_drafts.iter().any(|chapter| {
        !normalize_text(&strip_tags(&chapter.sanitized)).is_empty()
            || chapter
                .image_paths
                .iter()
                .any(|path| image_assets.paths.contains_key(path))
    }) {
        return Err("EPUB did not contain readable text or supported images".into());
    }
    let targets = chapter_drafts
        .iter_mut()
        .map(|chapter| {
            (
                chapter.path.clone(),
                (chapter.index, std::mem::take(&mut chapter.anchors)),
            )
        })
        .collect();
    let outline = outline::load(&mut archive, &package, &targets);

    let mut chapters = Vec::new();
    for chapter in chapter_drafts {
        let rewritten = rewrite_epub_fragment(
            &chapter.sanitized,
            &chapter.path,
            chapter.index,
            &targets,
            &image_assets,
        );
        chapters.push(render_chapter(
            chapter.index,
            &chapter.path,
            &rewritten,
            chapter.language.as_deref(),
            chapter.direction.as_deref(),
            chapter.translate,
        ));
    }

    if chapters.is_empty() {
        return Err("EPUB did not contain readable text".into());
    }

    let view_html = render_reading_html(
        &package.title,
        &chapters,
        package.language.as_deref(),
        package.direction.as_deref(),
    );
    let mut parsed = parsed_html_document(package.title, "epub", view_html);
    parsed.source_formatting = Some(source_formatting);
    if parsed.sections.is_empty() {
        return Err("EPUB did not contain readable sections".into());
    }
    parsed.cover = cover;
    parsed.outline = outline;
    parsed.assets = image_assets.files;
    Ok(parsed)
}

struct ParsedPackage {
    title: String,
    language: Option<String>,
    direction: Option<String>,
    spine_items: Vec<ManifestItem>,
    nav: Option<String>,
    ncx: Option<String>,
    manifest: Vec<ManifestItem>,
    css_paths: HashSet<String>,
    cover: Option<ManifestItem>,
}

struct ChapterDraft {
    index: usize,
    path: String,
    sanitized: String,
    anchors: rewrite::FragmentAnchors,
    image_paths: HashSet<String>,
    language: Option<String>,
    direction: Option<String>,
    translate: Option<&'static str>,
}

/// Verify the EPUB-required `mimetype` entry before trusting the ZIP contents.
///
/// This is a fast user-facing guard, not a full EPUB conformance check. Many
/// malformed ZIPs can still fail later with a more specific container/OPF error.
fn validate_mimetype<R: Read + std::io::Seek>(archive: &mut ZipArchive<R>) -> Result<(), String> {
    let value = match read_zip_text_limited(archive, "mimetype", MAX_MIMETYPE_BYTES) {
        Ok(value) => value,
        Err(err) if err.contains("is missing or unreadable") => {
            return Err("EPUB is missing required mimetype entry".into());
        }
        Err(err) => return Err(err),
    };
    if value.trim() != "application/epub+zip" {
        return Err("Selected file is not an EPUB archive".into());
    }
    Ok(())
}

/// Read `META-INF/container.xml` and locate the OPF package document.
///
/// The OPF path becomes the base for all manifest-relative hrefs.
fn parse_container_path(xml: &str) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|err| format!("Invalid EPUB container.xml: {err}"))?;
    let rootfile = doc
        .descendants()
        .find(|node| node.has_tag_name("rootfile"))
        .ok_or_else(|| "EPUB container is missing rootfile".to_string())?;
    rootfile
        .attribute("full-path")
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| "EPUB container rootfile is missing full-path".into())
}

/// Parse OPF metadata, manifest, and spine into normalized archive paths.
///
/// The spine controls reading order. Resolve declared navigation files through the
/// manifest because the publisher can provide contents outside the spine.
fn parse_opf(opf: &str, opf_path: &str, fallback_title: &str) -> Result<ParsedPackage, String> {
    let doc =
        Document::parse(opf).map_err(|err| format!("Invalid EPUB package document: {err}"))?;
    let base = opf_base_dir(opf_path);
    let title = doc
        .descendants()
        .find(|node| node.tag_name().name() == "title")
        .and_then(|node| node.text())
        .map(normalize_text)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| fallback_title.to_string());
    let language = document_language(
        doc.descendants()
            .find(|node| node.tag_name().name() == "language")
            .and_then(|node| node.text())
            .or_else(|| doc.root_element().attribute("lang"))
            .or_else(|| doc.root_element().attribute((XML_NAMESPACE, "lang"))),
    );
    let direction = document_direction(doc.root_element().attribute("dir"));

    let epub2_cover_id = doc
        .descendants()
        .find(|node| {
            node.tag_name().name() == "meta"
                && node
                    .attribute("name")
                    .is_some_and(|name| name.eq_ignore_ascii_case("cover"))
        })
        .and_then(|node| node.attribute("content"))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(ToOwned::to_owned);

    let mut nav = None;
    let mut manifest_by_id = HashMap::new();
    let mut manifest = Vec::new();
    let mut css_paths = HashSet::new();
    let mut cover = None;
    for item in doc
        .descendants()
        .filter(|node| node.tag_name().name() == "item")
    {
        let Some(id) = item.attribute("id") else {
            continue;
        };
        let Some(href) = item.attribute("href") else {
            continue;
        };
        let properties = item
            .attribute("properties")
            .unwrap_or_default()
            .split_ascii_whitespace();
        let media_type = item.attribute("media-type").unwrap_or_default().to_string();
        // Unhandled XML bases or nonlocal URL syntax cannot certify an archive-local CSS source.
        if media_type.eq_ignore_ascii_case("text/css")
            && !item
                .ancestors()
                .any(|node| node.attribute((XML_NAMESPACE, "base")).is_some())
        {
            if let Ok(path) = stylesheets::local_path(&base, href) {
                css_paths.insert(path);
            }
        }
        let item = ManifestItem {
            href: resolve_archive_path(&base, href)?,
            media_type,
        };
        if nav.is_none() && properties.clone().any(|p| p == "nav") {
            nav = Some(item.href.clone());
        }
        if cover.is_none() && properties.clone().any(|p| p == "cover-image") {
            cover = Some(item.clone());
        }
        manifest_by_id.insert(id.to_string(), item.clone());
        manifest.push(item);
    }

    if cover.is_none() {
        cover = epub2_cover_id
            .as_deref()
            .and_then(|id| manifest_by_id.get(id))
            .cloned();
    }

    let mut spine_items = Vec::new();
    for itemref in doc
        .descendants()
        .filter(|node| node.tag_name().name() == "itemref")
    {
        let Some(idref) = itemref.attribute("idref") else {
            continue;
        };
        let Some(item) = manifest_by_id.get(idref) else {
            continue;
        };
        if is_readable_spine_item(&item.media_type, &item.href) {
            spine_items.push(item.clone());
        }
    }

    let ncx = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("spine"))
        .and_then(|n| n.attribute("toc"))
        .and_then(|id| manifest_by_id.get(id))
        .map(|item| item.href.clone());
    Ok(ParsedPackage {
        nav,
        ncx,
        title,
        language,
        direction,
        spine_items,
        manifest,
        css_paths,
        cover,
    })
}

/// Share one XML tree between chapter metadata and inline SVG extraction. Ordinary
/// doctypes are common in EPUBs, but expanded entities would invalidate SVG source ranges.
fn parse_chapter_xml(raw: &str) -> Option<Document<'_>> {
    if raw.contains("<!ENTITY") {
        return None;
    }
    Document::parse_with_options(
        raw,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .ok()
}

#[derive(Debug, Default, PartialEq, Eq)]
struct ChapterMetadata {
    language: Option<String>,
    direction: Option<String>,
    body_id: Option<String>,
    translate: Option<&'static str>,
}

fn inherited_translate(body: Option<&str>, root: Option<&str>) -> Option<&'static str> {
    body.and_then(super::html::valid_translate)
        .or_else(|| root.and_then(super::html::valid_translate))
}

/// XHTML permits a self-closing style element that an HTML parser would treat as
/// the start of raw text. Declared HTML and malformed chapters keep HTML recovery.
fn extract_chapter_metadata(
    html: &str,
    media_type: &str,
    xml: Option<&Document>,
) -> ChapterMetadata {
    use kuchikiki::{parse_html, traits::TendrilSink};

    let xhtml_root = xml
        .filter(|_| !media_type.eq_ignore_ascii_case("text/html"))
        .map(Document::root_element)
        .filter(|root| root.has_tag_name("html"));
    if let Some(root) = xhtml_root {
        if let Some(body) = root.children().find(|node| {
            node.has_tag_name("body") && node.tag_name().namespace() == root.tag_name().namespace()
        }) {
            let language = body
                .attribute("lang")
                .or(body.attribute((XML_NAMESPACE, "lang")))
                .or(root.attribute("lang"))
                .or(root.attribute((XML_NAMESPACE, "lang")));
            return ChapterMetadata {
                language: document_language(language),
                direction: document_direction(body.attribute("dir").or(root.attribute("dir"))),
                body_id: body.attribute("id").map(str::to_owned),
                translate: inherited_translate(
                    body.attribute("translate"),
                    root.attribute("translate"),
                ),
            };
        }
    }
    let doc = parse_html().one(html).document_node;
    let (Ok(root), Ok(body)) = (doc.select_first("html"), doc.select_first("body")) else {
        return ChapterMetadata::default();
    };
    let root = root.attributes.borrow();
    let body = body.attributes.borrow();
    let language = document_language(
        body.get("lang")
            .or(body.get("xml:lang"))
            .or(root.get("lang"))
            .or(root.get("xml:lang")),
    );
    let direction = document_direction(body.get("dir").or(root.get("dir")));
    ChapterMetadata {
        language,
        direction,
        body_id: body.get("id").map(str::to_owned),
        translate: inherited_translate(body.get("translate"), root.get("translate")),
    }
}

fn document_language(value: Option<&str>) -> Option<String> {
    let language = value?.trim();
    (!language.is_empty()
        && language.len() <= 64
        && language
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-'))
    .then(|| language.to_string())
}

fn document_direction(value: Option<&str>) -> Option<String> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "ltr" => Some("ltr".into()),
        "rtl" => Some("rtl".into()),
        "auto" => Some("auto".into()),
        _ => None,
    }
}

/// Decide whether a spine item is text-like enough for the generated reader.
///
/// EPUBs in the wild often have incomplete or inconsistent media types, so we
/// accept common XHTML/HTML extensions as a pragmatic fallback.
fn is_readable_spine_item(media_type: &str, href: &str) -> bool {
    matches!(media_type, "application/xhtml+xml" | "text/html")
        || href.ends_with(".xhtml")
        || href.ends_with(".html")
        || href.ends_with(".htm")
}

/// Read a ZIP member as UTF-8 text only when its decompressed size fits a cap.
///
/// The upload limit caps compressed EPUB bytes, not inflated ZIP entries. Checking
/// both declared and actual bytes keeps malformed EPUBs from expanding into an
/// unbounded allocation while still producing errors that name the failing entry.
fn read_zip_text_limited<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    path: &str,
    max_bytes: u64,
) -> Result<String, String> {
    let mut file = archive
        .by_name(path)
        .map_err(|err| format!("EPUB entry {path} is missing or unreadable: {err}"))?;
    if file.size() > max_bytes {
        return Err(format!("EPUB entry {path} exceeds the text size limit"));
    }

    let mut bytes = Vec::with_capacity(file.size().min(max_bytes) as usize);
    file.by_ref()
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Failed to read EPUB entry {path}: {err}"))?;
    if bytes.len() as u64 > max_bytes {
        return Err(format!("EPUB entry {path} exceeds the text size limit"));
    }

    String::from_utf8(bytes)
        .map_err(|err| format!("EPUB entry {path} is not valid UTF-8 text: {err}"))
}

/// Sanitize one XHTML body fragment while preserving anchorable ids/names.
///
/// IDs are needed for TOC links, footnotes, and backlinks. We preserve them here
/// and prefix them later so duplicate ids across chapters cannot collide.
fn sanitize_epub_fragment(fragment: &str, kind: SourceKind) -> String {
    let normalized = normalize_empty_xhtml_elements(fragment, kind);
    let annotated = rewrite::annotate_image_issues(&normalized);
    let mut builder = ammonia::Builder::default();
    builder.add_tags(&["aside", "nav", "section"]);
    builder.add_tag_attributes("span", &["class"]);
    builder.add_generic_attributes(&["id", "name", "role", "epub:type", "translate"]);
    builder.attribute_filter(|element, attribute, value| {
        if element == "span" && attribute == "class" {
            super::html::line_label_class(value).map(std::borrow::Cow::Borrowed)
        } else if matches!(attribute, "role" | "epub:type") {
            super::search_content::safe_role(attribute, value).map(std::borrow::Cow::Owned)
        } else if attribute == "translate" {
            super::html::valid_translate(value).map(std::borrow::Cow::Borrowed)
        } else {
            Some(std::borrow::Cow::Borrowed(value))
        }
    });
    builder.add_tag_attributes("img", &["data-papercut-image-error"]);
    builder.clean(&annotated).to_string()
}

/// Preserve XHTML empty-element semantics before parsing fragments as HTML.
///
/// HTML parsers do not self-close non-void tags such as `<a/>`, `<div/>`, or
/// `<pre/>`; leaving them intact can wrap the rest of a chapter in that element.
/// Keep genuine HTML void tags unchanged and expand every other XHTML empty tag.
/// HTML inputs must bypass this pass: their self-closing flag does not close a span/em/etc.
fn normalize_empty_xhtml_elements(fragment: &str, kind: SourceKind) -> String {
    if kind == SourceKind::Html {
        return fragment.to_owned();
    }
    let mut out = String::with_capacity(fragment.len());
    let mut pos = 0usize;

    while let Some(start_rel) = fragment[pos..].find('<') {
        let start = pos + start_rel;
        out.push_str(&fragment[pos..start]);

        let name_start = start + 1;
        let name_end = fragment[name_start..]
            .find(|ch: char| !is_xhtml_tag_name_char(ch))
            .map(|offset| name_start + offset)
            .unwrap_or(fragment.len());
        if name_end == name_start {
            out.push('<');
            pos = name_start;
            continue;
        }

        let Some(end) = find_xhtml_tag_end(fragment, name_end) else {
            out.push_str(&fragment[start..]);
            return out;
        };
        let tag_name = &fragment[name_start..name_end];
        let tag_inner = fragment[start + 1..end].trim_end();
        if let Some(open_inner) = tag_inner
            .strip_suffix('/')
            .filter(|_| !is_html_void_element(tag_name))
        {
            out.push('<');
            out.push_str(open_inner.trim_end());
            out.push_str("></");
            out.push_str(tag_name);
            out.push('>');
        } else {
            out.push_str(&fragment[start..=end]);
        }
        pos = end + 1;
    }

    out.push_str(&fragment[pos..]);
    out
}

fn is_xhtml_tag_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '-' | ':' | '_')
}

/// Locate `>` outside quoted attributes so values containing angle brackets do
/// not make the XHTML compatibility pass split a tag early.
fn find_xhtml_tag_end(fragment: &str, from: usize) -> Option<usize> {
    let mut quote = None;
    for (offset, ch) in fragment[from..].char_indices() {
        match quote {
            Some(active) if ch == active => quote = None,
            Some(_) => {}
            None if matches!(ch, '\'' | '"') => quote = Some(ch),
            None if ch == '>' => return Some(from + offset),
            None => {}
        }
    }
    None
}

fn is_html_void_element(tag_name: &str) -> bool {
    [
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
        "source", "track", "wbr",
    ]
    .iter()
    .any(|candidate| tag_name.eq_ignore_ascii_case(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::CompressionMethod;

    #[test]
    fn resolves_manifest_paths_against_opf_dir() {
        assert_eq!(
            resolve_archive_path("OPS", "chapter.xhtml").unwrap(),
            "OPS/chapter.xhtml"
        );
        assert_eq!(
            resolve_archive_path("OPS/text", "../chapter.xhtml").unwrap(),
            "OPS/chapter.xhtml"
        );
        assert_eq!(
            resolve_archive_path("", "text/chapter%201.xhtml#frag").unwrap(),
            "text/chapter 1.xhtml"
        );
    }

    #[test]
    fn rejects_paths_that_escape_root() {
        assert!(resolve_archive_path("", "../chapter.xhtml").is_err());
    }

    #[test]
    fn rejects_text_zip_entries_over_limit() {
        let mut archive = Vec::new();
        {
            let cursor = Cursor::new(&mut archive);
            let mut zip = zip::ZipWriter::new(cursor);
            let deflated =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file("OPS/text/chapter.xhtml", deflated).unwrap();
            zip.write_all(b"123456789").unwrap();
            zip.finish().unwrap();
        }

        let mut zip = ZipArchive::new(Cursor::new(archive)).unwrap();
        let err = read_zip_text_limited(&mut zip, "OPS/text/chapter.xhtml", 8).unwrap_err();
        assert!(err.contains("exceeds the text size limit"));
    }

    #[test]
    fn normalizes_empty_xhtml_non_void_elements_before_html_parsing() {
        let normalized = normalize_empty_xhtml_elements(
            r#"<h2><a id="chap01"/>I.</h2><div/><pre/><p>After</p>"#,
            SourceKind::Xhtml,
        );

        assert_eq!(
            normalized,
            r#"<h2><a id="chap01"></a>I.</h2><div></div><pre></pre><p>After</p>"#
        );
    }

    #[test]
    fn preserves_html_void_elements_and_quoted_angle_brackets() {
        let normalized = normalize_empty_xhtml_elements(
            r#"<a title="1 > 0"/><br/><img src="cover.jpg"/><hr/>"#,
            SourceKind::Xhtml,
        );

        assert_eq!(
            normalized,
            r#"<a title="1 > 0"></a><br/><img src="cover.jpg"/><hr/>"#
        );
    }

    #[test]
    fn self_closing_xhtml_anchor_does_not_wrap_chapter_prose() {
        let sanitized = sanitize_epub_fragment(
            r#"<h2><a id="chap01"/>I.</h2><p>Body</p>"#,
            SourceKind::Xhtml,
        );

        let anchor_end = sanitized.find("</a>").expect("anchor should be preserved");
        let heading_text = sanitized
            .find("I.</h2>")
            .expect("heading should be preserved");
        let body_text = sanitized.find("Body").expect("body should be preserved");

        assert!(anchor_end < heading_text);
        assert!(anchor_end < body_text);
        assert_eq!(sanitized.matches("id=\"chap01\"").count(), 1);
    }

    #[test]
    fn chapter_sanitizer_strips_css_url_variants() {
        for function in ["url", "URL", "uRl"] {
            let sanitized = sanitize_epub_fragment(
                &format!(
                    r#"<style>p {{ background-image: {function}("https://tracker.invalid/pixel"); }}</style>
                <p id="passage" style='background-image: {function}("https://tracker.invalid/pixel"); color: red'>Readable passage.</p>"#
                ),
                SourceKind::Xhtml,
            );

            assert!(!sanitized.contains("<style"));
            assert!(!sanitized.contains("style="));
            assert!(!sanitized.contains("tracker.invalid"));
            assert!(sanitized.contains(r#"id="passage""#));
            assert!(sanitized.contains("Readable passage."));
        }
    }

    #[test]
    fn note_roles_survive_both_epub_and_reader_sanitizers() {
        let safe = sanitize_epub_fragment(
            r#"<aside epub:type="footnote" id="note" onclick="alert(1)"><p>Harbor note.</p></aside>
            <section role="doc-bibliography button"><p>A citation.</p></section>
            <p>港 Ferry routes. <span epub:type="footnote"><b>Inline note.</b></span> Island stops.</p>"#,
            SourceKind::Xhtml,
        );
        let parsed = parsed_html_document(
            "Transit guide".into(),
            "epub",
            crate::document_uploads::html::sanitize_html(&safe),
        );
        assert_eq!(parsed.sections.len(), 3);
        assert!(parsed.sections[..2]
            .iter()
            .all(|section| section.body_ranges == Some(Vec::new())));
        assert_eq!(
            crate::document_uploads::search_content::body_text(
                &parsed.sections[2].text,
                parsed.sections[2].body_ranges.as_ref().unwrap()
            ),
            "港 Ferry routes.\nIsland stops."
        );
        assert!(parsed.sections[2].text.contains("Inline note."));
        assert!(parsed.view_html.contains("id=\"note\""));
        assert!(!parsed.view_html.contains("onclick"));
        assert!(parsed.view_html.contains("role=\"doc-bibliography\""));
    }

    #[test]
    fn imported_epub_preserves_translation_metadata_through_reader_sanitization() {
        let mut bytes = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut bytes));
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            for (name, content) in [
                ("mimetype", "application/epub+zip"),
                ("META-INF/container.xml", flat_container_xml()),
                (
                    "content.opf",
                    r#"<package><metadata><title>Metadata fixture</title></metadata><manifest><item id="chapter" href="chapter.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="chapter"/></spine></package>"#,
                ),
                (
                    "chapter.xhtml",
                    r#"<!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" translate="no"><body translate="yes"><p translate="NO">user_id</p><p id="r">Texte<a role="doc-noteref button" epub:type="noteref" href='#n'>1</a>.</p><p id="n">Note<a role="doc-backlink" href='#r'>Back</a>.</p><span translate="invalid" onclick="alert(1)">Safe</span></body></html>"#,
                ),
            ] {
                zip.start_file(name, options).unwrap();
                zip.write_all(content.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        let parsed = parse_epub_document(&bytes, "Fallback").unwrap();
        let reader = crate::document_uploads::sanitize_html(&parsed.view_html);
        use kuchikiki::{parse_html, traits::TendrilSink};
        let document = parse_html().one(reader.clone()).document_node;
        assert_eq!(
            document
                .select_first("section.epub-chapter")
                .unwrap()
                .attributes
                .borrow()
                .get("translate"),
            Some("yes")
        );
        assert_eq!(
            document
                .select_first("p")
                .unwrap()
                .attributes
                .borrow()
                .get("translate"),
            Some("no")
        );
        for selector in [
            "a[role=doc-noteref]",
            "a[role=doc-backlink]",
            "a[epub\\:type=noteref]",
        ] {
            assert!(document.select_first(selector).is_ok(), "{selector}");
        }
        assert!(document.select_first("span[translate]").is_err());
        assert!(!reader.contains("onclick"));
        assert!(reader.contains("href=\"#ch0-n\""));
        assert!(reader.contains("href=\"#ch0-r\""));
        for (raw, expected) in [
            (
                r#"<html translate="no"><body><p>Protected</p></body></html>"#,
                Some("no"),
            ),
            (
                r#"<html translate="no"><body translate="invalid"/></html>"#,
                Some("no"),
            ),
            (
                r#"<!DOCTYPE html [<!ENTITY flag "no">]><html translate="&flag;"><body/></html>"#,
                None,
            ),
        ] {
            let metadata = extract_chapter_metadata(
                raw,
                "application/xhtml+xml",
                parse_chapter_xml(raw).as_ref(),
            );
            assert_eq!(metadata.translate, expected);
        }
    }

    #[test]
    fn imports_body_outline_target_after_self_closing_style() {
        let opf = r#"<package><manifest>
            <item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/>
            <item id="c" href="chapter.xhtml" media-type="application/xhtml+xml"/>
            </manifest><spine><itemref idref="c"/></spine></package>"#;
        let nav = r#"<nav xmlns="http://www.w3.org/1999/xhtml" xmlns:e="http://www.idpf.org/2007/ops" e:type="toc"><ol><li><a href="chapter.xhtml#opening">Opening</a></li></ol></nav>"#;
        let chapter = r#"<!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml" lang="en" dir="ltr"><head><style/></head><body xml:lang="ar" dir="rtl" translate="no" id="opening"><p>نص الفصل</p></body></html>"#;
        let mut book = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (path, content) in [
            ("mimetype", "application/epub+zip"),
            (CONTAINER_PATH, container_xml()),
            ("OPS/package.opf", opf),
            ("OPS/nav.xhtml", nav),
            ("OPS/chapter.xhtml", chapter),
        ] {
            book.start_file(
                path,
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .unwrap();
            book.write_all(content.as_bytes()).unwrap();
        }
        let bytes = book.finish().unwrap().into_inner();
        let parsed = parse_epub_document(&bytes, "Fixture").unwrap();
        let [entry] = parsed.outline.as_slice() else {
            panic!("expected the body target to resolve")
        };
        assert_eq!(entry.target.as_deref(), Some("chapter-0"));
        assert!(parsed.view_html.contains(
            r#"id="chapter-0" data-source="OPS/chapter.xhtml" lang="ar" dir="rtl" translate="no""#
        ));
        assert!(parsed
            .sections
            .iter()
            .any(|section| section.text.contains("نص الفصل")));
    }

    #[test]
    fn declared_html_keeps_case_insensitive_attributes_even_when_well_formed_xml() {
        let raw = r#"<html><body LANG="ar" DIR="rtl" ID="opening"></body></html>"#;
        let xml = parse_chapter_xml(raw).unwrap();
        assert_eq!(
            extract_chapter_metadata(raw, "text/html", Some(&xml)),
            ChapterMetadata {
                language: Some("ar".into()),
                direction: Some("rtl".into()),
                body_id: Some("opening".into()),
                translate: None
            }
        );
    }

    #[test]
    fn preserves_package_and_chapter_language_direction() {
        let package = parse_opf(
            r#"<package dir="rtl"><metadata><title>Arabic Book</title><language>ar</language></metadata><manifest><item id="c1" href="chapter.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#,
            "OPS/package.opf",
            "Fallback",
        )
        .unwrap();
        assert_eq!(package.language.as_deref(), Some("ar"));
        assert_eq!(package.direction.as_deref(), Some("rtl"));

        let raw = r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en" dir="ltr"><body lang="ar" dir="rtl" id="opening"><br><p>نص</p></body></html>"#;
        let ChapterMetadata {
            language,
            direction,
            body_id,
            translate,
        } = extract_chapter_metadata(
            raw,
            "application/xhtml+xml",
            parse_chapter_xml(raw).as_ref(),
        );
        assert_eq!(body_id.as_deref(), Some("opening"));
        assert_eq!(language.as_deref(), Some("ar"));
        assert_eq!(direction.as_deref(), Some("rtl"));

        let chapter = render_chapter(
            0,
            "chapter.xhtml",
            "<p>نص</p>",
            language.as_deref(),
            direction.as_deref(),
            translate,
        );
        let html = render_reading_html(
            &package.title,
            &[chapter],
            package.language.as_deref(),
            package.direction.as_deref(),
        );
        assert!(html.contains(r#"<html lang="ar" dir="rtl">"#));
        assert!(html.contains(r#"<section class="epub-chapter" id="chapter-0" data-source="chapter.xhtml" lang="ar" dir="rtl">"#));
    }

    #[test]
    fn epub_rejects_inconsistent_local_headers_before_parsing() {
        let original = fixture_epub();
        for (field, offset) in [
            ("filename", 30),
            ("encryption flag", 6),
            ("compression method", 8),
            ("CRC", 14),
            ("compressed size", 18),
            ("uncompressed size", 22),
        ] {
            let mut bytes = original.clone();
            bytes[offset] ^= 1;
            let error = parse_epub_document(&bytes, "Fallback").err().expect(field);
            assert!(error.contains("header inconsistency"), "{field}: {error}");
        }
    }

    #[test]
    fn epub_rejects_duplicate_names_hidden_by_the_archive_index() {
        let mut bytes = fixture_epub();
        let name = b"OPS/text/chapter2.xhtml";
        let offset = bytes
            .windows(name.len())
            .rposition(|part| part == name)
            .unwrap();
        bytes[offset..offset + name.len()].copy_from_slice(b"OPS/text/chapter1.xhtml");
        let error = parse_epub_document(&bytes, "Fallback")
            .err()
            .expect("duplicate central-directory name");
        assert!(error.contains("duplicate file names"), "{error}");
    }

    #[test]
    fn publisher_outline_fixtures_preserve_precise_targets_and_separate_labels() {
        use kuchikiki::{parse_html, traits::TendrilSink};

        let epub3 = include_bytes!("../../../../scripts/fixtures/epub/publisher-outline-3.epub");
        let epub2 = include_bytes!("../../../../scripts/fixtures/epub/publisher-outline-2.epub");
        for (bytes, parent_target) in [
            (epub3.as_slice(), None),
            (epub2.as_slice(), Some("chapter-0")),
        ] {
            let parsed = parse_epub_document(bytes, "Fallback").unwrap();
            let reader = super::super::html::sanitize_html(&parsed.view_html);
            let document = parse_html().one(reader.as_str()).document_node;
            let [group] = parsed.outline.as_slice() else {
                panic!("expected one publisher group")
            };
            assert_eq!(group.label, "Walking routes");
            assert_eq!(group.target.as_deref(), parent_target);
            assert_eq!(group.children.len(), 2);
            for (entry, (label, id, heading)) in group.children.iter().zip([
                ("High trail", "ch0-ridge", "Morning on the ridge"),
                ("Low trail", "ch0-valley", "Evening in the valley"),
            ]) {
                assert_eq!(entry.label, label);
                assert_eq!(entry.target.as_deref(), Some(id));
                assert!(entry.children.is_empty());
                let target = document.select_first(&format!("h2#{id}")).unwrap();
                assert_eq!(target.as_node().text_contents(), heading);
            }
            for label in ["Walking routes", "High trail", "Low trail"] {
                assert!(!reader.contains(label));
                assert!(parsed.sections.iter().all(|section| {
                    !section.text.contains(label)
                        && !section.heading.as_deref().unwrap_or("").contains(label)
                }));
            }
        }
    }

    #[test]
    fn epub_fixture_rewrites_toc_cross_chapter_links_and_images() {
        use kuchikiki::{parse_html, traits::TendrilSink};

        let bytes = fixture_epub();
        let parsed = parse_epub_document(&bytes, "Fallback").unwrap();
        assert!(parsed.view_html.contains("href=\"#ch1-start\""));
        assert!(parsed.view_html.contains("href=\"#chapter-2\""));
        assert!(parsed.view_html.contains("id=\"ch1-start\""));
        assert!(parsed.view_html.contains("data-papercut-asset=\"image-"));
        assert!(parsed.view_html.contains("loading=\"lazy\""));
        assert!(parsed.view_html.contains("decoding=\"async\""));
        assert!(parsed.view_html.contains("alt=\"Cover\""));
        assert!(parsed.view_html.contains("alt=\"Photo-only section\""));
        assert!(!parsed.view_html.contains("OPS/text/chapter1.xhtml#start"));
        assert!(!parsed.view_html.contains("../images/cover.png"));
        assert_eq!(parsed.assets.len(), 4);
        assert!(parsed
            .view_html
            .contains("data-source=\"OPS/text/inline-cover.xhtml\""));
        let svg = parsed
            .assets
            .iter()
            .find(|asset| asset.bytes == SVG_FIXTURE)
            .unwrap();
        assert_eq!(parsed.view_html.matches(&svg.file_name).count(), 2);
        assert_eq!(
            super::super::parsed::image_import_warnings(&parsed.view_html).get("missing"),
            Some(&1)
        );
        assert!(parsed
            .view_html
            .contains("data-source=\"OPS/text/missing-image.xhtml\""));
        assert!(!parsed.view_html.contains("<svg"));
        assert!(!parsed.view_html.contains("svg-script-sentinel"));
        let sanitized = super::super::html::sanitize_html(&parsed.view_html);
        assert_eq!(sanitized.matches(&svg.file_name).count(), 2);
        let document = parse_html().one(sanitized).document_node;
        assert!(document
            .select_first(r#"img[alt="Diagram"][width="880"][height="540"][loading="lazy"]"#)
            .is_ok());
        assert!(document
            .select_first(r#"img[alt="Diagram again"][width="75"]:not([height])"#)
            .is_ok());
        let mut archive = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        assert!(load_cover_asset(
            &mut archive,
            Some(&ManifestItem {
                href: "OPS/images/diagram.svg".into(),
                media_type: "image/svg+xml".into(),
            }),
        )
        .is_none());
        assert!(parsed
            .assets
            .iter()
            .any(|asset| asset.bytes == b"\x89PNG\r\n\x1a\nimage"));
        assert!(parsed
            .assets
            .iter()
            .any(|asset| asset.bytes == b"\x89PNG\r\n\x1a\nphoto"));
        let cover = parsed.cover.expect("EPUB 3 cover-image asset");
        assert_eq!(cover.media_type, "image/png");
        assert_eq!(cover.file_name, "cover.png");
        assert_eq!(cover.bytes, b"\x89PNG\r\n\x1a\nimage");
    }

    #[test]
    fn epub2_fixture_rewrites_toc_footnotes_backlinks_and_missing_fragments() {
        let bytes = epub2_footnote_fixture();
        let parsed = parse_epub_document(&bytes, "Fallback").unwrap();
        assert!(parsed.view_html.contains("href=\"#chapter-1\""));
        assert!(parsed
            .view_html
            .contains("href=\"#ch2-uHnykLWY4y94vVftvHPPheF\""));
        assert!(parsed
            .view_html
            .contains("id=\"ch2-uHnykLWY4y94vVftvHPPheF\""));
        assert!(parsed.view_html.contains("href=\"#ch1-note2ref\""));
        assert!(parsed.view_html.contains("id=\"ch1-note2ref\""));
        assert!(parsed.view_html.contains("href=\"#chapter-2\""));
        assert!(!parsed.view_html.contains("notes.htm#"));
        assert!(!parsed.view_html.contains("ch01.htm#"));
        assert_eq!(
            parsed.cover.expect("EPUB 2 metadata cover").media_type,
            "image/jpeg"
        );
    }

    #[test]
    fn epub_fixture_sections_follow_generated_reader_text() {
        let parsed = parse_epub_document(&fixture_epub(), "Fallback").unwrap();
        assert_eq!(parsed.format, "epub");
        assert_eq!(parsed.title, "Fixture");
        let text = parsed
            .sections
            .iter()
            .map(|section| section.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("Start"));
        assert!(text.contains("First chapter."));
        assert!(text.contains("Second chapter."));
    }

    #[test]
    fn epub_fixture_drops_active_and_remote_content() {
        let parsed = parse_epub_document(&hostile_epub_fixture(), "Fallback").unwrap();
        assert!(parsed.view_html.contains("Safe text"));
        assert!(!parsed.view_html.contains("<script"));
        assert!(!parsed.view_html.contains("onclick"));
        assert!(!parsed.view_html.contains("javascript:"));
        assert!(!parsed.view_html.contains("https://example.com"));
        assert!(!parsed.view_html.contains("data:text/html"));
    }

    #[test]
    fn epub_fixture_rejects_empty_spine_text() {
        let mut archive = Vec::new();
        {
            let cursor = Cursor::new(&mut archive);
            let mut zip = zip::ZipWriter::new(cursor);
            let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            let deflated =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file("mimetype", stored).unwrap();
            zip.write_all(b"application/epub+zip").unwrap();
            zip.start_file(CONTAINER_PATH, deflated).unwrap();
            zip.write_all(container_xml().as_bytes()).unwrap();
            zip.start_file("OPS/package.opf", deflated).unwrap();
            zip.write_all(empty_spine_opf_xml().as_bytes()).unwrap();
            zip.start_file("OPS/nav.xhtml", deflated).unwrap();
            zip.write_all(b"<html><body></body></html>").unwrap();
            zip.start_file("OPS/text/chapter1.xhtml", deflated).unwrap();
            zip.write_all(b"<html><body><img src='../images/cover.png'/></body></html>")
                .unwrap();
            zip.start_file("OPS/text/chapter2.xhtml", deflated).unwrap();
            zip.write_all(b"<html><body></body></html>").unwrap();
            zip.finish().unwrap();
        }
        assert!(parse_epub_document(&archive, "Fallback").is_err());
    }

    /// Build a compact EPUB 2-style archive with TOC links, footnotes, and backlinks.
    ///
    /// Models an older EPUB 2 layout with flat archive paths, `.htm` spine items,
    /// and notes stored in a final `notes.htm` chapter.
    fn epub2_footnote_fixture() -> Vec<u8> {
        let mut archive = Vec::new();
        {
            let cursor = Cursor::new(&mut archive);
            let mut zip = zip::ZipWriter::new(cursor);
            let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            let deflated =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file("mimetype", stored).unwrap();
            zip.write_all(b"application/epub+zip").unwrap();
            zip.start_file(CONTAINER_PATH, deflated).unwrap();
            zip.write_all(flat_container_xml().as_bytes()).unwrap();
            zip.start_file("content.opf", deflated).unwrap();
            zip.write_all(epub2_opf_xml().as_bytes()).unwrap();
            zip.start_file("cover.jpg", deflated).unwrap();
            zip.write_all(b"jpeg-cover").unwrap();
            zip.start_file("index_split1.htm", deflated).unwrap();
            zip.write_all(
                b"<html><body><h3>Contents</h3><p><a href='ch01.htm'>Chapter 1</a></p></body></html>",
            )
            .unwrap();
            zip.start_file("ch01.htm", deflated).unwrap();
            zip.write_all(
                b"<html><body><h1 id='calibre_toc_2'>Chapter 1</h1><p>Louis XI<sup><a href='notes.htm#uHnykLWY4y94vVftvHPPheF' id='note2ref'>[2]</a></sup> and <a href='notes.htm#missing'>Missing</a>.</p></body></html>",
            )
            .unwrap();
            zip.start_file("notes.htm", deflated).unwrap();
            zip.write_all(
                b"<html><body><h1 id='calibre_pb_0'>Notes</h1><p><a href='ch01.htm#note2ref' id='uHnykLWY4y94vVftvHPPheF'>2.</a> Louis XI note.</p></body></html>",
            )
            .unwrap();
            zip.finish().unwrap();
        }
        archive
    }

    /// Build a compact archive with content that must not survive sanitization.
    fn hostile_epub_fixture() -> Vec<u8> {
        let mut archive = Vec::new();
        {
            let cursor = Cursor::new(&mut archive);
            let mut zip = zip::ZipWriter::new(cursor);
            let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            let deflated =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file("mimetype", stored).unwrap();
            zip.write_all(b"application/epub+zip").unwrap();
            zip.start_file(CONTAINER_PATH, deflated).unwrap();
            zip.write_all(container_xml().as_bytes()).unwrap();
            zip.start_file("OPS/package.opf", deflated).unwrap();
            zip.write_all(single_chapter_opf_xml().as_bytes()).unwrap();
            zip.start_file("OPS/text/chapter1.xhtml", deflated).unwrap();
            zip.write_all(
                b"<html><body><h1 id='start'>Safe</h1><p onclick='x()'>Safe text <a href='javascript:alert(1)'>bad</a><a href='https://example.com'>remote</a><img src='https://example.com/a.png'/><img src='data:text/html;base64,abc'/></p><script>alert(1)</script></body></html>",
            )
            .unwrap();
            zip.finish().unwrap();
        }
        archive
    }

    #[test]
    fn manual_image_diagnostics_fixture_matches_acceptance_counts() {
        let bytes = include_bytes!("../../../../scripts/fixtures/epub/image-diagnostics.epub");
        let parsed = parse_epub_document(bytes, "Diagnostics").unwrap();
        let warnings = super::super::parsed::image_import_warnings(&parsed.view_html);
        assert_eq!(
            warnings,
            std::collections::BTreeMap::from([
                ("missing".into(), 3),
                ("unsupported".into(), 1),
                ("remote".into(), 1),
                ("size-limit".into(), 1),
                ("svg".into(), 1),
                ("unavailable".into(), 1),
                ("invalid-path".into(), 1),
            ])
        );
        assert_eq!(parsed.assets.len(), 3); // Two SVGs and the deliberately corrupt PNG.
        assert_eq!(
            parsed.view_html.matches("class=\"epub-chapter\"").count(),
            2
        );
        assert_eq!(parsed.view_html.matches("data-papercut-asset=").count(), 3);
        assert_eq!(
            super::super::parsed::image_import_warnings(&super::super::html::sanitize_html(
                &parsed.view_html
            )),
            warnings
        );
    }

    #[test]
    fn generated_epub_retains_spine_images_and_embedded_cover() {
        let parsed = parse_epub_document(&fixture_epub(), "Sample").unwrap();
        assert_eq!(parsed.assets.len(), 4);
        assert_eq!(
            super::super::parsed::image_import_warnings(&parsed.view_html),
            std::collections::BTreeMap::from([("missing".into(), 1)])
        );
        assert_eq!(
            parsed
                .assets
                .iter()
                .filter(|asset| asset.file_name.ends_with(".svg"))
                .count(),
            2
        );
        assert_eq!(parsed.view_html.matches("data-papercut-asset=").count(), 5);
        assert!(!parsed.view_html.contains("<svg"));
        assert_eq!(
            parsed.view_html.matches("class=\"epub-chapter\"").count(),
            6
        );
        let cover_svg = parsed
            .assets
            .iter()
            .filter_map(|asset| std::str::from_utf8(&asset.bytes).ok())
            .find(|svg| svg.contains("viewBox=\"0 0 100 200\""))
            .expect("generated cover SVG keeps its viewport");
        assert!(cover_svg.contains("preserveAspectRatio=\"xMidYMid\""));
        use base64::Engine as _;
        let cover =
            base64::engine::general_purpose::STANDARD.encode(&parsed.cover.as_ref().unwrap().bytes);
        assert!(cover_svg.contains(&format!("data:image/png;base64,{cover}")));
        let sanitized = super::super::html::sanitize_html(&parsed.view_html);
        for asset in &parsed.assets {
            assert!(sanitized.contains(&asset.file_name));
        }
    }

    const SVG_FIXTURE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="880px" height="540" viewBox="0 0 100 50"><style>text{fill:red}</style><text x="5" y="25">Diagram</text><script>/*svg-script-sentinel*/</script></svg>"#;

    /// Build a minimal nested-path EPUB fixture with local raster and SVG images.
    fn fixture_epub() -> Vec<u8> {
        let mut archive = Vec::new();
        {
            let cursor = Cursor::new(&mut archive);
            let mut zip = zip::ZipWriter::new(cursor);
            let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            let deflated =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file("mimetype", stored).unwrap();
            zip.write_all(b"application/epub+zip").unwrap();
            zip.start_file(CONTAINER_PATH, deflated).unwrap();
            zip.write_all(container_xml().as_bytes()).unwrap();
            zip.start_file("OPS/package.opf", deflated).unwrap();
            zip.write_all(opf_xml().as_bytes()).unwrap();
            zip.start_file("OPS/nav.xhtml", deflated).unwrap();
            zip.write_all(
                b"<html><body><nav><a href='text/chapter1.xhtml#start'>Start</a><a href='text/chapter2.xhtml'>Next</a></nav></body></html>",
            )
            .unwrap();
            zip.start_file("OPS/text/chapter1.xhtml", deflated).unwrap();
            zip.write_all(
                b"<html><body><h1 id='start'>Start</h1><p>First chapter.</p><img src='../images/cover.png' alt='Cover'/><img src='../images/diagram.svg' alt='Diagram'/></body></html>",
            )
            .unwrap();
            zip.start_file("OPS/text/chapter2.xhtml", deflated).unwrap();
            zip.write_all(b"<html><body><p>Second chapter.</p></body></html>")
                .unwrap();
            zip.start_file("OPS/text/photos.xhtml", deflated).unwrap();
            zip.write_all(
                b"<html><body><img src='../images/photo.png' alt='Photo-only section'/><img src='../images/diagram.svg' alt='Diagram again' width='75'/></body></html>",
            )
            .unwrap();
            zip.start_file("OPS/text/missing-image.xhtml", deflated)
                .unwrap();
            zip.write_all(b"<html><body><img src='../missing.png' alt='Missing chapter image'/></body></html>").unwrap();
            zip.start_file("OPS/text/inline-cover.xhtml", deflated)
                .unwrap();
            zip.write_all(br#"<!DOCTYPE html><html><body><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 200" preserveAspectRatio="xMidYMid"><image href="../images/cover.png" width="100" height="200"/></svg></body></html>"#).unwrap();
            zip.start_file("OPS/images/cover.png", deflated).unwrap();
            zip.write_all(b"\x89PNG\r\n\x1a\nimage").unwrap();
            zip.start_file("OPS/images/photo.png", deflated).unwrap();
            zip.write_all(b"\x89PNG\r\n\x1a\nphoto").unwrap();
            zip.start_file("OPS/images/diagram.svg", deflated).unwrap();
            zip.write_all(SVG_FIXTURE).unwrap();
            zip.finish().unwrap();
        }
        archive
    }

    fn flat_container_xml() -> &'static str {
        r#"<?xml version="1.0"?><container><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#
    }

    fn epub2_opf_xml() -> &'static str {
        r#"<?xml version="1.0"?><package><metadata><title>EPUB 2 Fixture</title><meta name="cover" content="cover-image"/></metadata><manifest><item id="toc" href="index_split1.htm" media-type="application/xhtml+xml"/><item id="c1" href="ch01.htm" media-type="application/xhtml+xml"/><item id="notes" href="notes.htm" media-type="application/xhtml+xml"/><item id="cover-image" href="cover.jpg" media-type="image/jpeg"/></manifest><spine><itemref idref="toc"/><itemref idref="c1"/><itemref idref="notes"/></spine></package>"#
    }

    fn container_xml() -> &'static str {
        r#"<?xml version="1.0"?><container><rootfiles><rootfile full-path="OPS/package.opf"/></rootfiles></container>"#
    }

    fn single_chapter_opf_xml() -> &'static str {
        r#"<?xml version="1.0"?><package><metadata><title>Hostile Fixture</title></metadata><manifest><item id="c1" href="text/chapter1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#
    }

    fn empty_spine_opf_xml() -> &'static str {
        r#"<?xml version="1.0"?><package><metadata><title>Empty Fixture</title></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml"/><item id="c1" href="text/chapter1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="text/chapter2.xhtml" media-type="application/xhtml+xml"/><item id="img" href="images/cover.png" media-type="image/png"/></manifest><spine><itemref idref="nav"/><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#
    }

    fn opf_xml() -> &'static str {
        r#"<?xml version="1.0"?><package><metadata><title>Fixture</title></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml"/><item id="c1" href="text/chapter1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="text/chapter2.xhtml" media-type="application/xhtml+xml"/><item id="photos" href="text/photos.xhtml" media-type="application/xhtml+xml"/><item id="img" href="images/cover.png" media-type="image/png" properties="cover-image"/><item id="photo" href="images/photo.png" media-type="image/png"/><item id="diagram" href="images/diagram.svg" media-type="image/svg+xml"/><item id="inline-cover" href="text/inline-cover.xhtml" media-type="application/xhtml+xml"/><item id="missing-image" href="text/missing-image.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="nav"/><itemref idref="c1"/><itemref idref="c2"/><itemref idref="photos"/><itemref idref="inline-cover"/><itemref idref="missing-image"/></spine></package>"#
    }
}
