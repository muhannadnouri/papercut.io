//! PDF page-text sidecar and FTS indexing orchestration.

use serde::Deserialize;
use tauri::Runtime;

use super::super::cover::{write_pdf_thumbnail, PNG_COVER_FILE_NAME, THUMBNAIL_MEDIA_TYPE};
use super::super::parsed::ParsedDocumentCover;
use super::super::parsed::{ParsedDocument, ParsedSection};
use super::super::storage::{
    upload_dir, upload_reference_from_url, upload_source_path, StoredSourceKind,
};
use super::super::store::{find_upload_by_id, open_db, upsert_document, PdfTextStatus};
use super::super::types::UploadedDocument;
use super::narration::{reconstruct_narration_segments, PdfNarrationSegment};
use super::page_text::{
    has_ocr_text_marker, read_page_text_layer, sync_ocr_text_marker, write_page_text_layer,
    PageTextLayer,
};

pub(crate) const MAX_PDF_PAGES: u32 = 2_000;
const MAX_TITLE_CHARS: usize = 512;
const MAX_READING_COPY_TEXT_BYTES: usize = 16 * 1024 * 1024;

pub(crate) struct PdfReadingText {
    pub(crate) title: String,
    pub(crate) partial: bool,
    pub(crate) pages: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PdfPageTextRequest {
    document_url: String,
    layer: PageTextLayer,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PdfPageTextReadRequest {
    document_url: String,
    page_index: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PdfFinalizeRequest {
    document_url: String,
    title: Option<String>,
    page_count: u32,
    thumbnail: Option<Vec<u8>>,
    #[serde(default)]
    text_status: PdfTextStatus,
}

/// Validate and store one page at a time so extraction never sends a complete
/// large document's text and coordinates through one IPC message.
pub(crate) fn store_pdf_page_text<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: PdfPageTextRequest,
) -> Result<(), String> {
    let (id, _) = validated_pdf_upload(app, &request.document_url)?;
    if request.layer.page_index >= MAX_PDF_PAGES {
        return Err(format!("PDF exceeds the {MAX_PDF_PAGES}-page import limit"));
    }
    write_page_text_layer(&upload_dir(app, &id)?, &request.layer)
}

/// Return one validated derived page layer for viewer integrations without
/// reparsing the canonical PDF or loading the rest of the document.
pub(crate) fn get_pdf_page_text_layer<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: PdfPageTextReadRequest,
) -> Result<PageTextLayer, String> {
    let (id, _) = validated_pdf_upload(app, &request.document_url)?;
    if request.page_index >= MAX_PDF_PAGES {
        return Err(format!("PDF exceeds the {MAX_PDF_PAGES}-page limit"));
    }
    read_page_text_layer(&upload_dir(app, &id)?, request.page_index)
}

/// Tell the viewer whether finalized sidecars require indexed OCR-aware Find.
pub(crate) fn pdf_has_ocr_text<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
) -> Result<bool, String> {
    let (id, _) = validated_pdf_upload(app, document_url)?;
    Ok(has_ocr_text_marker(&upload_dir(app, &id)?))
}

/// Read one committed FTS projection. During recognition, page sidecars can
/// contain newer text than the Library is ready to present.
pub(crate) fn pdf_reading_text<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
) -> Result<PdfReadingText, String> {
    let (id, _) = validated_pdf_upload(app, document_url)?;
    if !has_ocr_text_marker(&upload_dir(app, &id)?) {
        return Err("Recognize text in this PDF before exporting a reading copy.".into());
    }
    let mut db = open_db(app)?;
    let tx = db.transaction().map_err(|err| err.to_string())?;
    let document = find_upload_by_id(&tx, &id)?.ok_or("PDF upload metadata is missing")?;
    let count = usize::try_from(document.sections).map_err(|_| "PDF page count is invalid")?;
    if !matches!(
        document.text_status.as_str(),
        "ready" | "recognition-available"
    ) || document.source_kind != "pdf"
        || !(1..=MAX_PDF_PAGES as usize).contains(&count)
    {
        return Err("PDF text has not been finalized.".into());
    }
    let rows = || -> rusqlite::Result<Vec<String>> {
        let mut query = tx.prepare(
            "SELECT page_index, text FROM uploaded_sections WHERE document_id=?1 ORDER BY ordinal",
        )?;
        let mut rows = query.query([id])?;
        let mut pages = Vec::with_capacity(count);
        let mut bytes = 0usize;
        while let Some(row) = rows.next()? {
            let text: String = row.get(1)?;
            bytes = bytes.saturating_add(text.len());
            if row.get::<_, usize>(0)? != pages.len()
                || pages.len() == count
                || bytes > MAX_READING_COPY_TEXT_BYTES
            {
                return Err(rusqlite::Error::InvalidQuery);
            }
            pages.push(text);
        }
        Ok(pages)
    };
    let pages = rows().map_err(|err| format!("Could not read finalized PDF text: {err}"))?;
    if pages.len() != count || pages.iter().all(|page| page.trim().is_empty()) {
        return Err("No finalized text is available for this PDF.".into());
    }
    Ok(PdfReadingText {
        title: document.title,
        partial: document.text_status == "recognition-available",
        pages,
    })
}

/// Load validated sidecars and reconstruct logical prose for narration.
///
/// Papercut currently materializes a complete audiobook chunk list before
/// synthesis. Returning compact page/block runs avoids reparsing the canonical
/// PDF or sending full geometry while retaining the locator data needed by the
/// active-page highlight path.
pub(crate) fn get_pdf_narration_segments<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
) -> Result<Vec<PdfNarrationSegment>, String> {
    let (id, _) = validated_pdf_upload(app, document_url)?;
    let db = open_db(app)?;
    let document =
        find_upload_by_id(&db, &id)?.ok_or_else(|| "PDF upload metadata is missing".to_string())?;
    if StoredSourceKind::from_str(&document.source_kind)? != StoredSourceKind::Pdf {
        return Err("Uploaded PDF source metadata does not match its URL".into());
    }
    if document.text_status == "processing" || document.text_status == "recognition-required" {
        return Err("PDF text has not been indexed".into());
    }
    let page_count =
        u32::try_from(document.sections).map_err(|_| "PDF page count is invalid".to_string())?;
    if page_count == 0 || page_count > MAX_PDF_PAGES {
        return Err("PDF text has not been indexed".into());
    }

    let dir = upload_dir(app, &id)?;
    reconstruct_narration_segments(page_count, |page_index| {
        read_page_text_layer(&dir, page_index)
    })
}

/// Commit all page rows and their FTS entries only after every expected sidecar
/// exists and passes validation. The source PDF remains canonical and sidecars
/// can be rebuilt by a later extractor version.
pub(crate) fn finalize_pdf_index<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: PdfFinalizeRequest,
) -> Result<UploadedDocument, String> {
    if request.page_count == 0 || request.page_count > MAX_PDF_PAGES {
        return Err(format!(
            "PDF page count must be between 1 and {MAX_PDF_PAGES}"
        ));
    }
    let (id, source_kind) = validated_pdf_upload(app, &request.document_url)?;
    let mut db = open_db(app)?;
    let existing =
        find_upload_by_id(&db, &id)?.ok_or_else(|| "PDF upload metadata is missing".to_string())?;
    let title = normalized_title(request.title.as_deref(), &existing.title);
    let dir = upload_dir(app, &id)?;
    let mut sections = Vec::with_capacity(request.page_count as usize);
    let mut has_ocr_text = false;

    let mut counts = std::collections::HashMap::new();
    for page_index in 0..request.page_count {
        for key in super::narration::edge_keys(read_page_text_layer(&dir, page_index)?) {
            *counts.entry(key).or_insert(0usize) += 1;
        }
    }
    let repeated = counts
        .into_iter()
        .filter_map(|(key, count)| (count >= 3).then_some(key))
        .collect();
    for page_index in 0..request.page_count {
        let layer = read_page_text_layer(&dir, page_index)?;
        has_ocr_text |= layer.has_ocr_text();
        let (text, body_ranges) = super::narration::search_content(layer, &repeated);
        sections.push(ParsedSection {
            heading: None,
            text,
            page_index: Some(page_index),
            body_ranges: Some(body_ranges),
        });
    }
    sync_ocr_text_marker(&dir, has_ocr_text)?;

    let cover = match request.thumbnail {
        Some(bytes) => {
            if let Err(error) = write_pdf_thumbnail(&dir, &bytes) {
                log::warn!("Skipping unusable imported PDF thumbnail: {error}");
                None
            } else {
                Some(ParsedDocumentCover {
                    media_type: THUMBNAIL_MEDIA_TYPE,
                    file_name: PNG_COVER_FILE_NAME,
                    bytes,
                })
            }
        }
        None if existing.cover_media_type.as_deref() == Some(THUMBNAIL_MEDIA_TYPE)
            && dir.join(PNG_COVER_FILE_NAME).is_file() =>
        {
            Some(ParsedDocumentCover {
                media_type: THUMBNAIL_MEDIA_TYPE,
                file_name: PNG_COVER_FILE_NAME,
                bytes: Vec::new(),
            })
        }
        None => None,
    };
    let parsed = ParsedDocument {
        source_formatting: None,
        title: title.clone(),
        format: "pdf".into(),
        view_html: String::new(),
        sections,
        cover,
        outline: Vec::new(),
        assets: Vec::new(),
    };
    upsert_document(
        &mut db,
        &id,
        &request.document_url,
        &parsed,
        existing.original_file_name.as_deref(),
        source_kind,
        existing.imported_at_ms,
        existing.bytes,
        request.text_status,
    )?;

    find_upload_by_id(&db, &id)?.ok_or_else(|| "Indexed PDF metadata is missing".to_string())
}

fn validated_pdf_upload<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
) -> Result<(String, StoredSourceKind), String> {
    let (id, source_kind) = upload_reference_from_url(document_url)?;
    if source_kind != StoredSourceKind::Pdf {
        return Err("Document is not an uploaded PDF".into());
    }
    if !upload_source_path(app, &id, source_kind)?.is_file() {
        return Err("PDF source file is missing".into());
    }
    Ok((id, source_kind))
}

fn normalized_title(candidate: Option<&str>, fallback: &str) -> String {
    let candidate = candidate.map(str::trim).filter(|title| !title.is_empty());
    candidate
        .unwrap_or(fallback)
        .chars()
        .take(MAX_TITLE_CHARS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{import_pdf_source, page_text::PageTextBlock};
    use super::*;
    use tauri_plugin_fs::FilePath;

    #[test]
    fn pdf_title_uses_trimmed_metadata_or_fallback() {
        assert_eq!(
            normalized_title(Some("  A PDF Title  "), "file"),
            "A PDF Title"
        );
        assert_eq!(normalized_title(Some("  "), "file"), "file");
    }

    #[test]
    fn reading_copy_uses_finalized_pages_and_preserves_partial_status() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("source.pdf");
        std::fs::write(&path, b"%PDF-1.7 export snapshot").unwrap();
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().identifier =
            directory.path().join("app-data").to_str().unwrap().into();
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_fs::init())
            .build(context)
            .unwrap();
        let doc = import_pdf_source(
            app.handle(),
            FilePath::Path(path),
            "Test copy".into(),
            None,
            &mut |_| {},
        )
        .unwrap();
        let layer = |page_index, text: &str| {
            let blocks = if text.is_empty() {
                Vec::new()
            } else {
                vec![PageTextBlock {
                    text: text.into(),
                    bounds: [1.0, 1.0, 4.0, 3.0],
                    order: 0,
                    confidence: Some(0.9),
                }]
            };
            store_pdf_page_text(
                app.handle(),
                PdfPageTextRequest {
                    document_url: doc.url.clone(),
                    layer: PageTextLayer {
                        schema_version: 1,
                        page_index,
                        width: 100.0,
                        height: 100.0,
                        ocr: None,
                        blocks,
                    },
                },
            )
            .unwrap();
        };
        assert!(pdf_reading_text(app.handle(), &doc.url).is_err());
        layer(0, "Finalized text");
        layer(1, "");
        finalize_pdf_index(
            app.handle(),
            PdfFinalizeRequest {
                document_url: doc.url.clone(),
                title: None,
                page_count: 2,
                thumbnail: None,
                text_status: PdfTextStatus::RecognitionAvailable,
            },
        )
        .unwrap();
        layer(0, "Uncommitted retry");
        let snapshot = pdf_reading_text(app.handle(), &doc.url).unwrap();
        assert_eq!(snapshot.title, "Test copy");
        assert!(snapshot.partial);
        assert_eq!(snapshot.pages, ["Finalized text", ""]);
    }
}
