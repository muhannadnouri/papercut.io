//! PDF page-text sidecar and FTS indexing orchestration.

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Deserialize;
use tauri::Runtime;

use super::super::cover::{write_pdf_thumbnail, PNG_COVER_FILE_NAME, THUMBNAIL_MEDIA_TYPE};
use super::super::parsed::ParsedDocumentCover;
use super::super::parsed::{ParsedDocument, ParsedSection};
use super::super::storage::{
    upload_dir, upload_reference_from_url, upload_source_path, StoredSourceKind,
};
use super::super::store::{
    find_upload_by_id, open_db, upsert_document_in_transaction, PdfTextStatus,
};
use super::super::types::{PdfReview, UploadedDocument};
use super::narration::{reconstruct_narration_segments, PdfNarrationSegment};
use super::page_text::{
    decode_layer, encode_layer, has_ocr_text_marker, read_page_text_layer, write_page_text_layer,
    PageOcr, PageTextLayer, ReadingBlock,
};

pub(crate) const MAX_PDF_PAGES: u32 = 2_000;
const MAX_TITLE_CHARS: usize = 512;
const MAX_READING_COPY_TEXT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PdfPageReview {
    Unflagged,
    Blank,
    Flagged,
    MissingGeometry,
}

pub(crate) struct PdfReadingText {
    pub(crate) text_sources: Vec<&'static str>,
    pub(crate) title: String,
    pub(crate) partial: bool,
    pub(crate) pages: Vec<String>,
    pub(crate) layouts: Vec<Option<Vec<ReadingBlock>>>,
    pub(crate) edges: Vec<super::narration::ReadingMargins>,
    pub(crate) review_pages: Vec<PdfPageReview>,
    pub(crate) styles: Vec<super::narration::ReadingStyles>,
    pub(crate) seam_edges: Vec<super::narration::ReadingSeamEdges>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PdfPageTextRequest {
    document_url: String,
    layer: PageTextLayer,
    attempt: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PdfPageTextReadRequest {
    document_url: String,
    page_index: u32,
    attempt: Option<String>,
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
    review: Option<PdfReview>,
    #[serde(default)]
    accepted_pages: Vec<u32>,
    attempt: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PdfRecognitionRequest {
    document_url: String,
    attempt: String,
}

pub(crate) fn begin_pdf_recognition<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: PdfRecognitionRequest,
) -> Result<(), String> {
    if request.attempt.is_empty() || request.attempt.len() > 100 {
        return Err("Invalid PDF recognition attempt".into());
    }
    let (id, _) = validated_pdf_upload(app, &request.document_url)?;
    let mut db = open_db(app)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    tx.execute(
        "INSERT INTO uploaded_pdf_ocr_state (document_id, attempt) VALUES (?1, ?2)
         ON CONFLICT(document_id) DO UPDATE SET attempt=excluded.attempt",
        params![id, request.attempt],
    )
    .map_err(sql_error)?;
    tx.execute(
        "DELETE FROM uploaded_pdf_ocr_layers WHERE document_id=?1 AND attempt NOT IN ('', ?2)",
        params![id, request.attempt],
    )
    .map_err(sql_error)?;
    tx.commit().map_err(sql_error)
}

pub(crate) fn discard_pdf_recognition<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: PdfRecognitionRequest,
) -> Result<(), String> {
    if request.attempt.is_empty() {
        return Err("Invalid PDF recognition attempt".into());
    }
    let (id, _) = validated_pdf_upload(app, &request.document_url)?;
    let mut db = open_db(app)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    tx.execute(
        "DELETE FROM uploaded_pdf_ocr_layers WHERE document_id=?1 AND attempt=?2",
        params![id, request.attempt],
    )
    .map_err(sql_error)?;
    tx.execute(
        "UPDATE uploaded_pdf_ocr_state SET attempt=NULL WHERE document_id=?1 AND attempt=?2",
        params![id, request.attempt],
    )
    .map_err(sql_error)?;
    tx.commit().map_err(sql_error)
}

fn sql_error(error: rusqlite::Error) -> String {
    error.to_string()
}

fn require_attempt(db: &Connection, id: &str, attempt: &str) -> Result<(), String> {
    let active: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM uploaded_pdf_ocr_state WHERE document_id=?1 AND attempt=?2)",
        params![id, attempt],
        |row| row.get(0),
    ).map_err(sql_error)?;
    if !active {
        return Err("PDF recognition attempt is no longer active".into());
    }
    Ok(())
}

fn stored_layer(
    db: &Connection,
    id: &str,
    attempt: &str,
    page: u32,
) -> Result<Option<PageTextLayer>, String> {
    let layer: Option<Vec<u8>> = db.query_row(
        "SELECT layer FROM uploaded_pdf_ocr_layers WHERE document_id=?1 AND attempt=?2 AND page_index=?3",
        params![id, attempt, page],
        |row| row.get(0),
    ).optional().map_err(sql_error)?;
    layer
        .as_deref()
        .map(|bytes| decode_layer(bytes, page))
        .transpose()
}

pub(in crate::document_uploads) fn committed_layer(
    db: &Connection,
    id: &str,
    dir: &std::path::Path,
    page: u32,
) -> Result<PageTextLayer, String> {
    match stored_layer(db, id, "", page)? {
        Some(layer) => Ok(layer),
        None => read_page_text_layer(dir, page),
    }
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
    let mut db = open_db(app)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    if let Some(attempt) = request.attempt {
        require_attempt(&tx, &id, &attempt)?;
        tx.execute(
            "INSERT OR REPLACE INTO uploaded_pdf_ocr_layers (document_id, attempt, page_index, layer)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, attempt, request.layer.page_index, encode_layer(&request.layer)?],
        ).map_err(sql_error)?;
    } else {
        let document = find_upload_by_id(&tx, &id)?.ok_or("PDF upload metadata is missing")?;
        if document.text_status != "processing" {
            return Err("Finalized PDFs require a recognition attempt".into());
        }
        write_page_text_layer(&upload_dir(app, &id)?, &request.layer)?;
    }
    tx.commit().map_err(sql_error)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PdfPageTextResponse {
    #[serde(flatten)]
    layer: PageTextLayer,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    structure: std::collections::BTreeMap<&'static str, usize>,
    has_preview: bool,
}

// Retry protection and export must agree on recovered tables and on scans
// that provide the only reliable view of a flattened numeric grid.
fn prepare_saved_layout(layer: &mut PageTextLayer) {
    super::table_recovery::recover_saved(layer);
    super::visuals::prefer_grid_preview(layer, || None);
}

/// Return one validated derived page layer for viewer integrations without
/// reparsing the canonical PDF or loading the rest of the document.
pub(crate) fn get_pdf_page_text_layer<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: PdfPageTextReadRequest,
) -> Result<PdfPageTextResponse, String> {
    let (id, _) = validated_pdf_upload(app, &request.document_url)?;
    if request.page_index >= MAX_PDF_PAGES {
        return Err(format!("PDF exceeds the {MAX_PDF_PAGES}-page limit"));
    }
    let db = open_db(app)?;
    let mut layer = if let Some(attempt) = request.attempt.as_deref() {
        stored_layer(&db, &id, attempt, request.page_index)?
            .ok_or("No staged recognition for this page")?
    } else {
        committed_layer(&db, &id, &upload_dir(app, &id)?, request.page_index)?
    };
    if request.attempt.is_none() {
        if let Some(PageOcr::Myna { reading_layout, .. }) = &mut layer.ocr {
            // Only file-backed pages can own a separate layout. Never borrow
            // one from an earlier attempt for a newer committed result.
            if reading_layout.is_none() {
                let legacy: Option<String> = db.query_row(
                    "SELECT layout FROM uploaded_pdf_reading_layout WHERE document_id=?1 AND page_index=?2
                     AND NOT EXISTS (SELECT 1 FROM uploaded_pdf_ocr_layers
                         WHERE document_id=?1 AND page_index=?2 AND attempt='')",
                    params![id, request.page_index], |row| row.get(0)
                ).optional().map_err(sql_error)?;
                if let Some(json) = legacy {
                    *reading_layout = Some(serde_json::from_str(&json).map_err(|e| e.to_string())?);
                    super::page_text::validate(&layer)?;
                }
            }
        }
    }
    prepare_saved_layout(&mut layer);
    // Report what a text-only replacement would lose without sending images over IPC.
    let mut layout = match &mut layer.ocr {
        Some(PageOcr::Myna { reading_layout, .. }) => reading_layout.take().unwrap_or_default(),
        None => Vec::new(),
    };
    super::visuals::prepare_saved_visuals(&mut layout, None);
    let has_preview = layout.iter().any(|block| {
        matches!(
            block,
            ReadingBlock::Figure { .. } | ReadingBlock::PagePreview { .. }
        )
    });
    let mut structure = std::collections::BTreeMap::new();
    for block in layout {
        let kind = match block {
            ReadingBlock::Paragraph(_)
            | ReadingBlock::PagePreview {
                art: false,
                uncovered: false,
                ..
            } => continue,
            ReadingBlock::Figure { .. } => "figure",
            ReadingBlock::Table { .. } => "table",
            ReadingBlock::PagePreview { .. } => "pagePreview",
            ReadingBlock::Contents(_) => "contents",
            ReadingBlock::Footnote { .. } => "footnote",
            ReadingBlock::Heading { .. } => "heading",
            ReadingBlock::SectionBreak => "sectionBreak",
            ReadingBlock::List(_) => "list",
        };
        *structure.entry(kind).or_default() += 1;
    }
    Ok(PdfPageTextResponse {
        layer,
        structure,
        has_preview,
    })
}

/// Tell the viewer whether finalized sidecars require indexed OCR-aware Find.
pub(crate) fn pdf_has_ocr_text<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
) -> Result<bool, String> {
    let (id, _) = validated_pdf_upload(app, document_url)?;
    committed_has_ocr(&open_db(app)?, &id, &upload_dir(app, &id)?)
}

fn committed_has_ocr(db: &Connection, id: &str, dir: &std::path::Path) -> Result<bool, String> {
    let stored: Option<bool> = db
        .query_row(
            "SELECT has_ocr FROM uploaded_pdf_ocr_state WHERE document_id=?1",
            [id],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql_error)?
        .flatten();
    Ok(stored.unwrap_or_else(|| has_ocr_text_marker(dir)))
}

fn committed_incomplete(db: &Connection, id: &str) -> Result<Option<bool>, String> {
    Ok(db
        .query_row(
            "SELECT incomplete FROM uploaded_pdf_ocr_state WHERE document_id=?1",
            [id],
            |row| row.get(0),
        )
        .optional()
        .map_err(sql_error)?
        .flatten())
}

/// Read the committed text, layout and coverage from one SQLite snapshot.
/// An interrupted retry may have newer rows for only part of a document.
/// Read published layers first and consult the legacy layout table only for
/// pages without one. Keep omitted slots so PDF page numbers stay stable.
pub(crate) fn pdf_reading_text<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
    selection: impl FnOnce(usize) -> Result<Vec<bool>, String>,
) -> Result<PdfReadingText, String> {
    let (id, _) = validated_pdf_upload(app, document_url)?;
    let mut db = open_db(app)?;
    let tx = db.transaction().map_err(sql_error)?;
    let document = find_upload_by_id(&tx, &id)?.ok_or("PDF upload metadata is missing")?;
    let count = usize::try_from(document.sections).map_err(|_| "PDF page count is invalid")?;
    let image_only = document.text_status == "recognition-required"
        && document
            .ocr_review
            .as_ref()
            .is_some_and(|review| review.image_only);
    let has_text = matches!(
        document.text_status.as_str(),
        "ready" | "recognition-available"
    );
    let valid_pdf = document.source_kind == "pdf" && (1..=MAX_PDF_PAGES as usize).contains(&count);
    if !valid_pdf || !(has_text || image_only) {
        return Err("PDF text has not been finalized.".into());
    }
    let included = selection(count)?;
    if included.len() != count {
        return Err("Invalid PDF page selection".into());
    }
    let pages = {
        let mut query = tx.prepare(
            "SELECT page_index, text FROM uploaded_sections WHERE document_id=?1 ORDER BY ordinal",
        ).map_err(sql_error)?;
        let mut rows = query.query([&id]).map_err(sql_error)?;
        let mut pages = Vec::with_capacity(count);
        let mut bytes = 0usize;
        while let Some(row) = rows.next().map_err(sql_error)? {
            let text: String = if included.get(pages.len()) == Some(&true) {
                row.get(1).map_err(sql_error)?
            } else {
                String::new()
            };
            bytes = bytes.saturating_add(text.len());
            if row.get::<_, usize>(0).map_err(sql_error)? != pages.len() || pages.len() == count {
                return Err("Invalid PDF page order".into());
            }
            if bytes > MAX_READING_COPY_TEXT_BYTES {
                return Err("PDF text exceeds the export limit.".into());
            }
            pages.push(text);
        }
        pages
    };
    if pages.len() != count {
        return Err("No finalized text is available for this PDF.".into());
    }
    let mut layouts = vec![None; count];
    let mut query = tx
        .prepare(
            "SELECT page_index, layout FROM uploaded_pdf_reading_layout AS legacy
                  WHERE document_id=?1 AND NOT EXISTS (
                    SELECT 1 FROM uploaded_pdf_ocr_layers AS current
                    WHERE current.document_id=legacy.document_id AND current.attempt=''
                      AND current.page_index=legacy.page_index)",
        )
        .map_err(|error| error.to_string())?;
    let mut rows = query.query([&id]).map_err(|error| error.to_string())?;
    let mut bytes = 0usize;
    while let Some(row) = rows.next().map_err(|error| error.to_string())? {
        let page: usize = row.get(0).map_err(|error| error.to_string())?;
        if included.get(page) == Some(&false) {
            continue;
        }
        let json: String = row.get(1).map_err(|error| error.to_string())?;
        bytes = bytes.saturating_add(json.len());
        if page >= count || bytes > 64 * 1024 * 1024 {
            return Err("PDF reading layout exceeds the export limit.".into());
        }
        layouts[page] = Some(serde_json::from_str(&json).map_err(|error| error.to_string())?);
    }
    let dir = upload_dir(app, &id)?;
    let mut flagged = vec![false; count];
    if let Some(review) = &document.ocr_review {
        for page in review
            .failed_pages
            .iter()
            .chain(&review.unrecognized_pages)
            .chain(&review.low_confidence_pages)
        {
            if let Some(flag) = flagged.get_mut((*page as usize).wrapping_sub(1)) {
                *flag = true;
            }
        }
    }
    let mut edges = Vec::with_capacity(count);
    let mut review_pages = Vec::with_capacity(count);
    let mut styles = Vec::with_capacity(count);
    let mut seam_edges = Vec::with_capacity(count);
    let mut text_sources = Vec::new();
    let mut style_bytes = 0usize;
    for (page_index, needs_review) in flagged.into_iter().enumerate() {
        if !included[page_index] {
            review_pages.push(PdfPageReview::Unflagged);
            edges.push(Default::default());
            styles.push(Default::default());
            seam_edges.push(Default::default());
            continue;
        }
        // Geometry is optional for older finalized reading copies.
        match committed_layer(&tx, &id, &dir, page_index as u32) {
            Ok(mut layer) => {
                // A retry can leave a mix of engines. Attribute only selected text
                // with a known layer, never the last job or an image-only preview.
                if !pages[page_index].trim().is_empty() {
                    let source = if layer.ocr.is_some() {
                        "Myna OCR"
                    } else if layer.blocks.iter().any(|block| block.confidence.is_some()) {
                        "Tesseract"
                    } else {
                        "Original PDF"
                    };
                    if !text_sources.contains(&source) {
                        text_sources.push(source);
                    }
                }
                // Older sidecars can keep the layout separately from its boxes.
                // Reunite them only on the export copy of the committed page.
                let counted = layouts[page_index].is_some();
                if let Some(PageOcr::Myna { reading_layout, .. }) = &mut layer.ocr {
                    if reading_layout.is_none() {
                        *reading_layout = layouts[page_index].take();
                    }
                }
                prepare_saved_layout(&mut layer);
                let structured = super::narration::structured_page(&layer);
                // New documents keep one layout in the committed layer. Older snapshots may already have one.
                if let Some(PageOcr::Myna { reading_layout, .. }) = &mut layer.ocr {
                    if let Some(layout) = reading_layout.take() {
                        if !counted {
                            // One layer is bounded by MAX_LAYER_BYTES.
                            let size = serde_json::to_vec(&layout)
                                .map_err(|e| e.to_string())?
                                .len();
                            bytes = bytes.saturating_add(size);
                            if bytes > 64 * 1024 * 1024 {
                                return Err("PDF reading layout exceeds the export limit.".into());
                            }
                        }
                        layouts[page_index] = Some(layout);
                    }
                }
                review_pages.push(match layer.ocr {
                    Some(PageOcr::Myna {
                        blank_page: true, ..
                    }) => PdfPageReview::Blank,
                    Some(PageOcr::Myna {
                        needs_review: true, ..
                    }) => PdfPageReview::Flagged,
                    _ if needs_review => PdfPageReview::Flagged,
                    _ => PdfPageReview::Unflagged,
                });
                let page_styles = super::narration::reading_styles(layer.clone());
                for (text, runs) in &page_styles {
                    style_bytes = style_bytes.saturating_add(text.len()).saturating_add(
                        runs.len()
                            .saturating_mul(std::mem::size_of::<super::page_text::TextStyleRun>()),
                    );
                }
                if style_bytes > 64 * 1024 * 1024 {
                    return Err("PDF reading formatting exceeds the export limit.".into());
                }
                styles.push(page_styles);
                seam_edges.push(super::narration::reading_seam_edges(layer.clone()));
                edges.push(if structured {
                    Default::default()
                } else {
                    super::narration::reading_edges(layer)
                });
            }
            Err(_) => {
                review_pages.push(PdfPageReview::MissingGeometry);
                edges.push(Default::default());
                styles.push(Default::default());
                seam_edges.push(Default::default());
            }
        }
    }
    if pages.iter().all(|page| page.trim().is_empty())
        && !layouts
            .iter()
            .flatten()
            .any(|blocks: &Vec<ReadingBlock>| !blocks.is_empty())
    {
        return Err("No finalized text is available for this PDF.".into());
    }
    Ok(PdfReadingText {
        text_sources,
        title: document.title,
        // Current review lists are exhaustive. Only legacy copies need the
        // document-wide fallback when the selected pages have no warnings.
        partial: if document.ocr_review.is_some() {
            review_pages.contains(&PdfPageReview::Flagged)
        } else {
            committed_incomplete(&tx, &id)?
                .unwrap_or(document.text_status == "recognition-available")
        },
        pages,
        layouts,
        edges,
        review_pages,
        styles,
        seam_edges,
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
    let mut db = open_db(app)?;
    let tx = db.transaction().map_err(sql_error)?;
    let document =
        find_upload_by_id(&tx, &id)?.ok_or_else(|| "PDF upload metadata is missing".to_string())?;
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
        committed_layer(&tx, &id, &dir, page_index)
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
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    if let Some(attempt) = request.attempt.as_deref() {
        require_attempt(&tx, &id, attempt)?;
        // Only publish pages accepted by this run. A resumed attempt may still
        // contain incompatible layouts or pages that failed reprocessing.
        let mut publish = tx
            .prepare(
                "UPDATE OR REPLACE uploaded_pdf_ocr_layers SET attempt=''
             WHERE document_id=?1 AND attempt=?2 AND page_index=?3",
            )
            .map_err(sql_error)?;
        for page in &request.accepted_pages {
            if *page >= request.page_count
                || publish
                    .execute(params![id, attempt, page])
                    .map_err(sql_error)?
                    != 1
            {
                return Err("Invalid staged PDF page".into());
            }
        }
    }
    let existing =
        find_upload_by_id(&tx, &id)?.ok_or_else(|| "PDF upload metadata is missing".to_string())?;
    let title = normalized_title(request.title.as_deref(), &existing.title);
    let dir = upload_dir(app, &id)?;
    let mut projections = Vec::with_capacity(request.page_count as usize);
    let mut has_ocr_text = false;

    // A rejected retry must keep the only copy of a file-backed layout.
    // Published replacements own their layouts in the committed layer.
    tx.execute(
        "DELETE FROM uploaded_pdf_reading_layout WHERE document_id=?1 AND
         (page_index>=?2 OR page_index IN
          (SELECT page_index FROM uploaded_pdf_ocr_layers WHERE document_id=?1 AND attempt=''))",
        params![id, request.page_count],
    )
    .map_err(|error| error.to_string())?;
    for page_index in 0..request.page_count {
        let layer = match stored_layer(&tx, &id, "", page_index)? {
            Some(layer) => layer,
            None => {
                // File-backed legacy pages need a snapshot if their geometry disappears.
                let layer = read_page_text_layer(&dir, page_index)?;
                if let Some(PageOcr::Myna {
                    reading_layout: Some(layout),
                    ..
                }) = &layer.ocr
                {
                    tx.execute(
                        "INSERT OR REPLACE INTO uploaded_pdf_reading_layout (document_id, page_index, layout) VALUES (?1, ?2, ?3)",
                        params![id, page_index, serde_json::to_string(layout).map_err(|e| e.to_string())?],
                    ).map_err(sql_error)?;
                }
                layer
            }
        };
        has_ocr_text |= layer.has_ocr_text();
        projections.push(super::narration::prepare_search_page(layer));
    }
    let sections = super::narration::finish_search_pages(projections)
        .enumerate()
        .map(|(page_index, (text, body_ranges))| ParsedSection {
            heading: None,
            text,
            page_index: Some(page_index as u32),
            body_ranges: Some(body_ranges),
        })
        .collect();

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
    upsert_document_in_transaction(
        &tx,
        &id,
        &request.document_url,
        &parsed,
        existing.original_file_name.as_deref(),
        source_kind,
        existing.imported_at_ms,
        existing.bytes,
        request.text_status,
    )?;
    if let Some(review) = &request.review {
        let mut seen = std::collections::HashSet::new();
        let known_engine = matches!(review.engine.as_str(), "myna" | "tesseract");
        let known_language = matches!(review.language.as_str(), "eng" | "ara");
        let unique_valid_pages = review
            .failed_pages
            .iter()
            .chain(&review.unrecognized_pages)
            .chain(&review.low_confidence_pages)
            .all(|page| (1..=request.page_count).contains(page) && seen.insert(*page));
        if request.attempt.is_none() || !known_engine || !known_language || !unique_valid_pages {
            return Err("Invalid PDF recognition review".into());
        }
    }
    // A metadata-only refresh must keep the previous coverage warning.
    let replacing_index = request.attempt.is_some() || existing.text_status == "processing";
    let incomplete = if request.review.is_some() {
        true
    } else if replacing_index {
        matches!(request.text_status, PdfTextStatus::RecognitionAvailable)
    } else {
        committed_incomplete(&tx, &id)?.unwrap_or(existing.text_status == "recognition-available")
    };
    tx.execute(
        "INSERT INTO uploaded_pdf_ocr_state (document_id, generation, has_ocr, incomplete)
         VALUES (?1, 1, ?2, ?3) ON CONFLICT(document_id) DO UPDATE SET
         generation=generation+1, attempt=NULL, has_ocr=excluded.has_ocr, incomplete=excluded.incomplete",
        params![id, has_ocr_text, incomplete],
    ).map_err(sql_error)?;
    if request.attempt.is_some() {
        let review = request
            .review
            .map(|value| serde_json::to_string(&value))
            .transpose()
            .map_err(|error| error.to_string())?;
        tx.execute(
            "UPDATE uploaded_pdf_ocr_state SET review=?2 WHERE document_id=?1",
            params![id, review],
        )
        .map_err(sql_error)?;
    }
    tx.execute(
        "DELETE FROM uploaded_pdf_ocr_layers WHERE document_id=?1 AND attempt<>''",
        [&id],
    )
    .map_err(sql_error)?;
    tx.commit().map_err(sql_error)?;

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

    fn test_pdf() -> (
        tempfile::TempDir,
        tauri::App<tauri::test::MockRuntime>,
        UploadedDocument,
    ) {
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
        (directory, app, doc)
    }

    #[test]
    fn retry_protects_the_same_flattened_grid_preview_as_export() {
        let (_directory, app, doc) = test_pdf();
        let blocks: Vec<_> = (0..16)
            .map(|i| PageTextBlock {
                order: i,
                text: if i < 4 {
                    "١٢٫٥\n"
                } else {
                    "بيانات\n"
                }
                .into(),
                bounds: [
                    400. - 100. * (i / 4) as f32,
                    50. + 40. * (i % 4) as f32,
                    10.,
                    10.,
                ],
                confidence: None,
                styles: vec![],
            })
            .collect();
        let layout = vec![
            ReadingBlock::PagePreview {
                jpeg: "/9j/".into(),
                art: false,
                uncovered: false,
            },
            ReadingBlock::Paragraph(blocks.iter().map(|b| b.text.trim().into()).collect()),
        ];
        let mut layer = PageTextLayer {
            schema_version: 2,
            page_index: 0,
            width: 500.,
            height: 500.,
            blocks,
            ocr: Some(PageOcr::Myna {
                model_revision: "a".repeat(40),
                text_rotation: 0,
                block_rotations: vec![],
                layout_version: 1,
                needs_review: true,
                blank_page: false,
                reading_layout: Some(layout.clone()),
            }),
        };
        let dir = upload_dir(app.handle(), &doc.id).unwrap();
        for separate in [false, true] {
            if separate {
                let Some(PageOcr::Myna { reading_layout, .. }) = &mut layer.ocr else {
                    unreachable!()
                };
                *reading_layout = None;
                open_db(app.handle()).unwrap().execute(
                    "INSERT INTO uploaded_pdf_reading_layout (document_id,page_index,layout) VALUES (?1,0,?2)",
                    params![doc.id,serde_json::to_string(&layout).unwrap()]).unwrap();
            }
            write_page_text_layer(&dir, &layer).unwrap();
            if separate {
                begin_pdf_recognition(
                    app.handle(),
                    PdfRecognitionRequest {
                        document_url: doc.url.clone(),
                        attempt: "retry".into(),
                    },
                )
                .unwrap();
                finalize_pdf_index(
                    app.handle(),
                    PdfFinalizeRequest {
                        document_url: doc.url.clone(),
                        attempt: Some("retry".into()),
                        title: None,
                        thumbnail: None,
                        page_count: 1,
                        accepted_pages: vec![],
                        text_status: PdfTextStatus::Ready,
                        review: None,
                    },
                )
                .unwrap();
                let copy = pdf_reading_text(app.handle(), &doc.url, |_| Ok(vec![true])).unwrap();
                assert!(matches!(
                    copy.layouts[0].as_ref().unwrap()[0],
                    ReadingBlock::PagePreview { art: true, .. }
                ));
            }
            let response = get_pdf_page_text_layer(
                app.handle(),
                PdfPageTextReadRequest {
                    document_url: doc.url.clone(),
                    page_index: 0,
                    attempt: None,
                },
            )
            .unwrap();
            assert_eq!(response.structure.get("pagePreview"), Some(&1));
            assert!(response.has_preview);
            assert_eq!(response.layer.blocks, layer.blocks);
        }
    }

    #[test]
    fn image_only_copy_exports_without_searchable_text() {
        let (_directory, app, doc) = test_pdf();

        let attempt = "images";
        begin_pdf_recognition(
            app.handle(),
            PdfRecognitionRequest {
                document_url: doc.url.clone(),
                attempt: attempt.into(),
            },
        )
        .unwrap();
        store_pdf_page_text(
            app.handle(),
            PdfPageTextRequest {
                document_url: doc.url.clone(),
                attempt: Some(attempt.into()),
                layer: PageTextLayer {
                    schema_version: 1,
                    page_index: 0,
                    width: 100.0,
                    height: 100.0,
                    blocks: vec![],
                    ocr: Some(PageOcr::Myna {
                        model_revision: "cb972d4a26b23913321752586b580e673c678feb".into(),
                        text_rotation: 0,
                        block_rotations: Vec::new(),
                        layout_version: 1,
                        needs_review: true,
                        blank_page: false,
                        reading_layout: Some(vec![ReadingBlock::PagePreview {
                            jpeg: "/9j/".into(),
                            art: true,
                            uncovered: false,
                        }]),
                    }),
                },
            },
        )
        .unwrap();
        let result = finalize_pdf_index(
            app.handle(),
            PdfFinalizeRequest {
                document_url: doc.url.clone(),
                attempt: Some(attempt.into()),
                title: None,
                thumbnail: None,
                page_count: 1,
                accepted_pages: vec![0],
                text_status: PdfTextStatus::RecognitionRequired,
                review: Some(PdfReview {
                    image_only: true,
                    failed_pages: vec![],
                    unrecognized_pages: vec![1],
                    low_confidence_pages: vec![],
                    engine: "myna".into(),
                    language: "eng".into(),
                }),
            },
        )
        .unwrap();
        assert_eq!(result.text_status, "recognition-required");
        assert!(!pdf_has_ocr_text(app.handle(), &doc.url).unwrap());
        let copy = pdf_reading_text(app.handle(), &doc.url, |_| Ok(vec![true])).unwrap();
        assert!(copy.text_sources.is_empty());
        assert!(matches!(
            copy.layouts[0].as_deref(),
            Some([ReadingBlock::PagePreview { .. }])
        ));
    }

    #[test]
    fn reading_copy_uses_finalized_pages_and_preserves_partial_status() {
        let (_directory, app, doc) = test_pdf();
        let layer = |page_index, text: &str, attempt: Option<&str>, native: bool| {
            let blocks = if text.is_empty() {
                Vec::new()
            } else {
                vec![PageTextBlock {
                    text: text.into(),
                    bounds: [1.0, 1.0, 4.0, 3.0],
                    order: 0,
                    confidence: None,
                    styles: Vec::new(),
                }]
            };
            store_pdf_page_text(
                app.handle(),
                PdfPageTextRequest {
                    document_url: doc.url.clone(),
                    attempt: attempt.map(str::to_owned),
                    layer: PageTextLayer {
                        schema_version: 1,
                        page_index,
                        width: 100.0,
                        height: 100.0,
                        ocr: (!text.is_empty() && !native).then(|| PageOcr::Myna {
                            model_revision: "cb972d4a26b23913321752586b580e673c678feb".into(),
                            text_rotation: 0,
                            block_rotations: Vec::new(),
                            layout_version: 0,
                            blank_page: false,
                            needs_review: false,
                            reading_layout: Some(vec![ReadingBlock::Heading {
                                text: text.into(),
                                secondary: false,
                            }]),
                        }),
                        blocks,
                    },
                },
            )
            .unwrap();
        };
        assert!(pdf_reading_text(app.handle(), &doc.url, |n| Ok(vec![true; n])).is_err());
        layer(0, "Finalized text", None, false);
        layer(1, "", None, false);
        finalize_pdf_index(
            app.handle(),
            PdfFinalizeRequest {
                accepted_pages: vec![],
                document_url: doc.url.clone(),
                title: None,
                page_count: 2,
                thumbnail: None,
                review: None,
                text_status: PdfTextStatus::RecognitionAvailable,
                attempt: None,
            },
        )
        .unwrap();
        begin_pdf_recognition(
            app.handle(),
            PdfRecognitionRequest {
                document_url: doc.url.clone(),
                attempt: "retry".into(),
            },
        )
        .unwrap();
        layer(0, "Uncommitted retry", Some("retry"), false);
        assert_eq!(
            get_pdf_page_text_layer(
                app.handle(),
                PdfPageTextReadRequest {
                    document_url: doc.url.clone(),
                    page_index: 0,
                    attempt: None,
                }
            )
            .unwrap()
            .layer
            .blocks[0]
                .text,
            "Finalized text"
        );
        assert!(
            get_pdf_page_text_layer(
                app.handle(),
                PdfPageTextReadRequest {
                    document_url: doc.url.clone(),
                    page_index: 0,
                    attempt: None,
                }
            )
            .unwrap()
            .structure
            .get("heading")
                == Some(&1)
        );
        let snapshot = pdf_reading_text(app.handle(), &doc.url, |n| Ok(vec![true; n])).unwrap();
        let db = open_db(app.handle()).unwrap();
        db.execute(
            "INSERT INTO uploaded_pdf_reading_layout (document_id, page_index, layout) VALUES (?1, 1, 'invalid')",
            [&doc.id],
        ).unwrap();
        let selected = pdf_reading_text(app.handle(), &doc.url, |_| Ok(vec![true, false])).unwrap();
        assert_eq!(selected.text_sources, ["Myna OCR"]);
        assert!(selected.pages[1].is_empty());
        assert_eq!(selected.review_pages[1], PdfPageReview::Unflagged);
        assert!(pdf_reading_text(app.handle(), &doc.url, |_| Err("invalid".into())).is_err());
        assert!(pdf_reading_text(app.handle(), &doc.url, |n| Ok(vec![true; n])).is_err());
        // Legacy layouts can be the only surviving structure. A staged
        // retry on another page must not replace either committed page.
        db.execute(
            "UPDATE uploaded_pdf_reading_layout SET layout=?1 WHERE document_id=?2 AND page_index=1",
            [r#"[{"kind":"list","value":["المجموع ≤ ١٢"]}]"#, &doc.id],
        )
        .unwrap();
        let legacy = pdf_reading_text(app.handle(), &doc.url, |n| Ok(vec![true; n])).unwrap();
        assert_eq!(legacy.layouts[0], snapshot.layouts[0]);
        assert_eq!(
            legacy.layouts[1],
            Some(vec![ReadingBlock::List(vec!["المجموع ≤ ١٢".into()])])
        );
        db.execute(
            "DELETE FROM uploaded_pdf_reading_layout WHERE document_id=?1 AND page_index=1",
            [&doc.id],
        )
        .unwrap();
        drop(db);
        assert_eq!(snapshot.title, "Test copy");
        assert!(snapshot.partial);
        assert_eq!(snapshot.pages, ["Finalized text", ""]);
        assert_eq!(
            snapshot.layouts,
            vec![
                Some(vec![ReadingBlock::Heading {
                    text: "Finalized text".into(),
                    secondary: false
                }]),
                None,
            ]
        );

        let sidecar = upload_dir(app.handle(), &doc.id)
            .unwrap()
            .join("page-text/00000000.json");
        let saved = std::fs::read(&sidecar).unwrap();
        std::fs::remove_file(&sidecar).unwrap();
        let without_geometry =
            pdf_reading_text(app.handle(), &doc.url, |n| Ok(vec![true; n])).unwrap();
        assert_eq!(without_geometry.pages, snapshot.pages);
        assert_eq!(without_geometry.layouts, snapshot.layouts);
        assert_eq!(
            without_geometry.review_pages[0],
            PdfPageReview::MissingGeometry
        );
        std::fs::write(sidecar, saved).unwrap();

        let find = |query: &str| {
            crate::document_uploads::search::find_pdf_text(
                app.handle(),
                crate::document_uploads::types::UploadedPdfFindRequest {
                    document_url: doc.url.clone(),
                    query: query.into(),
                },
            )
            .unwrap()
            .match_count
        };
        let finalize = |attempt: Option<&str>, text_status| {
            finalize_pdf_index(
                app.handle(),
                PdfFinalizeRequest {
                    accepted_pages: attempt.map(|_| vec![0]).unwrap_or_default(),
                    document_url: doc.url.clone(),
                    title: None,
                    page_count: 2,
                    thumbnail: None,
                    review: None,
                    text_status,
                    attempt: attempt.map(str::to_owned),
                },
            )
        };
        let old_generation = find_upload_by_id(&open_db(app.handle()).unwrap(), &doc.id)
            .unwrap()
            .unwrap()
            .ocr_generation
            .unwrap();
        assert_eq!(find("Finalized text"), 1);
        assert_eq!(find("Uncommitted retry"), 0);
        discard_pdf_recognition(
            app.handle(),
            PdfRecognitionRequest {
                document_url: doc.url.clone(),
                attempt: "retry".into(),
            },
        )
        .unwrap();
        assert!(finalize(Some("retry"), PdfTextStatus::Ready).is_err());
        let accepted = finalize(None, PdfTextStatus::Ready).unwrap();
        assert_eq!(accepted.ocr_generation, Some(old_generation + 1));
        assert!(
            pdf_reading_text(app.handle(), &doc.url, |n| Ok(vec![true; n]))
                .unwrap()
                .partial
        );
        assert_eq!(find("Finalized text"), 1);

        begin_pdf_recognition(
            app.handle(),
            PdfRecognitionRequest {
                document_url: doc.url.clone(),
                attempt: "replacement".into(),
            },
        )
        .unwrap();
        layer(0, "Native text", Some("replacement"), true);
        layer(1, "Obsolete staged page", Some("replacement"), true);
        let native = finalize_pdf_index(
            app.handle(),
            PdfFinalizeRequest {
                accepted_pages: vec![0],
                document_url: doc.url.clone(),
                title: None,
                page_count: 2,
                thumbnail: None,
                review: Some(PdfReview {
                    image_only: false,
                    failed_pages: vec![],
                    unrecognized_pages: vec![],
                    low_confidence_pages: vec![2],
                    engine: "tesseract".into(),
                    language: "eng".into(),
                }),
                text_status: PdfTextStatus::Ready,
                attempt: Some("replacement".into()),
            },
        )
        .unwrap();
        assert_eq!(native.ocr_review.unwrap().low_confidence_pages, [2]);
        let snapshot = pdf_reading_text(app.handle(), &doc.url, |n| Ok(vec![true; n])).unwrap();
        assert!(snapshot.partial);
        assert_eq!(snapshot.review_pages[1], PdfPageReview::Flagged);
        let clean = pdf_reading_text(app.handle(), &doc.url, |_| Ok(vec![true, false])).unwrap();
        assert!(!clean.partial);
        assert_eq!(native.ocr_generation, Some(old_generation + 2));
        assert_eq!(find("Obsolete staged page"), 0);
        assert!(!committed_has_ocr(
            &open_db(app.handle()).unwrap(),
            &doc.id,
            &upload_dir(app.handle(), &doc.id).unwrap()
        )
        .unwrap());
        assert_eq!(
            pdf_reading_text(app.handle(), &doc.url, |n| Ok(vec![true; n]))
                .unwrap()
                .pages[0],
            "Native text"
        );
        begin_pdf_recognition(
            app.handle(),
            PdfRecognitionRequest {
                document_url: doc.url.clone(),
                attempt: "replacement".into(),
            },
        )
        .unwrap();
        layer(0, "Published replacement", Some("replacement"), false);
        let updated = finalize(Some("replacement"), PdfTextStatus::Ready).unwrap();
        assert!(updated.ocr_review.is_none());
        assert_eq!(updated.ocr_generation, Some(old_generation + 3));
        assert_eq!(find("Published replacement"), 1);
        assert_eq!(find("Finalized text"), 0);
        let snapshot = pdf_reading_text(app.handle(), &doc.url, |n| Ok(vec![true; n])).unwrap();
        assert!(!snapshot.partial);
        assert_eq!(snapshot.pages, ["Published replacement", ""]);
        assert!(snapshot.layouts[0].is_some());
        let count: u32 = open_db(app.handle())
            .unwrap()
            .query_row(
                "SELECT count(*) FROM uploaded_pdf_reading_layout WHERE document_id=?1",
                [&doc.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
        assert_eq!(
            get_pdf_narration_segments(app.handle(), &doc.url).unwrap()[0].text,
            "Published replacement"
        );
        assert_eq!(
            get_pdf_page_text_layer(
                app.handle(),
                PdfPageTextReadRequest {
                    document_url: doc.url.clone(),
                    page_index: 0,
                    attempt: None,
                }
            )
            .unwrap()
            .layer
            .blocks[0]
                .text,
            "Published replacement"
        );
    }
}
