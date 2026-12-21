//! Import / get-source / delete orchestration.
//!
//! These functions sequence the parser, storage, and SQLite store together but
//! contain no parsing, SQL, or path logic themselves. They run on the blocking
//! thread pool (see [`super::commands`]).

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::Path;

use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use tauri::Runtime;
use tauri_plugin_dialog::FilePath;

use super::cover::{
    backfill_thumbnail, write_thumbnail, THUMBNAIL_FILE_NAME, THUMBNAIL_MEDIA_TYPE,
};
use super::epub::{externalize_inline_image_assets, parse_epub_document};
use super::html::{
    add_section_locators, decode_html_bytes, has_complete_section_locators, parse_html_document,
    parse_source_html, prepare_html_document, sanitize_html, sanitize_source_html,
};
use super::parsed::{
    is_reader_asset_file_name, ParsedDocument, ParsedDocumentAsset, READER_ASSET_DIR_NAME,
};
use super::storage::directory_size;
#[cfg(feature = "native-tts-core")]
use super::storage::UPLOAD_URL_PREFIX;
use super::storage::{
    formatted_source_upload_id, now_ms, read_source_bytes, source_upload_id, upload_dir,
    upload_id_from_url, upload_reference_from_url, upload_source_path, upload_url,
    StoredSourceKind, MAX_EPUB_UPLOAD_BYTES, MAX_UPLOAD_BYTES,
};
use super::store::{
    delete_document_rows, find_upload_by_id, normalize_document_title, open_db, upsert_document,
    validate_upload_deletion_id,
};
use super::text::{decode_text_bytes, parse_text_document, TextDocumentFormat};
use super::types::{
    UploadedDocument, UploadedDocumentDeleteRequest, UploadedDocumentDeleteResult,
    UploadedDocumentImportStage, UploadedDocumentSource, UploadedDocumentSourceRequest,
};

const MAX_STORED_COVER_BYTES: u64 = 5 * 1024 * 1024;
pub(super) const MAX_STORED_READER_ASSET_BYTES: u64 = 5 * 1024 * 1024;
pub(super) const MAX_TOTAL_READER_ASSET_BYTES: u64 = 100 * 1024 * 1024;
const READER_SOURCE_FILE_NAME: &str = "reader.html";

/// Import one already-selected HTML source without coupling parsing to a picker.
pub(crate) fn import_html_source<R: Runtime>(
    app: &tauri::AppHandle<R>,
    source: FilePath,
    original_file_name: Option<String>,
    progress: &mut dyn FnMut(UploadedDocumentImportStage),
) -> Result<UploadedDocument, String> {
    progress(UploadedDocumentImportStage::ReadingFile);
    let bytes = read_source_bytes(
        app,
        source,
        MAX_UPLOAD_BYTES,
        "HTML document is larger than the 25 MB import limit",
        "Failed to open selected HTML document",
        "Failed to read selected HTML document",
    )?;
    let id = source_upload_id(&bytes);
    if let Some(existing) = existing_upload(app, &id)? {
        refresh_editorial_labels(app, &existing, || {
            Ok(prepare_html_document(&decode_html_bytes(&bytes)?))
        })?;
        super::original::store(&upload_dir(app, &id)?, &bytes)?;
        return Ok(existing);
    }
    let html = decode_html_bytes(&bytes)?;

    progress(UploadedDocumentImportStage::PreparingDocument);
    let parsed = prepare_html_document(&html);
    if parsed.sections.is_empty() {
        return Err("HTML document did not contain readable text".into());
    }

    progress(UploadedDocumentImportStage::StoringDocument);
    persist_document(app, id, parsed, &bytes, original_file_name)
}

/// Import one already-selected EPUB source without coupling parsing to a picker.
pub(crate) fn import_epub_source<R: Runtime>(
    app: &tauri::AppHandle<R>,
    source: FilePath,
    original_file_name: Option<String>,
    progress: &mut dyn FnMut(UploadedDocumentImportStage),
) -> Result<UploadedDocument, String> {
    progress(UploadedDocumentImportStage::ReadingFile);
    let bytes = read_source_bytes(
        app,
        source,
        MAX_EPUB_UPLOAD_BYTES,
        "EPUB file is larger than the 100 MB import limit",
        "Failed to open selected EPUB file",
        "Failed to read selected EPUB file",
    )?;
    let id = source_upload_id(&bytes);
    if let Some(existing) = existing_upload(app, &id)? {
        refresh_editorial_labels(app, &existing, || {
            parse_epub_document(&bytes, "Imported EPUB Book")
        })?;
        super::original::store(&upload_dir(app, &id)?, &bytes)?;
        return Ok(existing);
    }
    progress(UploadedDocumentImportStage::PreparingBook);
    let parsed = parse_epub_document(&bytes, "Imported EPUB Book")?;
    if parsed.sections.is_empty() {
        return Err("EPUB did not contain readable text".into());
    }

    progress(UploadedDocumentImportStage::StoringDocument);
    persist_document(app, id, parsed, &bytes, original_file_name)
}

/// Import one plain-text or Markdown file through the shared sanitized HTML
/// store. The format participates in identity because identical bytes render
/// differently when Markdown syntax is interpreted instead of shown literally.
pub(crate) fn import_text_source<R: Runtime>(
    app: &tauri::AppHandle<R>,
    source: FilePath,
    original_file_name: Option<String>,
    title: String,
    format: TextDocumentFormat,
    progress: &mut dyn FnMut(UploadedDocumentImportStage),
) -> Result<UploadedDocument, String> {
    progress(UploadedDocumentImportStage::ReadingFile);
    let bytes = read_source_bytes(
        app,
        source,
        MAX_UPLOAD_BYTES,
        "Text document is larger than the 25 MB import limit",
        "Failed to open selected text document",
        "Failed to read selected text document",
    )?;
    let id = formatted_source_upload_id(format.as_str(), &bytes);
    if let Some(existing) = existing_upload(app, &id)? {
        return Ok(existing);
    }
    let text = decode_text_bytes(&bytes)?;

    progress(UploadedDocumentImportStage::PreparingDocument);
    let parsed = prepare_text_document(&text, title, format)?;

    progress(UploadedDocumentImportStage::StoringDocument);
    persist_document(app, id, parsed, &bytes, original_file_name)
}

/// Store text authored in Papercut without creating a temporary file. The
/// display title participates in identity because it is part of a pasted
/// document's authored input, unlike a filename-derived title on file import.
pub(crate) fn import_pasted_text<R: Runtime>(
    app: &tauri::AppHandle<R>,
    title: &str,
    text: &str,
) -> Result<UploadedDocument, String> {
    let title = normalize_document_title(title)?;
    validate_pasted_text(text)?;
    let namespace = format!("pasted-txt:{title}");
    let id = formatted_source_upload_id(&namespace, text.as_bytes());
    if let Some(existing) = existing_upload(app, &id)? {
        return Ok(existing);
    }
    let parsed = prepare_text_document(text, title, TextDocumentFormat::PlainText)?;
    persist_document(app, id, parsed, text.as_bytes(), None)
}

/// Enforce the same size ceiling as file-based text import while preserving
/// the original whitespace that the reader uses for paragraphs and line breaks.
fn validate_pasted_text(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("Pasted text cannot be empty".into());
    }
    if text.len() as u64 > MAX_UPLOAD_BYTES {
        return Err("Pasted text is larger than the 25 MB import limit".into());
    }
    Ok(())
}

/// Keep file and paste entry points on exactly the same safe reader conversion.
fn prepare_text_document(
    text: &str,
    title: String,
    format: TextDocumentFormat,
) -> Result<ParsedDocument, String> {
    let parsed = parse_text_document(text, title, format);
    if parsed.sections.is_empty() {
        return Err("Text document did not contain readable text".into());
    }
    Ok(parsed)
}

/// Return an exact previously imported file only when its stored reader source
/// still exists; a missing file is repaired by continuing through persistence.
fn existing_upload<R: Runtime>(
    app: &tauri::AppHandle<R>,
    id: &str,
) -> Result<Option<UploadedDocument>, String> {
    let db = open_db(app)?;
    let Some(mut existing) = find_upload_by_id(&db, id)? else {
        return Ok(None);
    };
    let source_kind = StoredSourceKind::from_str(&existing.source_kind)?;
    let source_exists = upload_source_path(app, id, source_kind)?.is_file();
    if source_exists && existing.format == "epub" {
        let html = fs::read_to_string(upload_source_path(app, id, source_kind)?)
            .map_err(|error| format!("Failed to read existing EPUB: {error}"))?;
        existing.import_image_warnings = super::parsed::image_import_warnings(&html);
    }
    Ok(source_exists.then_some(existing))
}

// Exact-file reimport can recover publisher line labels lost from a legacy snapshot.
// Recheck the snapshot under the writer lock because reparsing happens outside it.
fn refresh_editorial_labels<R: Runtime>(
    app: &tauri::AppHandle<R>,
    existing: &UploadedDocument,
    prepare: impl FnOnce() -> Result<ParsedDocument, String>,
) -> Result<(), String> {
    let dir = upload_dir(app, &existing.id)?;
    let reader = dir.join(READER_SOURCE_FILE_NAME);
    let stored = if reader.is_file() {
        reader.clone()
    } else {
        dir.join(StoredSourceKind::Html.file_name())
    };
    let snapshot = fs::read_to_string(&stored).map_err(|e| e.to_string())?;
    // This prefilter only avoids reparsing books. It never designates a label.
    if snapshot.contains(r#"class="linenum""#)
        || !snapshot.split("</span>").any(|s| {
            s.rsplit_once('>')
                .is_some_and(|(_, text)| super::is_line_label_text(text))
        })
    {
        return Ok(());
    }
    let fresh = prepare()?.view_html;
    if !fresh.contains(r#"class="linenum""#) {
        return Ok(());
    }
    if !matches_before_line_labels(&snapshot, &fresh) {
        return Ok(());
    }
    crate::document_uploads::with_document_reference_lock(|| {
        let current = if reader.is_file() { &reader } else { &stored };
        if fs::read(current).map_err(|e| e.to_string())? == snapshot.as_bytes() {
            write_reader_source(&reader, &fresh)?;
        }
        Ok(())
    })
}

// Allow a label-only refresh when stripping the restored classes reproduces the stored DOM.
fn matches_before_line_labels(stored: &str, fresh: &str) -> bool {
    use kuchikiki::{parse_html, traits::TendrilSink};
    let stored = parse_html().one(stored).document_node;
    let fresh = parse_html().one(fresh).document_node;
    for span in fresh.select("span.linenum").expect("valid selector") {
        span.attributes.borrow_mut().remove("class");
    }
    // Sanitization can reorder attributes even when the reader DOM is identical.
    for doc in [&stored, &fresh] {
        for el in doc.select("*").expect("valid selector") {
            el.attributes.borrow_mut().map.sort_keys();
        }
    }
    stored.to_string() == fresh.to_string()
}

fn persist_document<R: Runtime>(
    app: &tauri::AppHandle<R>,
    id: String,
    mut parsed: ParsedDocument,
    imported: &[u8],
    original_file_name: Option<String>,
) -> Result<UploadedDocument, String> {
    let imported_at_ms = now_ms()?;
    let bytes = imported.len() as u64;
    let original = matches!(parsed.format.as_str(), "html" | "epub").then_some(imported);
    let source_kind = StoredSourceKind::Html;
    let url = upload_url(&id, source_kind);
    let dir = upload_dir(app, &id)?;
    let mut db = open_db(app)?;
    write_and_index_document(
        &dir,
        &mut db,
        &id,
        &url,
        &mut parsed,
        original_file_name.as_deref(),
        imported_at_ms,
        bytes,
        original,
    )?;
    let cover_media_type = parsed
        .cover
        .as_ref()
        .map(|cover| cover.media_type.to_string());

    Ok(UploadedDocument {
        source_formatting: parsed.source_formatting,
        import_image_warnings: super::parsed::image_import_warnings(&parsed.view_html),
        id,
        url,
        title: parsed.title,
        original_file_name,
        format: parsed.format,
        source_kind: source_kind.as_str().into(),
        imported_at_ms,
        bytes,
        sections: parsed.sections.len(),
        cover_media_type,
        text_status: "ready".into(),
        ocr_generation: None,
        ocr_review: None,
    })
}

/// Restore normalized HTML from a library-transfer package while preserving
/// the source-derived id that existing document URLs and audiobook references
/// use. The transferred source still passes through the current sanitizer and
/// parser so search rows are rebuilt with this app version.
pub(crate) fn restore_transferred_document<R: Runtime>(
    app: &tauri::AppHandle<R>,
    id: String,
    source_html: String,
    title: String,
    original_file_name: Option<String>,
    format: String,
    imported_at_ms: u128,
    bytes: u64,
    transferred_assets: Vec<ParsedDocumentAsset>,
    outline_bytes: Option<Vec<u8>>,
    original: Option<&[u8]>,
) -> Result<UploadedDocument, String> {
    let source_kind = StoredSourceKind::Html;
    let url = upload_url(&id, source_kind);
    upload_id_from_url(&url)?;
    if imported_at_ms > i64::MAX as u128 {
        return Err("Transferred document timestamp is invalid".into());
    }
    if !matches!(format.as_str(), "html" | "epub" | "txt" | "markdown") {
        return Err(format!(
            "Unsupported transferred document format {format:?}"
        ));
    }

    let (source_html, legacy_assets) = if format == "epub" {
        externalize_inline_image_assets(&source_html)
    } else {
        (source_html, Vec::new())
    };
    // Markdown is always an original. Older backups may carry markers from raw Markdown HTML.
    let mut parsed = if format == "markdown" {
        parse_source_html(&source_html)
    } else {
        // Versioned backups can carry generated readers from before draft provenance existed.
        parse_html_document(&source_html)
    };
    parsed.title = title;
    parsed.format = format;
    if let Some(bytes) = outline_bytes {
        if parsed.format != "epub" {
            return Err("Only EPUBs can carry an outline".into());
        }
        parsed.outline = super::epub::validate_transfer_outline(&bytes, &parsed.view_html)?;
    }
    parsed.assets = transferred_assets;
    for asset in legacy_assets {
        if !parsed
            .assets
            .iter()
            .any(|existing| existing.file_name == asset.file_name)
        {
            parsed.assets.push(asset);
        }
    }
    if parsed.sections.is_empty() {
        return Err("Transferred document did not contain readable text".into());
    }
    let dir = upload_dir(app, &id)?;
    let mut db = open_db(app)?;
    write_and_index_document(
        &dir,
        &mut db,
        &id,
        &url,
        &mut parsed,
        original_file_name.as_deref(),
        imported_at_ms,
        bytes,
        original,
    )?;
    let cover_media_type = parsed
        .cover
        .as_ref()
        .map(|cover| cover.media_type.to_string());

    Ok(UploadedDocument {
        source_formatting: parsed.source_formatting,
        import_image_warnings: super::parsed::image_import_warnings(&parsed.view_html),
        id,
        url,
        title: parsed.title,
        original_file_name,
        format: parsed.format,
        source_kind: source_kind.as_str().into(),
        imported_at_ms,
        bytes,
        sections: parsed.sections.len(),
        cover_media_type,
        text_status: "ready".into(),
        ocr_generation: None,
        ocr_review: None,
    })
}

/// Store source, optional outline, and assets before indexing. Keep
/// filesystem and SQLite failures from leaving an incomplete upload directory.
/// A process crash can still interrupt the two storage systems.
fn write_and_index_document(
    dir: &Path,
    db: &mut rusqlite::Connection,
    id: &str,
    url: &str,
    parsed: &mut ParsedDocument,
    original_file_name: Option<&str>,
    imported_at_ms: u128,
    bytes: u64,
    original: Option<&[u8]>,
) -> Result<(), String> {
    fs::create_dir_all(&dir)
        .map_err(|err| format!("Failed to create upload directory {}: {err}", dir.display()))?;
    let result = (|| {
        if let Some(original) = original {
            super::original::store(dir, original)?;
        }
        fs::write(
            dir.join(StoredSourceKind::Html.file_name()),
            parsed.view_html.as_bytes(),
        )
        .map_err(|err| format!("Failed to write imported document source: {err}"))?;
        if parsed.format == "epub" {
            super::epub::store_outline(dir, &parsed.outline)?;
        }
        write_reader_assets(dir, &parsed.assets)?;
        if let Some(cover) = parsed.cover.take() {
            match write_thumbnail(dir, &cover.bytes) {
                Ok(()) => {
                    fs::write(dir.join(cover.file_name), &cover.bytes)
                        .map_err(|err| format!("Failed to write imported document cover: {err}"))?;
                    parsed.cover = Some(cover);
                }
                Err(error) => {
                    log::warn!("Skipping unusable imported document cover: {error}");
                }
            }
        }
        upsert_document(
            db,
            id,
            url,
            parsed,
            original_file_name,
            StoredSourceKind::Html,
            imported_at_ms,
            bytes,
            super::store::PdfTextStatus::Ready,
        )
    })();
    if let Err(error) = result {
        fs::remove_dir_all(dir).map_err(|cleanup_error| {
            format!(
                "{error}; failed to clean up incomplete upload {}: {cleanup_error}",
                dir.display()
            )
        })?;
        return Err(error);
    }
    Ok(())
}

/// Load committed reader HTML and optionally its EPUB navigation tree.
pub(crate) fn get_source<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: UploadedDocumentSourceRequest,
    include_outline: bool,
) -> Result<UploadedDocumentSource, String> {
    crate::document_uploads::with_document_reference_lock(|| {
        get_source_locked(app, request, include_outline)
    })
}

/// The source snapshot caller keeps this lock through its subsequent owned-asset reads.
pub(crate) fn get_source_locked<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: UploadedDocumentSourceRequest,
    include_outline: bool,
) -> Result<UploadedDocumentSource, String> {
    let (id, source_kind) = upload_reference_from_url(&request.document_url)?;
    if source_kind != StoredSourceKind::Html {
        return Err("PDF sources must be loaded through the PDF viewer".into());
    }
    let db = open_db(app)?;
    super::derived::recover_derived_document_locked(app, &db, &id)?;
    let document = find_upload_by_id(&db, &id)?
        .ok_or_else(|| "Uploaded document metadata is missing".to_string())?;
    if StoredSourceKind::from_str(&document.source_kind)? != source_kind {
        return Err("Uploaded document source metadata does not match its URL".into());
    }
    let dir = upload_dir(app, &id)?;
    let source_path = upload_source_path(app, &id, source_kind)?;
    let reader_path = dir.join(READER_SOURCE_FILE_NAME);
    let path = if reader_path.is_file() {
        &reader_path
    } else {
        &source_path
    };
    let source = fs::read_to_string(path)
        .map_err(|err| format!("Failed to read uploaded document {}: {err}", path.display()))?;
    // Re-sanitize on read so documents imported by older app versions cannot
    // bypass a newer security policy merely because their stored file persists.
    let mut html = if document.format == "markdown" {
        sanitize_source_html(&source)
    } else {
        sanitize_html(&source)
    };
    if path == &source_path && document.format == "epub" {
        let (rewritten, assets) = externalize_inline_image_assets(&html);
        if !assets.is_empty() {
            match write_reader_assets(&dir, &assets)
                .and_then(|()| write_reader_source(&reader_path, &rewritten))
            {
                Ok(()) => html = rewritten,
                Err(error) => {
                    log::warn!("Could not upgrade legacy EPUB reader images: {error}");
                }
            }
        }
    }
    // New reflowable imports persist these markers. Add them lazily for older
    // sources so their existing SQLite section ordinals become exact targets
    // without rewriting canonical source files or migrating the database.
    if !has_complete_section_locators(&html, document.sections) {
        html = add_section_locators(&html);
    }
    let asset_paths = stored_reader_asset_paths(&dir)?;
    let outline = if include_outline && document.format == "epub" {
        super::epub::read_outline(&dir).unwrap_or_else(|error| {
            log::warn!("Ignoring unreadable EPUB outline: {error}");
            Vec::new()
        })
    } else {
        Vec::new()
    };
    Ok(UploadedDocumentSource {
        html,
        asset_paths,
        outline,
    })
}

/// Store a derived legacy-upgrade source without overwriting canonical
/// `source.html`. If staging or rename fails, the old inline source still opens.
fn write_reader_source(path: &Path, html: &str) -> Result<(), String> {
    let temporary = path.with_extension("html.tmp");
    fs::write(&temporary, html.as_bytes())
        .map_err(|err| format!("Failed to stage upgraded EPUB reader source: {err}"))?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(format!(
            "Failed to store upgraded EPUB reader source: {error}"
        ));
    }
    Ok(())
}

/// Persist parser-owned reader images only after rechecking the shared filename
/// and size contract. Parser checks alone are insufficient for transfer restores.
pub(super) fn write_reader_assets(
    dir: &Path,
    assets: &[ParsedDocumentAsset],
) -> Result<(), String> {
    if assets.is_empty() {
        return Ok(());
    }
    let asset_dir = dir.join(READER_ASSET_DIR_NAME);
    fs::create_dir_all(&asset_dir).map_err(|err| {
        format!(
            "Failed to create reader asset directory {}: {err}",
            asset_dir.display()
        )
    })?;
    let mut total = 0u64;
    for asset in assets {
        if !is_reader_asset_file_name(&asset.file_name)
            || asset.bytes.is_empty()
            || asset.bytes.len() as u64 > MAX_STORED_READER_ASSET_BYTES
        {
            return Err("Imported reader image is invalid or too large".into());
        }
        total = total
            .checked_add(asset.bytes.len() as u64)
            .ok_or_else(|| "Imported reader images are too large".to_string())?;
        if total > MAX_TOTAL_READER_ASSET_BYTES {
            return Err("Imported reader images exceed the 100 MB limit".into());
        }
        fs::write(asset_dir.join(&asset.file_name), &asset.bytes)
            .map_err(|err| format!("Failed to write imported reader image: {err}"))?;
    }
    Ok(())
}

/// Return only validated regular files for asset-protocol resolution or package
/// export. Unknown files in an upload directory never become WebView-readable.
pub(crate) fn stored_reader_asset_paths(dir: &Path) -> Result<HashMap<String, String>, String> {
    let asset_dir = dir.join(READER_ASSET_DIR_NAME);
    if !asset_dir.is_dir() {
        return Ok(HashMap::new());
    }
    let mut paths = HashMap::new();
    let mut total = 0u64;
    for entry in fs::read_dir(&asset_dir)
        .map_err(|err| format!("Failed to read imported reader images: {err}"))?
    {
        let entry =
            entry.map_err(|err| format!("Failed to inspect imported reader image: {err}"))?;
        let file_name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Imported reader image filename is not valid UTF-8".to_string())?;
        let file_type = entry
            .file_type()
            .map_err(|err| format!("Failed to inspect imported reader image type: {err}"))?;
        if !is_reader_asset_file_name(&file_name) || !file_type.is_file() {
            continue;
        }
        let bytes = entry
            .metadata()
            .map_err(|err| format!("Failed to inspect imported reader image size: {err}"))?
            .len();
        if bytes == 0 || bytes > MAX_STORED_READER_ASSET_BYTES {
            continue;
        }
        total = total
            .checked_add(bytes)
            .ok_or_else(|| "Stored reader images are too large".to_string())?;
        if total > MAX_TOTAL_READER_ASSET_BYTES {
            return Err("Stored reader images exceed the 100 MB limit".into());
        }
        let path = entry
            .path()
            .into_os_string()
            .into_string()
            .map_err(|_| "Imported reader image path is not valid UTF-8".to_string())?;
        paths.insert(file_name, path);
    }
    Ok(paths)
}

/// Reject a save that starts after its uploaded Library source was removed.
///
/// Bundled documents and audiobook-owned sources use other storage contracts,
/// so only generic `/uploads/` URLs are checked here.
#[cfg(feature = "native-tts-core")]
pub(crate) fn ensure_uploaded_source_exists<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
) -> Result<(), String> {
    let path = document_url
        .split(['?', '#'])
        .next()
        .unwrap_or(document_url);
    if !path.starts_with(UPLOAD_URL_PREFIX) {
        return Ok(());
    }

    let (id, source_kind) = upload_reference_from_url(document_url)?;
    let db = open_db(app)?;
    let document = find_upload_by_id(&db, &id)?
        .ok_or_else(|| "Uploaded document metadata is missing".to_string())?;
    if StoredSourceKind::from_str(&document.source_kind)? != source_kind {
        return Err("Uploaded document source metadata does not match its URL".into());
    }
    if !upload_source_path(app, &id, source_kind)?.is_file() {
        return Err("Uploaded document source is missing".into());
    }
    Ok(())
}

/// Return only a display-sized cover associated with a validated upload URL.
///
/// The database MIME value selects a fixed filename, so neither the frontend nor
/// stored metadata can turn this command into arbitrary app-data file access.
/// Existing imports receive the same persisted thumbnail lazily on first access.
pub(crate) fn get_cover<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: UploadedDocumentSourceRequest,
) -> Result<Option<String>, String> {
    let id = upload_id_from_url(&request.document_url)?;
    let db = open_db(app)?;
    let Some(document) = find_upload_by_id(&db, &id)? else {
        return Ok(None);
    };
    let Some(media_type) = document.cover_media_type.as_deref() else {
        return Ok(None);
    };
    let Some(file_name) = stored_cover_file_name(media_type) else {
        return Ok(None);
    };
    let dir = upload_dir(app, &id)?;
    let source_path = dir.join(file_name);
    let thumbnail_path = dir.join(THUMBNAIL_FILE_NAME);
    if !thumbnail_path.is_file() {
        match backfill_thumbnail(&dir, &source_path) {
            Ok(()) => {}
            Err(_) if !source_path.is_file() => return Ok(None),
            Err(error) => {
                log::warn!("Skipping unusable uploaded document cover thumbnail: {error}");
                return Ok(None);
            }
        }
    }
    let mut file = match fs::File::open(&thumbnail_path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "Failed to open uploaded document cover thumbnail {}: {error}",
                thumbnail_path.display()
            ))
        }
    };
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_STORED_COVER_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Failed to read uploaded document cover: {error}"))?;
    if bytes.len() as u64 > MAX_STORED_COVER_BYTES {
        return Err("Uploaded document cover thumbnail exceeds the 5 MB limit".into());
    }
    Ok(Some(format!(
        "data:{THUMBNAIL_MEDIA_TYPE};base64,{}",
        BASE64_STANDARD.encode(bytes)
    )))
}

fn stored_cover_file_name(media_type: &str) -> Option<&'static str> {
    match media_type {
        "image/png" => Some("cover.png"),
        "image/jpeg" => Some("cover.jpg"),
        "image/gif" => Some("cover.gif"),
        "image/webp" => Some("cover.webp"),
        _ => None,
    }
}

/// Delete one upload through the same compensating filesystem/SQLite flow used
/// by both single and batch commands.
pub(crate) fn delete_upload<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: UploadedDocumentDeleteRequest,
) -> Result<UploadedDocumentDeleteResult, String> {
    let (id, source_kind) = upload_reference_from_url(&request.document_url)?;
    crate::document_uploads::with_document_reference_lock(|| {
        let mut db = open_db(app)?;
        validate_upload_deletion_id(&db, &id)?;
        let (document_url, owned) = match find_upload_by_id(&db, &id)? {
            Some(document) => {
                if StoredSourceKind::from_str(&document.source_kind)? != source_kind {
                    return Err("Uploaded document source metadata does not match its URL".into());
                }
                (document.url, true)
            }
            // Keep retries able to clean committed deletion staging without metadata.
            None => (upload_url(&id, source_kind), false),
        };
        if crate::native_tts::document_has_audiobook_reference(app, &document_url)? {
            return Err(
                "Delete the saved audio that uses this document before removing it from the Library"
                    .into(),
            );
        }

        let dir = upload_dir(app, &id)?;
        let retired_bytes = if owned {
            super::derived::prepare_owned_document_deletion(&db, &id, &dir)?
        } else {
            0
        };
        let bytes_freed = retired_bytes
            + delete_stored_document(&dir, &id, || {
                // Store deletion is transactional, keeping metadata, sections, and FTS in sync.
                delete_document_rows(&mut db, &id)
            })?;

        Ok(UploadedDocumentDeleteResult {
            id,
            url: document_url,
            bytes_freed,
        })
    })
}

/// Stage files beside their live directory so a failed SQLite transaction can
/// restore them. A leftover staging directory is restored first, making a retry
/// recover from an interruption on either side of the database commit.
pub(super) fn delete_stored_document<F>(dir: &Path, id: &str, delete_rows: F) -> Result<u64, String>
where
    F: FnOnce() -> Result<(), String>,
{
    recover_stored_document_deletion(dir, id)?;
    let staged = dir.with_file_name(format!(".{id}.deleting"));
    let bytes_freed = directory_size(dir)?;
    if !dir.exists() {
        delete_rows()?;
        return Ok(0);
    }
    fs::rename(dir, &staged).map_err(|err| {
        format!(
            "Failed to stage uploaded document files {}: {err}",
            dir.display()
        )
    })?;

    if let Err(error) = delete_rows() {
        return match fs::rename(&staged, dir) {
            Ok(()) => Err(error),
            Err(restore_error) => Err(format!(
                "{error}; failed to restore uploaded document files {}: {restore_error}",
                dir.display()
            )),
        };
    }

    fs::remove_dir_all(&staged).map_err(|err| {
        format!(
            "Document metadata was deleted, but staged files could not be removed {}: {err}",
            staged.display()
        )
    })?;
    Ok(bytes_freed)
}

/// Check every writer-owned name before restoring a prior interrupted deletion.
/// Publication recovery runs afterward so it cannot conflict with `.deleting`.
pub(super) fn recover_stored_document_deletion(dir: &Path, id: &str) -> Result<(), String> {
    let staged_name = format!(".{id}.deleting");
    let staged = dir.with_file_name(&staged_name);
    let publication_staging = format!(".{id}.staging");
    let publication_backup = format!(".{id}.replacing");
    // SQLite may already be gone on retry. Compare actual names before Windows
    // can resolve a differently cased path to another live/staged directory.
    if let Some(parent) = dir.parent().filter(|parent| parent.exists()) {
        for entry in fs::read_dir(parent)
            .map_err(|err| format!("Failed to inspect document storage identity: {err}"))?
        {
            let name = entry
                .map_err(|err| format!("Failed to inspect document storage identity: {err}"))?
                .file_name();
            if name.to_str().is_some_and(|name| {
                [
                    id,
                    staged_name.as_str(),
                    publication_staging.as_str(),
                    publication_backup.as_str(),
                ]
                .iter()
                .any(|expected| name.eq_ignore_ascii_case(expected) && name != *expected)
            }) {
                return Err(
                    "Uploaded document id does not match stored directory letter case".into(),
                );
            }
        }
    }
    if staged.exists() {
        if dir.exists() {
            return Err(format!(
                "Uploaded document has conflicting live and staged storage for {id}"
            ));
        }
        fs::rename(&staged, dir).map_err(|err| {
            format!(
                "Failed to recover interrupted document deletion {}: {err}",
                staged.display()
            )
        })?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn legacy_label_refresh_accepts_only_equivalent_reader_content() {
        let stored = "<p><span title='line' id='n'>6-10</span> towns</p>";
        let fresh = "<p><span id='n' class='linenum' title='line'>6-10</span> towns</p>";
        assert!(super::matches_before_line_labels(stored, fresh));
        assert!(!super::matches_before_line_labels(
            stored,
            &fresh.replace("towns", "houses")
        ));
        assert!(!super::matches_before_line_labels(
            stored,
            &fresh.replace("id='n'", "id='m'")
        ));
    }

    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use rusqlite::Connection;

    use super::{
        delete_stored_document, stored_cover_file_name, validate_pasted_text,
        write_and_index_document,
    };
    use crate::document_uploads::parsed::{ParsedDocument, ParsedDocumentCover, ParsedSection};

    // Exercise the same parser/persistence and sanitized reader source as import,
    // without a picker, AppHandle or installed application data.
    fn check_epub_reader_import(root: &std::path::Path, bytes: &[u8]) -> serde_json::Value {
        let id = super::source_upload_id(bytes);
        let url = super::upload_url(&id, super::StoredSourceKind::Html);
        let mut parsed = super::parse_epub_document(bytes, "Evaluation book").unwrap();
        assert_eq!(parsed.format, "epub");
        let mut db = crate::document_uploads::store::open_db_in(root).unwrap();
        let dir = root.join(&id);
        write_and_index_document(
            &dir,
            &mut db,
            &id,
            &url,
            &mut parsed,
            None,
            100,
            bytes.len() as u64,
            Some(bytes),
        )
        .unwrap();
        assert_eq!(
            super::super::original::read(&dir, &id, "epub").unwrap(),
            bytes
        );
        let source = fs::read_to_string(dir.join("source.html")).unwrap();
        assert_eq!(source, parsed.view_html);
        let reader = super::sanitize_html(&source);
        assert!(super::has_complete_section_locators(
            &reader,
            parsed.sections.len()
        ));
        let reopened = super::parse_html_document(&reader);
        assert_eq!(reopened.sections.len(), parsed.sections.len());
        let mut statement = db.prepare(
            "SELECT ordinal, heading, text, page_index FROM uploaded_sections WHERE document_id = ?1 ORDER BY ordinal"
        ).unwrap();
        let stored = statement
            .query_map([&id], |row| {
                Ok((
                    row.get::<_, usize>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<u32>>(3)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(stored.len(), parsed.sections.len());
        for (index, (original, reopened)) in
            parsed.sections.iter().zip(&reopened.sections).enumerate()
        {
            assert_eq!(
                stored[index],
                (
                    index,
                    original.heading.clone(),
                    original.text.clone(),
                    original.page_index
                )
            );
            assert_eq!(original.heading, reopened.heading);
            assert_eq!(original.text, reopened.text);
        }
        serde_json::json!({"id": id, "url": url, "title": parsed.title,
            "format": parsed.format, "readerHtml": reader,
            "sections": parsed.sections.iter().map(|section| serde_json::json!({
                "heading": section.heading, "text": section.text, "page_index": section.page_index
            })).collect::<Vec<_>>()})
    }

    #[test]
    fn epub_outline_follows_import_reopen_duplicate_and_delete() {
        let root = std::env::temp_dir().join(format!(
            "papercut-outline-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().identifier = root.to_str().unwrap().to_owned();
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_fs::init())
            .build(context)
            .unwrap();
        let app = app.handle();
        assert_eq!(
            super::super::storage::uploads_root(app).unwrap(),
            root.join("document_uploads")
        );
        let fixture_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/fixtures/epub");
        let import = |name: &str| {
            super::import_epub_source(
                app,
                super::FilePath::Path(fixture_dir.join(name)),
                None,
                &mut |_| {},
            )
        };
        let uploaded = import("publisher-outline-3.epub").unwrap();
        let dir = super::upload_dir(app, &uploaded.id).unwrap();
        let sidecar = dir.join("outline.json");
        let read = |include| {
            super::get_source(
                app,
                super::UploadedDocumentSourceRequest {
                    document_url: uploaded.url.clone(),
                },
                include,
            )
            .unwrap()
        };
        let source = read(true);
        assert_eq!(
            source.outline[0].children[1].target.as_deref(),
            Some("ch0-valley")
        );
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&sidecar).unwrap()).unwrap(),
            serde_json::to_value(&source.outline).unwrap()
        );
        assert!(read(false).outline.is_empty());
        assert!(!source.html.contains("Low trail"));
        for invalid in [
            "broken json",
            r#"[{"label":"Wrong target","target":"../bad","children":[]}]"#,
        ] {
            fs::write(&sidecar, invalid).unwrap();
            let reopened = read(true);
            assert!(reopened.outline.is_empty());
            assert_eq!(reopened.html, source.html);
        }
        assert_eq!(import("publisher-outline-3.epub").unwrap().id, uploaded.id);
        assert!(read(true).outline.is_empty()); // Duplicates reuse the existing source.
        fs::remove_file(&sidecar).unwrap();
        assert!(read(true).outline.is_empty());
        fs::write(&sidecar, serde_json::to_vec(&source.outline).unwrap()).unwrap();
        super::delete_upload(
            app,
            super::UploadedDocumentDeleteRequest {
                document_url: uploaded.url.clone(),
            },
        )
        .unwrap();
        assert!(!dir.exists());

        fs::create_dir_all(&sidecar).unwrap(); // Force the sidecar write to fail after source.html is written.
        assert!(import("publisher-outline-3.epub")
            .unwrap_err()
            .contains("write EPUB outline"));
        assert!(!dir.exists());
        assert!(
            super::find_upload_by_id(&super::open_db(app).unwrap(), &uploaded.id)
                .unwrap()
                .is_none()
        );
        let original = fs::File::open(fixture_dir.join("publisher-outline-3.epub")).unwrap();
        let mut archive = zip::ZipArchive::new(original).unwrap();
        let without_nav = root.join("missing-nav.epub");
        let mut writer = zip::ZipWriter::new(fs::File::create(&without_nav).unwrap());
        for index in 0..archive.len() {
            let member = archive.by_index(index).unwrap();
            if member.name().unwrap() != "OPS/guide/list.xhtml" {
                writer.raw_copy_file(member).unwrap();
            }
        }
        drop(writer.finish().unwrap());
        let plain =
            super::import_epub_source(app, super::FilePath::Path(without_nav), None, &mut |_| {})
                .unwrap();
        assert!(!super::upload_dir(app, &plain.id)
            .unwrap()
            .join("outline.json")
            .exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn epub_import_preserves_stored_reader_section_targets() {
        let root = std::env::temp_dir().join(format!(
            "papercut-epub-reader-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let result = check_epub_reader_import(
            &root,
            include_bytes!("../../../scripts/fixtures/epub/image-diagnostics.epub"),
        );
        assert!(!result["sections"].as_array().unwrap().is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "requires external EPUB paths, empty library directory and new report path"]
    fn search_v2_epub_import_evaluation() {
        use std::io::Read;
        let input = fs::read(std::env::var("PAPERCUT_EPUB_EVAL_INPUT").unwrap()).unwrap();
        let input: serde_json::Value = serde_json::from_slice(&input).unwrap();
        let paths: Vec<std::path::PathBuf> =
            serde_json::from_value(input["files"].clone()).unwrap();
        assert!(!paths.is_empty());
        let root = std::env::var("PAPERCUT_EPUB_EVAL_LIBRARY").unwrap();
        let root = std::path::Path::new(&root);
        assert!(
            fs::read_dir(root).unwrap().next().is_none(),
            "library must be empty"
        );
        let mut seen = std::collections::HashSet::new();
        let documents = paths
            .iter()
            .map(|path| {
                let mut bytes = Vec::new();
                fs::File::open(path)
                    .unwrap()
                    .take(super::MAX_EPUB_UPLOAD_BYTES + 1)
                    .read_to_end(&mut bytes)
                    .unwrap();
                assert!(bytes.len() as u64 <= super::MAX_EPUB_UPLOAD_BYTES);
                assert!(
                    seen.insert(super::source_upload_id(&bytes)),
                    "duplicate EPUB source"
                );
                let mut result = check_epub_reader_import(root, &bytes);
                result["inputPath"] = serde_json::json!(path);
                result
            })
            .collect::<Vec<_>>();
        let output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(std::env::var("PAPERCUT_EPUB_EVAL_OUTPUT").unwrap())
            .unwrap();
        serde_json::to_writer_pretty(output, &serde_json::json!({"documents":documents})).unwrap();
    }

    #[test]
    fn stored_cover_names_are_fixed_to_safe_raster_types() {
        assert_eq!(stored_cover_file_name("image/png"), Some("cover.png"));
        assert_eq!(stored_cover_file_name("image/jpeg"), Some("cover.jpg"));
        assert_eq!(stored_cover_file_name("image/svg+xml"), None);
        assert_eq!(stored_cover_file_name("../../source.html"), None);
    }

    #[test]
    fn pasted_text_requires_readable_content() {
        assert!(validate_pasted_text("A pasted note").is_ok());
        assert!(validate_pasted_text(" \n\t ").is_err());
    }

    #[test]
    fn invalid_cover_is_dropped_before_failed_index_cleanup() {
        let dir = std::env::temp_dir().join(format!(
            "papercut-upload-cleanup-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let mut parsed = ParsedDocument {
            source_formatting: None,
            title: "Test".into(),
            format: "html".into(),
            view_html: "<html><body>Test</body></html>".into(),
            sections: vec![ParsedSection {
                heading: None,
                text: "Test".into(),
                page_index: None,
                body_ranges: None,
            }],
            cover: Some(ParsedDocumentCover {
                media_type: "image/png",
                file_name: "cover.png",
                bytes: b"not an image".to_vec(),
            }),
            outline: Vec::new(),
            assets: Vec::new(),
        };
        let mut db = Connection::open_in_memory().expect("open database without upload schema");

        let error = write_and_index_document(
            &dir,
            &mut db,
            "abc",
            "/uploads/abc.html",
            &mut parsed,
            Some("example.html"),
            1,
            4,
            None,
        )
        .expect_err("missing schema must fail");

        assert!(error.contains("Document upload database error"));
        assert!(parsed.cover.is_none());
        assert!(!dir.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_delete_transaction_restores_staged_files() {
        let root = std::env::temp_dir().join(format!(
            "papercut-upload-delete-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let dir = root.join("abc");
        fs::create_dir_all(&dir).expect("create document directory");
        fs::write(dir.join("source.html"), b"test").expect("write document source");

        let error = delete_stored_document(&dir, "abc", || Err("database failed".into()))
            .expect_err("delete must fail");

        assert_eq!(error, "database failed");
        assert!(dir.join("source.html").is_file());
        assert!(!root.join(".abc.deleting").exists());
        fs::remove_dir_all(root).expect("remove test directory");
    }
}
