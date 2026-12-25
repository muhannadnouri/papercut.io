//! Runtime user-document upload feature.
//!
//! Splits the upload pipeline into focused submodules so each concern can grow
//! independently. Dependencies only point downward:
//!
//! ```text
//! commands -> { batch, pipeline, organization, search, store } -> { cover, epub, html, pdf, text, parsed, storage, types }
//! ```
//!
//! - [`commands`]: the thin `#[tauri::command]` edge exposed to the frontend.
//! - [`batch`]: sequential import/delete batches, progress, and import cancellation.
//! - [`cover`]: bounded gallery-thumbnail decoding and persistence.
//! - [`pipeline`]: orchestrates import / get-source / delete.
//! - [`html`]: HTML-specific parsing + sanitization.
//! - [`epub`]: EPUB-specific parsing, sanitization, and generated reading HTML.
//! - [`pdf`]: canonical PDF and bounded per-page text-layer storage.
//! - [`organization`]: folder and manual ordering metadata for uploaded docs.
//! - [`parsed`]: format-neutral parsed document shape.
//! - [`store`]: SQLite schema, persistence, and listing.
//! - [`search`]: FTS5 query building and execution.
//! - [`storage`]: filesystem paths, upload ids, size accounting, clock.
//! - [`text`]: plain-text and Markdown decoding + safe reader HTML generation.
//! - [`types`]: serde DTOs shared across the boundary.

// `commands` is `pub(crate)` so `generate_handler!` in `lib.rs` can reach both
// each command and the hidden `__cmd__*` helper the macro generates beside it.
mod batch;
pub(crate) mod commands;
mod cover;
mod derived;
mod epub;
mod html;
mod organization;
pub(crate) mod original;
mod parsed;
pub(crate) mod pdf;
mod pipeline;
mod reader_assets;
mod search;
mod search_content;
mod search_form;
pub(crate) mod semantic;
mod spelling;
mod state;
mod storage;
mod store;
mod text;
mod types;

pub(crate) use batch::import_scanner_source;
pub(crate) use derived::{
    delete_derived_document, open_document_uploads_db, persist_derived_document,
    read_uploaded_document_source, recover_derived_document_locked, restore_derived_document,
};
#[cfg(feature = "native-tts-core")]
pub(crate) use epub::audiobook_outline;
pub(crate) use epub::{
    normalize_audiobook_outline, read_outline_bytes, upgrade_missing_outline,
    validate_transfer_outline, MAX_OUTLINE_BYTES, OUTLINE_FILE_NAME,
};
pub(crate) use state::DocumentUploadState;
pub(crate) use store::schedule_search_index_rebuild;

// Library transfer consumes this narrow storage API so its removable package
// module never duplicates document parsing, sanitization, indexing, or folder rules.
pub(crate) use organization::{create_folder, list_organization, move_items};
pub(crate) use parsed::{
    is_reader_asset_file_name, OutlineEntry, ParsedDocumentAsset, SourceFormatting,
};
#[cfg(feature = "native-tts-core")]
pub(crate) use pdf::restore_audiobook_pdf;
pub(crate) use pdf::{
    get_pdf_source_path, pdf_reading_text, restore_transferred_pdf, PdfReadingText,
};
#[cfg(feature = "native-tts-core")]
pub(crate) use pipeline::ensure_uploaded_source_exists;
pub(crate) use pipeline::{
    get_source, get_source_locked, restore_transferred_document, stored_reader_asset_paths,
};
pub(crate) use reader_assets::{open_asset_snapshot, read_asset_snapshot};
#[cfg(feature = "native-tts-core")]
pub(crate) use storage::release_source_access;
pub(crate) use storage::{
    now_ms, upload_dir, upload_id_from_url, upload_source_path, validate_upload_id,
    StoredSourceKind, MAX_EPUB_UPLOAD_BYTES, MAX_PDF_UPLOAD_BYTES, MAX_UPLOAD_BYTES,
};
pub(crate) use store::{find_upload_by_id, list_uploads};
pub(crate) use text::escape_html_text;
#[cfg(test)]
pub(crate) use types::UploadedDocumentLocation;
pub(crate) use types::{
    UploadedDocument, UploadedDocumentBatchResult, UploadedDocumentSourceRequest,
    UploadedLibraryCreateFolderRequest, UploadedLibraryFolder, UploadedLibraryMoveItemsRequest,
    UploadedLibraryOrganization,
};

#[cfg(test)]
pub(crate) use html::prepare_html_document;
pub(crate) use html::{
    is_line_label_text, is_reader_href, normalize_text, reader_block_nodes, sanitize_html,
};

/// The Library serializes reader publication and deletion with reference snapshots.
pub(crate) fn with_document_reference_lock<T>(
    operation: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK
        .lock()
        .map_err(|_| "Document reference lock poisoned".to_string())?;
    operation()
}
