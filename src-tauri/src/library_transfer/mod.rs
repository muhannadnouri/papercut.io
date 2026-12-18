//! Portable, one-way Papercut library transfer.
//!
//! Package export/import remains the storage boundary. The `network` module
//! transports that same document-and-optional-audiobook package without
//! introducing a second serialization or restore path.

pub(crate) mod diagnostics;
pub(crate) mod network;
#[cfg(test)]
mod outline_tests;
mod package;
#[cfg(test)]
pub(crate) mod test_support;

pub use network::LibraryTransferState;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions as StdOpenOptions};
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, Runtime};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_fs::{FsExt, OpenOptions};
use zip::ZipArchive;

use crate::document_uploads::{
    create_folder, find_upload_by_id, list_organization, list_uploads, move_items, now_ms,
    open_document_uploads_db, recover_derived_document_locked, restore_transferred_document,
    restore_transferred_pdf, stored_reader_asset_paths, upload_dir, upload_id_from_url,
    upload_source_path, ParsedDocumentAsset, StoredSourceKind, UploadedDocument,
    UploadedLibraryCreateFolderRequest, UploadedLibraryFolder, UploadedLibraryMoveItemsRequest,
};
use crate::native_tts::lock_audiobook_directory;
use crate::translation::library_transfer::{ready_draft, selected_drafts, DraftRecord};
use package::{
    audiobook_file_path, copy_audiobook_file, document_asset_path, document_outline_path,
    document_source_path, open_archive, read_document_asset, read_document_source, read_manifest,
    read_payload, sha256_reader, write_package, TransferAudiobook, TransferAudiobookFile,
    TransferDocument, TransferDocumentAsset, TransferDocumentLocation, TransferFolder,
    TransferManifest, TransferOrganization, TransferOutline, IMAGE_PACKAGE_VERSION, MAX_AUDIOBOOKS,
    MAX_DOCUMENTS, MAX_PACKAGE_BYTES, OUTLINE_PACKAGE_VERSION, PACKAGE_KIND,
};

const PACKAGE_EXTENSION: &str = "papercut-library";
const IOS_EXPORT_DIRECTORY_PREFIX: &str = "library-transfer-ios-export-";
pub(crate) const LIBRARY_TRANSFER_PROGRESS_EVENT: &str = "library-transfer-progress";
const STORAGE_RESERVE_BYTES: u64 = 64 * 1024 * 1024;
const DOCUMENT_STORAGE_MULTIPLIER: u64 = 3;
const STALE_TRANSFER_FILE_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const TRANSFER_FAILED_CODE: &str = "library-transfer-failed";
const INSUFFICIENT_SPACE_CODE: &str = "insufficient-space";

/// Stable failure facts shared by Tauri command rejections and authenticated
/// receiver status frames; localized wording remains a frontend concern.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTransferError {
    code: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    required_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    available_bytes: Option<u64>,
}

impl LibraryTransferError {
    fn message(message: impl Into<String>) -> Self {
        Self {
            code: TRANSFER_FAILED_CODE.into(),
            message: message.into(),
            required_bytes: None,
            available_bytes: None,
        }
    }

    fn with_code(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            ..Self::message(message)
        }
    }

    fn insufficient_space(required_bytes: u64, available_bytes: u64) -> Self {
        Self {
            code: INSUFFICIENT_SPACE_CODE.into(),
            message: format!(
                "Not enough storage for library transfer: {required_bytes} bytes required, {available_bytes} available"
            ),
            required_bytes: Some(required_bytes),
            available_bytes: Some(available_bytes),
        }
    }

    /// Only storage pressure can succeed by retrying the same verified package
    /// later; malformed or incompatible packages will fail identically.
    pub(crate) fn is_retryable(&self) -> bool {
        self.code == INSUFFICIENT_SPACE_CODE
    }
}

impl std::fmt::Display for LibraryTransferError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for LibraryTransferError {}

impl From<String> for LibraryTransferError {
    fn from(message: String) -> Self {
        Self::message(message)
    }
}

impl From<&str> for LibraryTransferError {
    fn from(message: &str) -> Self {
        Self::message(message)
    }
}

pub(crate) type LibraryTransferResult<T> = Result<T, LibraryTransferError>;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTransferExportRequest {
    /// `None` preserves the original whole-library behavior for older callers;
    /// an explicit empty list intentionally excludes ordinary documents.
    document_ids: Option<Vec<String>>,
    #[serde(default)]
    audiobook_ids: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTransferExportResult {
    documents: usize,
    audiobooks: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTransferImportResult {
    selected: usize,
    imported: usize,
    skipped: usize,
    failed: usize,
    folders_created: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    organization_failures: usize,
    audiobooks_selected: usize,
    audiobooks_imported: usize,
    audiobooks_skipped: usize,
    audiobooks_failed: usize,
    imported_audiobooks: Vec<crate::native_tts::NativeSavedAudiobookRecord>,
    failures: Vec<LibraryTransferFailure>,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ProgressOperation {
    Export,
    Import,
    Send,
    Receive,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ProgressPhase {
    Connecting,
    Receiving,
    ChoosingSaveLocation,
    ReadingFile,
    PreparingFile,
    Verifying,
    ImportingDocuments,
    RestoringAudiobooks,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LibraryTransferProgress {
    operation: ProgressOperation,
    phase: ProgressPhase,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes_processed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes_total: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    items_processed: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    items_total: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item: Option<String>,
}

/// Emit locale-neutral transfer facts; the WebView owns wording and number
/// formatting while Rust remains the authority for bytes and restored items.
pub(crate) fn emit_transfer_progress(
    app: &tauri::AppHandle,
    operation: ProgressOperation,
    phase: ProgressPhase,
    bytes: Option<(u64, u64)>,
    items: Option<(usize, usize)>,
    item: Option<String>,
) -> LibraryTransferProgress {
    let progress = LibraryTransferProgress {
        operation,
        phase,
        bytes_processed: bytes.map(|value| value.0),
        bytes_total: bytes.map(|value| value.1),
        items_processed: items.map(|value| value.0),
        items_total: items.map(|value| value.1),
        item,
    };
    if let Some(state) = app.try_state::<LibraryTransferState>() {
        state.diagnostics.progress(&progress);
    }
    #[derive(Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    struct LocalProgress<'a> {
        #[serde(flatten)]
        progress: &'a LibraryTransferProgress,
        #[serde(skip_serializing_if = "Option::is_none")]
        session_id: Option<u64>,
    }
    let session_id = if operation == ProgressOperation::Receive {
        app.try_state::<LibraryTransferState>()
            .and_then(|state| state.receive_session_id())
    } else {
        None
    };
    // Generation metadata is local IPC only; authenticated progress frames contain no native IDs.
    let _ = app.emit(
        LIBRARY_TRANSFER_PROGRESS_EVENT,
        LocalProgress {
            progress: &progress,
            session_id,
        },
    );
    progress
}

type TransferProgressForwarder<'a> = Option<&'a mut dyn FnMut(&LibraryTransferProgress)>;

/// Publish one canonical progress value locally and, for LAN receives, forward
/// that exact value to the authenticated sender over the existing connection.
fn report_transfer_progress(
    app: &tauri::AppHandle,
    operation: ProgressOperation,
    phase: ProgressPhase,
    bytes: Option<(u64, u64)>,
    items: Option<(usize, usize)>,
    item: Option<String>,
    forwarder: &mut TransferProgressForwarder<'_>,
) {
    let progress = emit_transfer_progress(app, operation, phase, bytes, items, item);
    if let Some(forward) = forwarder.as_deref_mut() {
        forward(&progress);
    }
}

struct PreparedPackage {
    manifest: TransferManifest,
    payloads: HashMap<String, PathBuf>,
}

/// Owns a transfer staging file and removes it after every normal success or
/// error path. The file handle is closed first for platforms that cannot unlink
/// an open file; startup cleanup covers process crashes.
pub(crate) struct TransferTempFile {
    path: PathBuf,
    file: Option<File>,
}

impl TransferTempFile {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    fn file_mut(&mut self) -> &mut File {
        self.file.as_mut().expect("transfer temporary file is open")
    }
}

impl Drop for TransferTempFile {
    fn drop(&mut self) {
        self.file.take();
        let _ = fs::remove_file(&self.path);
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LibraryTransferFailure {
    item: String,
    error: String,
}

/// Pick an OS-owned destination and create a documents/folders package.
/// `None` is normal picker cancellation rather than an operation failure.
#[tauri::command]
pub async fn library_transfer_export(
    app: tauri::AppHandle,
    state: tauri::State<'_, LibraryTransferState>,
    request: Option<LibraryTransferExportRequest>,
) -> LibraryTransferResult<Option<LibraryTransferExportResult>> {
    let request = request.unwrap_or_default();
    let trace = state.diagnostics.begin("export");
    let result = tauri::async_runtime::spawn_blocking(move || {
        export_library(app, request.document_ids, request.audiobook_ids)
    })
    .await
    .map_err(|err| LibraryTransferError::message(format!("Library export task failed: {err}")))
    .and_then(|result| result);
    if matches!(&result, Ok(None)) {
        trace.cancelled();
    } else {
        trace.finish(result.as_ref().err());
    }
    result
}

/// Pick a package, merge new documents, and rebuild their target-side FTS rows.
/// `None` is normal picker cancellation rather than an operation failure.
#[tauri::command]
pub async fn library_transfer_import(
    app: tauri::AppHandle,
    state: tauri::State<'_, LibraryTransferState>,
) -> LibraryTransferResult<Option<LibraryTransferImportResult>> {
    let reservation = state.begin_restore()?;
    let trace = state.diagnostics.begin("import");
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _reservation = reservation;
        import_library(app)
    })
    .await
    .map_err(|err| LibraryTransferError::message(format!("Library import task failed: {err}")))
    .and_then(|result| result);
    if let Ok(Some(result)) = &result {
        trace.import_result(result);
    }
    if matches!(&result, Ok(None)) {
        trace.cancelled();
    } else {
        trace.finish(result.as_ref().err());
    }
    result
}

/// On desktop and Android, choose the destination before doing expensive work.
#[cfg(not(target_os = "ios"))]
fn export_library(
    app: tauri::AppHandle,
    document_ids: Option<Vec<String>>,
    audiobook_ids: Vec<String>,
) -> LibraryTransferResult<Option<LibraryTransferExportResult>> {
    let destination = app
        .dialog()
        .file()
        .set_title("Export Papercut Library")
        .set_file_name(format!("papercut-library.{PACKAGE_EXTENSION}"))
        .add_filter("Papercut Library", &[PACKAGE_EXTENSION])
        .blocking_save_file();
    let Some(destination) = destination else {
        return Ok(None);
    };
    emit_transfer_progress(
        &app,
        ProgressOperation::Export,
        ProgressPhase::PreparingFile,
        None,
        None,
        None,
    );
    let mut temp = create_transfer_temp(&app, "export")?;
    let temp_path = temp.path().to_path_buf();
    let result = build_library_package(
        &app,
        temp.file_mut(),
        &temp_path,
        document_ids.as_deref(),
        &audiobook_ids,
        &|| Ok(()),
    )?;
    copy_temp_to_destination(&app, &temp_path, destination)
        .map_err(|error| LibraryTransferError::with_code("export-location", error))?;
    Ok(Some(result))
}

/// The standard iOS save dialog exports an empty placeholder first. Export the
/// completed package instead so a provider never replaces a backup with that placeholder.
#[cfg(target_os = "ios")]
fn export_library(
    app: tauri::AppHandle,
    document_ids: Option<Vec<String>>,
    audiobook_ids: Vec<String>,
) -> LibraryTransferResult<Option<LibraryTransferExportResult>> {
    emit_transfer_progress(
        &app,
        ProgressOperation::Export,
        ProgressPhase::PreparingFile,
        None,
        None,
        None,
    );
    let directory = tempfile::Builder::new()
        .prefix(IOS_EXPORT_DIRECTORY_PREFIX)
        .tempdir_in(transfer_cache_dir(&app)?)
        .map_err(|error| format!("Failed to stage library export: {error}"))?;
    let path = directory
        .path()
        .join(format!("papercut-library.{PACKAGE_EXTENSION}"));
    let mut file = File::create_new(&path)
        .map_err(|error| format!("Failed to create temporary library export: {error}"))?;
    let result = build_library_package(
        &app,
        &mut file,
        &path,
        document_ids.as_deref(),
        &audiobook_ids,
        &|| Ok(()),
    )?;
    file.sync_all()
        .map_err(|error| format!("Failed to finish library export: {error}"))?;
    drop(file);
    emit_transfer_progress(
        &app,
        ProgressOperation::Export,
        ProgressPhase::ChoosingSaveLocation,
        None,
        None,
        None,
    );
    let exported = tauri_plugin_library_transfer::export_package(&app, &path)
        .map_err(|error| LibraryTransferError::with_code("export-location", error))?;
    Ok(exported.then_some(result))
}

/// Stage picker input into a seekable local file, validate the complete archive,
/// then merge each payload through the normal upload pipeline. The staging file
/// is removed whether validation, restoration, or organization fails.
fn import_library(
    app: tauri::AppHandle,
) -> LibraryTransferResult<Option<LibraryTransferImportResult>> {
    let source = app
        .dialog()
        .file()
        .set_title("Import Papercut Library")
        .add_filter("Papercut Library", &[PACKAGE_EXTENSION])
        .blocking_pick_file();
    let Some(source) = source else {
        return Ok(None);
    };

    emit_transfer_progress(
        &app,
        ProgressOperation::Import,
        ProgressPhase::ReadingFile,
        None,
        None,
        None,
    );
    let mut temp = create_transfer_temp(&app, "import")?;
    let temp_path = temp.path().to_path_buf();
    copy_source_to_temp(&app, source, temp.file_mut(), &temp_path)?;
    import_library_package(&app, &temp_path, ProgressOperation::Import, None).map(Some)
}

/// Build the canonical package at an app-owned path so file export and LAN
/// transfer cannot drift into separate serialization or validation paths.
/// Network workers check cancellation between chunks before any archive is advertised.
fn build_library_package(
    app: &tauri::AppHandle,
    file: &mut File,
    path: &Path,
    document_ids: Option<&[String]>,
    audiobook_ids: &[String],
    check: &dyn Fn() -> Result<(), String>,
) -> LibraryTransferResult<LibraryTransferExportResult> {
    check()?;
    let documents = list_uploads(app)?;
    let organization = list_organization(app)?;
    let prepared = prepare_manifest(
        app,
        &documents,
        organization,
        document_ids,
        audiobook_ids,
        check,
    )?;
    if prepared.manifest.documents.is_empty() && prepared.manifest.audiobooks.is_empty() {
        return Err("There are no uploaded documents or saved audiobooks to export".into());
    }
    let result = LibraryTransferExportResult {
        documents: prepared.manifest.documents.len(),
        audiobooks: prepared.manifest.audiobooks.len(),
    };
    ensure_available_space(
        path.parent()
            .ok_or_else(|| "Temporary library package path has no parent".to_string())?,
        manifest_payload_bytes(&prepared.manifest)?,
    )?;
    file.set_len(0).map_err(|err| {
        format!(
            "Failed to reset temporary library package {}: {err}",
            path.display()
        )
    })?;
    file.rewind().map_err(|err| {
        format!(
            "Failed to seek temporary library package {}: {err}",
            path.display()
        )
    })?;
    let writer = BufWriter::new(file);
    write_package(writer, &prepared.manifest, check, |archive_path| {
        let payload_path = prepared
            .payloads
            .get(archive_path)
            .ok_or_else(|| format!("Missing prepared transfer payload: {archive_path}"))?;
        let file = File::open(payload_path).map_err(|err| {
            format!(
                "Failed to open transferred payload {}: {err}",
                payload_path.display()
            )
        })?;
        Ok(Box::new(BufReader::new(file)))
    })?;
    Ok(result)
}

/// Open and restore one already-staged package. Network receive deliberately
/// enters through the same archive checks and merge logic as picker import.
fn import_library_package(
    app: &tauri::AppHandle,
    path: &Path,
    operation: ProgressOperation,
    mut forwarder: TransferProgressForwarder<'_>,
) -> LibraryTransferResult<LibraryTransferImportResult> {
    report_transfer_progress(
        app,
        operation,
        ProgressPhase::Verifying,
        None,
        None,
        None,
        &mut forwarder,
    );
    let file = File::open(path).map_err(|err| {
        format!(
            "Failed to open temporary library package {}: {err}",
            path.display()
        )
    })?;
    let mut archive = open_archive(BufReader::new(file))
        .map_err(|error| LibraryTransferError::with_code("invalid-transfer-file", error))?;
    let manifest = read_manifest(&mut archive)
        .map_err(|error| LibraryTransferError::with_code("invalid-transfer-file", error))?;
    restore_manifest(app, &mut archive, manifest, operation, &mut forwarder)
}

/// Build the manifest without loading every source into memory. Sources are
/// opened again during ZIP writing and must retain the same size/checksum.
/// A stale audiobook selection fails before any subset can be sent.
fn prepare_manifest(
    app: &tauri::AppHandle,
    documents: &[UploadedDocument],
    organization: crate::document_uploads::UploadedLibraryOrganization,
    document_ids: Option<&[String]>,
    audiobook_ids: &[String],
    check: &dyn Fn() -> Result<(), String>,
) -> LibraryTransferResult<PreparedPackage> {
    let selected_audiobook_ids = validate_audiobook_selection(audiobook_ids)?;
    let selected_audiobooks = if selected_audiobook_ids.is_empty() {
        Vec::new()
    } else {
        let matches: Vec<_> = crate::native_tts::list_audiobook_transfer_payloads(app)?
            .into_iter()
            .filter(|audiobook| selected_audiobook_ids.contains(audiobook.record.id.as_str()))
            .collect();
        validate_audiobook_matches(
            &selected_audiobook_ids,
            matches.iter().map(|book| book.record.id.as_str()),
        )?;
        matches
    };
    let required_document_ids = selected_audiobooks
        .iter()
        .filter_map(|audiobook| upload_id_from_url(&audiobook.record.document_url).ok())
        .collect::<HashSet<_>>();
    let selected_document_ids =
        resolve_document_selection(documents, document_ids, &required_document_ids)?;

    let mut payloads = HashMap::new();
    let transfer_documents =
        prepare_documents(app, documents, &selected_document_ids, &mut payloads, check)?;

    let mut transfer_audiobooks = Vec::with_capacity(selected_audiobooks.len());
    if !selected_audiobooks.is_empty() {
        for audiobook in selected_audiobooks {
            let mut files = Vec::with_capacity(audiobook.files.len());
            for file in audiobook.files {
                check()?;
                let mut reader = BufReader::new(
                    File::open(&file.source_path)
                        .map_err(|err| format!("Failed to open saved audiobook payload: {err}"))?,
                );
                let (sha256, bytes) = sha256_reader(&mut reader, check)?;
                let path = audiobook_file_path(&audiobook.storage_key, &file.relative_path);
                payloads.insert(path.clone(), file.source_path);
                files.push(TransferAudiobookFile {
                    relative_path: file.relative_path,
                    path,
                    bytes,
                    sha256,
                });
            }
            transfer_audiobooks.push(TransferAudiobook {
                id: audiobook.record.id,
                title: audiobook.record.title,
                storage_key: audiobook.storage_key,
                files,
            });
        }
    }

    let manifest = TransferManifest {
        kind: PACKAGE_KIND.into(),
        schema_version: export_version(&transfer_documents, transfer_audiobooks.is_empty()),
        created_at_ms: u64::try_from(now_ms()?)
            .map_err(|_| "System timestamp is invalid".to_string())?,
        documents: transfer_documents,
        organization: select_organization(organization, &selected_document_ids),
        audiobooks: transfer_audiobooks,
    };
    Ok(PreparedPackage { manifest, payloads })
}

/// Include the exact import only when the sender selected both it and a derived
/// draft. A draft-only transfer never silently sends the source document.
fn prepare_documents<R: Runtime>(
    app: &tauri::AppHandle<R>,
    documents: &[UploadedDocument],
    selected: &HashSet<String>,
    payloads: &mut HashMap<String, PathBuf>,
    check: &dyn Fn() -> Result<(), String>,
) -> Result<Vec<TransferDocument>, String> {
    let mut drafts = selected_drafts(app, selected)?;
    let sources = drafts
        .values()
        .map(|draft| draft.source_id())
        .collect::<Result<HashSet<_>, _>>()?;
    let db = open_document_uploads_db(app)?;
    let mut result = Vec::new();
    for document in documents.iter().filter(|d| selected.contains(&d.id)) {
        check()?;
        let include_original = sources.contains(&document.id);
        let (committed, draft, reader) = capture_transfer_document(
            app,
            &db,
            &document.id,
            drafts.remove(&document.id).as_ref(),
            include_original,
        )?;
        result.push(prepare_document(
            &committed,
            payloads,
            draft,
            include_original,
            reader,
            check,
        )?);
    }
    result.sort_by_key(|d| d.translation.is_some());
    Ok(result)
}

/// Capture the owned source and current provenance before hashing outside the
/// reference lock. Reject changes to draft ownership or its source selection so
/// a stale Library list cannot export an interrupted or newly published draft.
fn capture_transfer_document<R: Runtime>(
    app: &tauri::AppHandle<R>,
    db: &rusqlite::Connection,
    id: &str,
    initial: Option<&DraftRecord>,
    include_original: bool,
) -> Result<(UploadedDocument, Option<DraftRecord>, TransferReader), String> {
    crate::document_uploads::with_document_reference_lock(|| {
        let draft = ready_draft(db, id)?;
        if initial.map(|record| &record.source_url)
            != draft.as_ref().map(|record| &record.source_url)
        {
            return Err("Saved draft source changed during export".into());
        }
        if draft.is_some() {
            recover_derived_document_locked(app, db, id)?;
        }
        let committed =
            find_upload_by_id(db, id)?.ok_or("Exported document metadata is missing")?;
        let reader = open_transfer_reader(app, &committed, include_original, draft.is_some())?;
        Ok((committed, draft, reader))
    })
}

/// Select the oldest format that represents every selected payload.
fn export_version(documents: &[TransferDocument], no_audiobooks: bool) -> u32 {
    if documents
        .iter()
        .any(|d| d.translation.is_some() || d.original_size.is_some())
    {
        package::DRAFT_PACKAGE_VERSION
    } else if documents.iter().any(|d| d.outline.is_some()) {
        OUTLINE_PACKAGE_VERSION
    } else if no_audiobooks
        && documents
            .iter()
            .all(|d| d.source_kind == "html" && d.assets.is_empty())
    {
        1
    } else {
        IMAGE_PACKAGE_VERSION
    }
}

struct TransferReader {
    dir: PathBuf,
    source_kind: StoredSourceKind,
    path: PathBuf,
    source: File,
    assets: Vec<(String, String)>,
}

/// Pin the committed draft HTML and inventory its content-addressed assets under
/// the reference lock. Hashing and ZIP writing can then run while Library writes proceed.
fn open_transfer_reader<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document: &UploadedDocument,
    include_original: bool,
    is_draft: bool,
) -> Result<TransferReader, String> {
    let source_kind = StoredSourceKind::from_str(&document.source_kind)?;
    let dir = upload_dir(app, &document.id)?;
    // Readers upgraded in place can have a newer snapshot than source.html.
    let reader_path = dir.join("reader.html");
    let path = if include_original && reader_path.is_file() {
        reader_path
    } else {
        upload_source_path(app, &document.id, source_kind)?
    };
    let source = File::open(&path)
        .map_err(|err| format!("Failed to open uploaded document {}: {err}", path.display()))?;
    let mut assets = Vec::new();
    if is_draft || document.format == "epub" {
        assets.extend(stored_reader_asset_paths(&dir)?);
        assets.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    }
    Ok(TransferReader {
        dir,
        source_kind,
        path,
        source,
        assets,
    })
}

/// Hash the captured source and verify that each reopened draft image still
/// matches its content-addressed name. ZIP writing independently checks the
/// resulting digests if a file is replaced after this pass.
fn prepare_document(
    document: &UploadedDocument,
    payloads: &mut HashMap<String, PathBuf>,
    translation: Option<DraftRecord>,
    include_original: bool,
    captured: TransferReader,
    check: &dyn Fn() -> Result<(), String>,
) -> Result<TransferDocument, String> {
    let TransferReader {
        dir,
        source_kind,
        path,
        source,
        assets: captured_assets,
    } = captured;
    let mut reader = BufReader::new(source);
    let (source_sha256, source_bytes) = sha256_reader(&mut reader, check)?;
    let source_path = document_source_path(&document.id, source_kind.as_str());
    let mut assets = Vec::new();
    let mut outline = None;
    if document.format == "epub" {
        // Only outline-bearing books need a destination check. Hash the exact sidecar bytes we validate.
        let invalid_outline =
            |error: String| format!("Cannot export outline for {}: {error}", document.title);
        if let Some(bytes) =
            crate::document_uploads::read_outline_bytes(&dir).map_err(invalid_outline)?
        {
            if source_bytes > package::MAX_DOCUMENT_SOURCE_BYTES {
                return Err(invalid_outline(
                    "Document source exceeds the transfer limit".into(),
                ));
            }
            reader.rewind().map_err(|e| e.to_string())?;
            let mut html = String::new();
            reader
                .take(source_bytes + 1)
                .read_to_string(&mut html)
                .map_err(|e| invalid_outline(e.to_string()))?;
            if html.len() as u64 != source_bytes {
                return Err(invalid_outline(
                    "Document source changed during export".into(),
                ));
            }
            crate::document_uploads::validate_transfer_outline(
                &bytes,
                &crate::document_uploads::sanitize_html(&html),
            )
            .map_err(invalid_outline)?;
            let (sha256, bytes) = sha256_reader(&mut bytes.as_slice(), check)?;
            outline = Some(TransferOutline { bytes, sha256 });
            payloads.insert(
                document_outline_path(&document.id),
                dir.join(crate::document_uploads::OUTLINE_FILE_NAME),
            );
        }
    }
    for (file_name, stored_path) in captured_assets {
        check()?;
        let stored_path = PathBuf::from(stored_path);
        let mut reader = BufReader::new(File::open(&stored_path).map_err(|err| {
            format!(
                "Failed to open uploaded document reader image {}: {err}",
                stored_path.display()
            )
        })?);
        let (sha256, bytes) = sha256_reader(&mut reader, check)?;
        if translation.is_some()
            && !file_name
                .strip_prefix("image-")
                .and_then(|name| name.split_once('.'))
                .is_some_and(|(digest, _)| digest == sha256)
        {
            return Err("Saved draft image changed during export".into());
        }
        let path = document_asset_path(&document.id, &file_name);
        payloads.insert(path.clone(), stored_path);
        assets.push(TransferDocumentAsset {
            file_name,
            path,
            bytes,
            sha256,
        });
    }
    let mut original_size = None;
    if include_original {
        let original = dir.join(crate::document_uploads::original::FILE);
        match fs::symlink_metadata(&original) {
            Ok(meta) if meta.is_file() => {
                original_size = Some(meta.len());
                payloads.insert(package::document_original_path(&document.id), original);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {} // Legacy imports can have only the reader.
            _ => return Err("Cannot transfer the exact original file".into()),
        }
    }
    payloads.insert(source_path.clone(), path);
    Ok(TransferDocument {
        id: document.id.clone(),
        title: document.title.clone(),
        original_file_name: document.original_file_name.clone(),
        format: document.format.clone(),
        source_kind: source_kind.as_str().into(),
        imported_at_ms: u64::try_from(document.imported_at_ms)
            .map_err(|_| "Uploaded document timestamp is invalid".to_string())?,
        original_bytes: document.bytes,
        source_path,
        source_bytes,
        source_sha256,
        assets,
        outline,
        translation,
        original_size,
    })
}

/// Resolve the explicit document set before any source is opened or hashed.
/// Audiobook dependencies are added at this authority boundary so a stale or
/// manipulated WebView request cannot create an unusable transfer package.
fn resolve_document_selection(
    documents: &[UploadedDocument],
    document_ids: Option<&[String]>,
    required_document_ids: &HashSet<String>,
) -> Result<HashSet<String>, String> {
    let available: HashSet<_> = documents
        .iter()
        .map(|document| document.id.clone())
        .collect();
    let mut selected = match document_ids {
        None => available.clone(),
        Some(ids) => {
            let selected: HashSet<_> = ids.iter().cloned().collect();
            if selected.len() > MAX_DOCUMENTS {
                return Err(format!(
                    "No more than {MAX_DOCUMENTS} documents can be transferred"
                ));
            }
            if selected.iter().any(|id| !available.contains(id)) {
                return Err("One or more selected documents are no longer available".into());
            }
            selected
        }
    };
    for id in required_document_ids {
        if !available.contains(id) {
            return Err("A selected audiobook references a missing uploaded document".into());
        }
        selected.insert(id.clone());
    }
    Ok(selected)
}

/// Retain only selected document placements and the folder ancestors needed to
/// reproduce them. Unrelated empty folder names must not leak into a subset.
fn select_organization(
    organization: crate::document_uploads::UploadedLibraryOrganization,
    selected_document_ids: &HashSet<String>,
) -> TransferOrganization {
    let parent_by_id: HashMap<_, _> = organization
        .folders
        .iter()
        .map(|folder| (folder.id.as_str(), folder.parent_id.as_deref()))
        .collect();
    let selected_locations = organization
        .document_locations
        .into_iter()
        .filter(|location| selected_document_ids.contains(&location.document_id))
        .collect::<Vec<_>>();
    let mut selected_folder_ids = HashSet::new();
    for location in &selected_locations {
        let mut next = location.folder_id.as_deref();
        while let Some(folder_id) = next {
            if !selected_folder_ids.insert(folder_id.to_string()) {
                break;
            }
            next = parent_by_id.get(folder_id).copied().flatten();
        }
    }

    TransferOrganization {
        folders: organization
            .folders
            .into_iter()
            .filter(|folder| selected_folder_ids.contains(&folder.id))
            .map(|folder| TransferFolder {
                id: folder.id,
                parent_id: folder.parent_id,
                name: folder.name,
                depth: folder.depth,
                sort_order: folder.sort_order,
            })
            .collect(),
        document_locations: selected_locations
            .into_iter()
            .map(|location| TransferDocumentLocation {
                document_id: location.document_id,
                folder_id: location.folder_id,
                sort_order: location.sort_order,
            })
            .collect(),
    }
}

/// Deduplicate UI selections and apply the package limit before touching large
/// audiobook payloads; IDs that disappeared since the dialog opened are simply
/// absent from the authoritative native registry.
fn validate_audiobook_selection(audiobook_ids: &[String]) -> Result<HashSet<&str>, String> {
    let selected: HashSet<_> = audiobook_ids.iter().map(String::as_str).collect();
    if selected.len() > MAX_AUDIOBOOKS {
        return Err(format!(
            "No more than {MAX_AUDIOBOOKS} saved audiobooks can be transferred"
        ));
    }
    Ok(selected)
}

/// Compare IDs, not counts: duplicate catalogue entries cannot hide a missing selection.
fn validate_audiobook_matches<'a>(
    requested: &HashSet<&str>,
    matched: impl IntoIterator<Item = &'a str>,
) -> LibraryTransferResult<()> {
    if &matched.into_iter().collect::<HashSet<_>>() != requested {
        return Err(LibraryTransferError::with_code(
            "audiobook-selection-changed",
            "One or more selected audiobooks are no longer available",
        ));
    }
    Ok(())
}

/// Existing readers keep their local state. A verified original can complete a prior reader-only import.
fn restore_document<R: Runtime, T: Read + Seek>(
    app: &tauri::AppHandle<R>,
    archive: &mut ZipArchive<T>,
    document: &TransferDocument,
    existing_ids: &HashSet<String>,
) -> Result<bool, String> {
    let original = document
        .original_size
        .map(|size| {
            read_payload(
                archive,
                &package::document_original_path(&document.id),
                size,
                &document.id,
            )
        })
        .transpose()?;
    if document.translation.is_none() && existing_ids.contains(&document.id) {
        if let Some(bytes) = original {
            // A previous reader-only transfer can lack the exact original.
            // The payload just verified against the existing content-derived ID.
            crate::document_uploads::with_document_reference_lock(|| {
                let dir = upload_dir(app, &document.id)?;
                let path = dir.join(crate::document_uploads::original::FILE);
                if fs::symlink_metadata(&path)
                    .is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
                {
                    let file = File::open(&path).map_err(|e| e.to_string())?;
                    if sha256_reader(
                        &mut BufReader::new(file).take(bytes.len() as u64 + 1),
                        &|| Ok(()),
                    )?
                    .0 == document.id
                    {
                        return Ok(());
                    }
                }
                crate::document_uploads::original::store(&dir, &bytes)
            })?;
        }
        return Ok(false);
    }
    let source = read_document_source(archive, document)?;
    let assets = document
        .assets
        .iter()
        .map(|asset| {
            Ok(ParsedDocumentAsset {
                file_name: asset.file_name.clone(),
                bytes: read_document_asset(archive, asset)?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    match StoredSourceKind::from_str(&document.source_kind)? {
        StoredSourceKind::Html => {
            let source_html = String::from_utf8(source).map_err(|_| {
                format!(
                    "Library-transfer document is not UTF-8: {}",
                    document.source_path
                )
            })?;
            if let Some(draft) = &document.translation {
                return draft.restore(
                    app,
                    &document.id,
                    &document.title,
                    source_html,
                    &assets,
                    document.imported_at_ms,
                );
            }
            restore_transferred_document(
                app,
                document.id.clone(),
                source_html,
                document.title.clone(),
                document.original_file_name.clone(),
                document.format.clone(),
                document.imported_at_ms as u128,
                document.original_bytes,
                assets,
                document
                    .outline
                    .as_ref()
                    .map(|o| {
                        read_payload(
                            archive,
                            &document_outline_path(&document.id),
                            o.bytes,
                            &o.sha256,
                        )
                    })
                    .transpose()?,
                original.as_deref(),
            )
        }
        StoredSourceKind::Pdf => restore_transferred_pdf(
            app,
            document.id.clone(),
            document.title.clone(),
            document.original_file_name.clone(),
            source,
            document.imported_at_ms as u128,
            document.original_bytes,
        ),
    }?;
    Ok(true)
}

/// Import documents independently so one damaged payload does not discard valid
/// siblings. Organization is applied only to ids newly created by this import.
/// Restore commits each payload independently. Keep folder placement best-effort
/// so a folder error cannot hide already committed documents or block audiobooks.
fn restore_manifest<T: Read + std::io::Seek>(
    app: &tauri::AppHandle,
    archive: &mut ZipArchive<T>,
    manifest: TransferManifest,
    operation: ProgressOperation,
    forwarder: &mut TransferProgressForwarder<'_>,
) -> LibraryTransferResult<LibraryTransferImportResult> {
    let existing_ids: HashSet<String> = list_uploads(app)?
        .into_iter()
        .map(|document| document.id)
        .collect();
    ensure_restore_space(app, &manifest, &existing_ids)?;
    let mut imported_ids = Vec::new();
    let mut skipped = 0;
    let mut failures = Vec::new();

    let document_total = manifest.documents.len();
    if document_total > 0 {
        report_transfer_progress(
            app,
            operation,
            ProgressPhase::ImportingDocuments,
            None,
            Some((0, document_total)),
            None,
            forwarder,
        );
    }
    // Packages may list a draft before its source. Restore sources first so
    // the foreign key is populated even on a recipient with an empty Library.
    let mut documents: Vec<_> = manifest.documents.iter().collect();
    documents.sort_by_key(|d| d.translation.is_some());
    for (index, document) in documents.into_iter().enumerate() {
        report_transfer_progress(
            app,
            operation,
            ProgressPhase::ImportingDocuments,
            None,
            Some((index, document_total)),
            Some(document.title.clone()),
            forwarder,
        );
        match restore_document(app, archive, document, &existing_ids) {
            Ok(true) => imported_ids.push(document.id.clone()),
            Ok(false) => skipped += 1,
            Err(error) => failures.push(LibraryTransferFailure {
                item: document.title.clone(),
                error,
            }),
        }
        report_transfer_progress(
            app,
            operation,
            ProgressPhase::ImportingDocuments,
            None,
            Some((index + 1, document_total)),
            None,
            forwarder,
        );
    }

    let document_failures = failures.len();
    let (folders_created, organization_failures) =
        merge_organization(app, &manifest.organization, &imported_ids);
    let organization_failure_count = organization_failures.len();
    failures.extend(organization_failures);
    let mut audiobooks_imported = Vec::new();
    let mut audiobooks_skipped = 0;
    let mut audiobooks_failed = 0;
    let audiobook_total = manifest.audiobooks.len();
    if audiobook_total > 0 {
        report_transfer_progress(
            app,
            operation,
            ProgressPhase::RestoringAudiobooks,
            None,
            Some((0, audiobook_total)),
            None,
            forwarder,
        );
    }
    for (index, audiobook) in manifest.audiobooks.iter().enumerate() {
        report_transfer_progress(
            app,
            operation,
            ProgressPhase::RestoringAudiobooks,
            None,
            Some((index, audiobook_total)),
            Some(audiobook.title.clone()),
            forwarder,
        );
        match restore_audiobook(app, archive, audiobook) {
            Ok(Some(record)) => audiobooks_imported.push(record),
            Ok(None) => audiobooks_skipped += 1,
            Err(error) => {
                audiobooks_failed += 1;
                failures.push(LibraryTransferFailure {
                    item: audiobook.title.clone(),
                    error,
                });
            }
        }
        report_transfer_progress(
            app,
            operation,
            ProgressPhase::RestoringAudiobooks,
            None,
            Some((index + 1, audiobook_total)),
            None,
            forwarder,
        );
    }
    Ok(LibraryTransferImportResult {
        selected: manifest.documents.len(),
        imported: imported_ids.len(),
        skipped,
        failed: document_failures,
        folders_created,
        organization_failures: organization_failure_count,
        audiobooks_selected: manifest.audiobooks.len(),
        audiobooks_imported: audiobooks_imported.len(),
        audiobooks_skipped,
        audiobooks_failed,
        imported_audiobooks: audiobooks_imported,
        failures,
    })
}

/// Restore one audiobook through a same-filesystem staging directory, then ask
/// the native registry to validate identity, manifest totals, and every chunk
/// before atomically promoting it into the live audiobook directory.
/// Hold the destination's writer lease through restore so imports cannot race a confirmed restart or active save.
fn restore_audiobook<T: Read + std::io::Seek>(
    app: &tauri::AppHandle,
    archive: &mut ZipArchive<T>,
    audiobook: &TransferAudiobook,
) -> Result<Option<crate::native_tts::NativeSavedAudiobookRecord>, String> {
    let root = crate::native_tts::audiobooks_dir(app)?;
    fs::create_dir_all(&root)
        .map_err(|err| format!("Failed to create native audiobook directory: {err}"))?;
    let destination = root.join(&audiobook.storage_key);
    let _book_lease = lock_audiobook_directory(&destination)?;
    if destination.is_dir() {
        crate::native_tts::validate_transferred_audiobook(&destination, &audiobook.id)?;
        return Ok(None);
    }

    let staging_root = root.join(format!(".transfer-{}-{}", audiobook.storage_key, now_ms()?));
    let staging_audio = staging_root.join(&audiobook.storage_key);
    let staging_source = staging_root.join("source");
    let result = (|| {
        fs::create_dir_all(staging_audio.join("chunks"))
            .map_err(|err| format!("Failed to stage transferred audiobook: {err}"))?;
        for file in &audiobook.files {
            let target = if let Some(name) = file.relative_path.strip_prefix("source/") {
                fs::create_dir_all(&staging_source)
                    .map_err(|err| format!("Failed to stage imported source: {err}"))?;
                staging_source.join(name)
            } else {
                staging_audio.join(&file.relative_path)
            };
            let mut writer = BufWriter::new(
                File::create(&target)
                    .map_err(|err| format!("Failed to create staged audiobook payload: {err}"))?,
            );
            copy_audiobook_file(archive, file, &mut writer)?;
            writer
                .flush()
                .map_err(|err| format!("Failed to finish staged audiobook payload: {err}"))?;
        }

        let record =
            crate::native_tts::validate_transferred_audiobook(&staging_audio, &audiobook.id)?;
        validate_transferred_audiobook_document(app, &record, &staging_source)?;
        let installed_source = restore_imported_audiobook_source(app, &record, &staging_source)?;
        if let Err(err) = fs::rename(&staging_audio, &destination) {
            if let Some(path) = installed_source {
                let _ = fs::remove_dir_all(path);
            }
            return Err(format!("Failed to install transferred audiobook: {err}"));
        }
        Ok(record)
    })();
    let _ = fs::remove_dir_all(&staging_root);
    result.map(Some)
}

/// Ensure a transferred audiobook can only reopen an app-owned document.
/// Imported bundle sources must travel beside the audio, generic uploads must
/// already have been restored, and bundled documents stay below `/documents/`.
fn validate_transferred_audiobook_document(
    app: &tauri::AppHandle,
    record: &crate::native_tts::NativeSavedAudiobookRecord,
    staging_source: &Path,
) -> Result<(), String> {
    if crate::native_tts::imported_upload_id_from_document_url(&record.document_url).is_ok() {
        return staging_source
            .join("source.html")
            .is_file()
            .then_some(())
            .ok_or_else(|| "Transferred imported audiobook is missing its source document".into());
    }
    if let Ok(upload_id) = upload_id_from_url(&record.document_url) {
        let canonical_url = format!("/uploads/{upload_id}.html");
        if record.document_url == canonical_url
            && upload_dir(app, &upload_id)?.join("source.html").is_file()
        {
            return Ok(());
        }
        return Err("Transferred audiobook references a missing uploaded document".into());
    }
    if is_bundled_document_url(&record.document_url) {
        return Ok(());
    }
    Err("Transferred audiobook document URL is not app-owned".into())
}

/// Decode the relative bundled path before checking components so encoded dot
/// segments cannot escape `/documents/` when the WebView resolves the URL.
fn is_bundled_document_url(document_url: &str) -> bool {
    let Some(encoded_path) = document_url.strip_prefix("/documents/") else {
        return false;
    };
    if encoded_path.is_empty()
        || document_url.contains(['?', '#', '\\'])
        || document_url.chars().any(char::is_control)
    {
        return false;
    }
    let Ok(decoded_path) = percent_decode_str(encoded_path).decode_utf8() else {
        return false;
    };
    decoded_path.ends_with(".html")
        && !decoded_path.contains('\\')
        && !decoded_path.chars().any(char::is_control)
        && Path::new(decoded_path.as_ref())
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
}

/// Imported audiobook bundles own their reading HTML outside the audio cache.
/// Re-sanitize it at this trust boundary and never overwrite an existing upload.
fn restore_imported_audiobook_source(
    app: &tauri::AppHandle,
    record: &crate::native_tts::NativeSavedAudiobookRecord,
    staging_source: &Path,
) -> Result<Option<PathBuf>, String> {
    let Ok(upload_id) =
        crate::native_tts::imported_upload_id_from_document_url(&record.document_url)
    else {
        return Ok(None);
    };
    let source_path = staging_source.join("source.html");
    if !source_path.is_file() {
        return Err("Transferred imported audiobook is missing its source document".into());
    }
    let source_html = fs::read_to_string(&source_path)
        .map_err(|err| format!("Failed to read transferred audiobook source: {err}"))?;
    fs::write(
        &source_path,
        crate::document_uploads::sanitize_html(&source_html),
    )
    .map_err(|err| format!("Failed to sanitize transferred audiobook source: {err}"))?;

    let destination = crate::native_tts::imported_upload_dir(app, &upload_id)?;
    if destination.exists() {
        return Ok(None);
    }
    let parent = destination
        .parent()
        .ok_or_else(|| "Imported audiobook destination is invalid".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|err| format!("Failed to create imported audiobook directory: {err}"))?;
    fs::rename(staging_source, &destination)
        .map_err(|err| format!("Failed to install imported audiobook source: {err}"))?;
    Ok(Some(destination))
}

/// Reuse same-name target siblings and move only newly imported documents,
/// so re-importing a package cannot reorganize existing copies.
fn merge_organization<R: Runtime>(
    app: &tauri::AppHandle<R>,
    source: &TransferOrganization,
    imported_ids: &[String],
) -> (usize, Vec<LibraryTransferFailure>) {
    if source.folders.is_empty() && source.document_locations.is_empty() {
        return (0, Vec::new());
    }
    let imported: HashSet<&str> = imported_ids.iter().map(String::as_str).collect();
    let mut target_folders = match list_organization(app) {
        Ok(organization) => organization.folders,
        Err(error) => {
            return (
                0,
                vec![LibraryTransferFailure {
                    item: "Library organization".into(),
                    error,
                }],
            );
        }
    };
    let mut source_to_target: HashMap<String, String> = HashMap::new();
    let mut folders: Vec<_> = source.folders.iter().collect();
    folders.sort_by_key(|folder| (folder.depth, folder.sort_order));
    let mut created = 0;
    let mut failures = Vec::new();

    for folder in folders {
        let target_parent = match folder.parent_id.as_deref() {
            Some(parent_id) => match source_to_target.get(parent_id) {
                Some(mapped) => Some(mapped.clone()),
                None => {
                    failures.push(LibraryTransferFailure {
                        item: folder.name.clone(),
                        error: "Parent folder could not be restored".into(),
                    });
                    continue;
                }
            },
            None => None,
        };
        let matching =
            matching_target_folder(&target_folders, target_parent.as_deref(), &folder.name);
        let target_id = if let Some(existing) = matching {
            existing.id.clone()
        } else {
            match create_folder(
                app,
                UploadedLibraryCreateFolderRequest {
                    parent_id: target_parent.clone(),
                    name: folder.name.clone(),
                },
            ) {
                Ok(new_folder) => {
                    let id = new_folder.id.clone();
                    target_folders.push(new_folder);
                    created += 1;
                    id
                }
                Err(error) => {
                    failures.push(LibraryTransferFailure {
                        item: folder.name.clone(),
                        error,
                    });
                    continue;
                }
            }
        };
        source_to_target.insert(folder.id.clone(), target_id);
    }

    let mut locations: Vec<_> = source
        .document_locations
        .iter()
        .filter(|location| imported.contains(location.document_id.as_str()))
        .collect();
    locations.sort_by_key(|location| location.sort_order);
    let mut groups: BTreeMap<Option<String>, Vec<String>> = BTreeMap::new();
    let mut placed = HashSet::new();
    for location in locations {
        let folder_id = location
            .folder_id
            .as_deref()
            .and_then(|id| source_to_target.get(id))
            .cloned();
        groups
            .entry(folder_id)
            .or_default()
            .push(location.document_id.clone());
        placed.insert(location.document_id.as_str());
    }
    for document_id in imported_ids {
        if !placed.contains(document_id.as_str()) {
            groups.entry(None).or_default().push(document_id.clone());
        }
    }

    for (folder_id, document_ids) in groups {
        if let Err(error) = move_items(
            app,
            UploadedLibraryMoveItemsRequest {
                folder_ids: Vec::new(),
                document_ids,
                folder_id,
            },
        ) {
            failures.push(LibraryTransferFailure {
                item: "Library organization".into(),
                error,
            });
        }
    }
    (created, failures)
}

/// Match only siblings under the mapped parent; identical names in separate
/// branches are intentionally distinct folders.
fn matching_target_folder<'a>(
    folders: &'a [UploadedLibraryFolder],
    parent_id: Option<&str>,
    name: &str,
) -> Option<&'a UploadedLibraryFolder> {
    let normalized_name = name.to_lowercase();
    folders.iter().find(|folder| {
        folder.parent_id.as_deref() == parent_id && folder.name.to_lowercase() == normalized_name
    })
}

/// Prepare the two roots that can contain imported library data. Unix modes are
/// enforced on every startup so older installations are repaired in place;
/// prior-process transfer files are unusable because session secrets are not
/// persisted, so they can be removed immediately.
pub(crate) fn initialize_storage<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<(), String> {
    let data = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("Failed to resolve app data directory: {err}"))?;
    create_private_directory(&data)?;
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|err| format!("Failed to resolve app cache directory: {err}"))?;
    create_private_directory(&cache)?;
    cleanup_orphaned_transfer_files(&cache);
    Ok(())
}

/// Create a random, owner-only staging file with an atomic exclusive open.
/// Random names avoid disclosure and `create_new` prevents races with an
/// attacker-controlled path even when a platform cache parent is shared.
pub(crate) fn create_transfer_temp<R: Runtime>(
    app: &tauri::AppHandle<R>,
    operation: &str,
) -> Result<TransferTempFile, String> {
    create_transfer_temp_in(&transfer_cache_dir(app)?, operation)
}

/// Retry the practically impossible random-name collision without weakening the
/// exclusive-create guarantee or falling back to a predictable file name.
fn create_transfer_temp_in(cache: &Path, operation: &str) -> Result<TransferTempFile, String> {
    for _ in 0..16 {
        let mut random = [0u8; 16];
        getrandom::fill(&mut random)
            .map_err(|err| format!("Failed to create a secure transfer file name: {err}"))?;
        let mut id = String::with_capacity(random.len() * 2);
        for byte in random {
            use std::fmt::Write as _;
            write!(id, "{byte:02x}").expect("writing to String cannot fail");
        }
        let path = cache.join(format!("library-transfer-{operation}-{id}.tmp"));
        let mut options = StdOpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(file) => {
                return Ok(TransferTempFile {
                    path,
                    file: Some(file),
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "Failed to create temporary library package {}: {error}",
                    path.display()
                ));
            }
        }
    }
    Err("Failed to allocate a unique temporary library package".into())
}

pub(crate) fn transfer_cache_dir<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<PathBuf, String> {
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|err| format!("Failed to resolve app cache directory: {err}"))?;
    create_private_directory(&cache)?;
    cleanup_stale_transfer_files(&cache);
    Ok(cache)
}

/// App-owned roots are the local-user confidentiality boundary for document,
/// audiobook, and transfer data. Mobile sandboxes and Windows ACLs remain
/// platform-owned; Unix needs an explicit owner-only mode.
fn create_private_directory(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|err| {
        format!(
            "Failed to create private app directory {}: {err}",
            path.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|err| {
            format!(
                "Failed to protect private app directory {}: {err}",
                path.display()
            )
        })?;
    }
    Ok(())
}

/// Remove transfer packages left by a previous process without touching other
/// cached app data. No active session exists during startup.
pub(crate) fn cleanup_orphaned_transfer_files(cache: &Path) {
    let Ok(entries) = fs::read_dir(cache) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(is_transfer_temp_entry)
        {
            remove_transfer_temp_entry(&path);
        }
    }
}

/// Best-effort cleanup bounds disk use after crashes without delaying or
/// failing a new transfer when cache metadata cannot be read or removed.
fn cleanup_stale_transfer_files(cache: &Path) {
    let Ok(entries) = fs::read_dir(cache) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(age) = entry
            .metadata()
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| modified.elapsed().ok())
        else {
            continue;
        };
        if is_stale_transfer_file(name, age) {
            remove_transfer_temp_entry(&entry.path());
        }
    }
}

fn is_stale_transfer_file(name: &str, age: Duration) -> bool {
    is_transfer_temp_entry(name) && age >= STALE_TRANSFER_FILE_AGE
}

fn is_transfer_temp_entry(name: &str) -> bool {
    is_transfer_file(name) || name.starts_with(IOS_EXPORT_DIRECTORY_PREFIX)
}

/// iOS needs a private directory to give the staged archive a friendly name.
/// Only its dedicated prefix allows recursive cleanup in the app-owned cache.
fn remove_transfer_temp_entry(path: &Path) {
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(IOS_EXPORT_DIRECTORY_PREFIX))
        && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
    {
        let _ = fs::remove_dir_all(path);
    } else {
        let _ = fs::remove_file(path);
    }
}

fn is_transfer_file(name: &str) -> bool {
    name.starts_with("library-transfer-") && (name.ends_with(".tmp") || name.ends_with(".part"))
}

/// Reject a transfer before it starts writing when the target filesystem cannot
/// hold the payload plus a small reserve for metadata and concurrent app writes.
pub(crate) fn ensure_available_space(path: &Path, payload_bytes: u64) -> LibraryTransferResult<()> {
    if payload_bytes == 0 {
        return Ok(());
    }
    let required = required_space_bytes(payload_bytes)?;
    let available = fs4::available_space(path).map_err(|err| {
        format!(
            "Failed to inspect available storage at {}: {err}",
            path.display()
        )
    })?;
    if available < required {
        return Err(LibraryTransferError::insufficient_space(
            required, available,
        ));
    }
    Ok(())
}

fn required_space_bytes(payload_bytes: u64) -> Result<u64, String> {
    payload_bytes
        .checked_add(STORAGE_RESERVE_BYTES)
        .ok_or_else(|| "Library transfer storage estimate is too large".to_string())
}

/// Source text needs index space on restore. Images and outlines each occupy one file.
fn document_storage_bytes(document: &TransferDocument, source_copies: u64) -> Result<u64, String> {
    let overflow = || "Library transfer storage estimate is too large".to_string();
    let mut total = document
        .source_bytes
        .checked_mul(source_copies)
        .ok_or_else(overflow)?;
    for size in document
        .assets
        .iter()
        .map(|a| a.bytes)
        .chain(document.outline.iter().map(|o| o.bytes))
        .chain(document.original_size)
    {
        total = total.checked_add(size).ok_or_else(overflow)?;
    }
    Ok(total)
}

fn manifest_payload_bytes(manifest: &TransferManifest) -> Result<u64, String> {
    let mut bytes = 0u64;
    for document in &manifest.documents {
        bytes = bytes
            .checked_add(document_storage_bytes(document, 1)?)
            .ok_or_else(|| "Library transfer storage estimate is too large".to_string())?;
    }
    for audiobook in &manifest.audiobooks {
        for file in &audiobook.files {
            bytes = bytes
                .checked_add(file.bytes)
                .ok_or_else(|| "Library transfer storage estimate is too large".to_string())?;
        }
    }
    Ok(bytes)
}

/// Estimate only data absent from the target. Document source bytes are tripled
/// to cover source HTML, SQLite section text, and its FTS index; audiobook files
/// already carry their final uncompressed sizes in the manifest.
fn ensure_restore_space(
    app: &tauri::AppHandle,
    manifest: &TransferManifest,
    existing_document_ids: &HashSet<String>,
) -> LibraryTransferResult<()> {
    let mut required = 0u64;
    for document in &manifest.documents {
        let document_bytes = if existing_document_ids.contains(&document.id) {
            // Duplicate sources may need an original; a legacy draft can be
            // missing its image files. Existing reader text needs no new space.
            if document.translation.is_some() {
                document_storage_bytes(document, 0)?
            } else {
                document.original_size.unwrap_or(0)
            }
        } else {
            document_storage_bytes(document, DOCUMENT_STORAGE_MULTIPLIER)?
        };
        required = required
            .checked_add(document_bytes)
            .ok_or_else(|| "Library transfer storage estimate is too large".to_string())?;
    }

    if !manifest.audiobooks.is_empty() {
        let audiobook_root = crate::native_tts::audiobooks_dir(app)?;
        for audiobook in &manifest.audiobooks {
            if audiobook_root.join(&audiobook.storage_key).is_dir() {
                continue;
            }
            for file in &audiobook.files {
                required = required
                    .checked_add(file.bytes)
                    .ok_or_else(|| "Library transfer storage estimate is too large".to_string())?;
            }
        }
    }

    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("Failed to resolve app data directory: {err}"))?;
    create_private_directory(&app_data)?;
    ensure_available_space(&app_data, required)
}

/// Commit local paths by rename. Android's create-document picker returns a new
/// provider document, so its URI must be written through the granted handle.
pub(crate) fn copy_temp_to_destination<R: Runtime>(
    app: &tauri::AppHandle<R>,
    temp_path: &Path,
    destination: FilePath,
) -> Result<(), String> {
    let mut input = BufReader::new(
        File::open(temp_path)
            .map_err(|error| format!("Failed to open temporary package: {error}"))?,
    );
    #[cfg(not(target_os = "ios"))]
    {
        // A file URL is also a local destination. Content URIs cannot be renamed this way.
        if let Ok(path) = destination.clone().into_path() {
            return replace_export_file(&mut input, &path);
        }
    }
    let copy_result = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        let output = app
            .fs()
            .open(destination.clone(), options)
            .map_err(|err| format!("Failed to open selected library export destination: {err}"))?;
        let mut output = BufWriter::new(output);
        std::io::copy(&mut input, &mut output)
            .map_err(|err| format!("Failed to write selected library export: {err}"))?;
        output
            .flush()
            .map_err(|err| format!("Failed to finish selected library export: {err}"))
    })();
    release_picker_access(app, destination);
    copy_result
}

/// Stage in the destination directory so a failed write leaves the old backup
/// intact and the final rename stays on the same filesystem.
#[cfg(any(not(target_os = "ios"), test))]
fn replace_export_file(input: &mut impl Read, destination: &Path) -> Result<(), String> {
    let directory = destination
        .parent()
        .ok_or("Invalid library export destination")?;
    let mut staged = tempfile::Builder::new()
        .prefix(".papercut-export-")
        .tempfile_in(directory)
        .map_err(|error| format!("Failed to stage library export: {error}"))?;
    std::io::copy(input, staged.as_file_mut())
        .map_err(|error| format!("Failed to write selected library export: {error}"))?;
    staged
        .as_file()
        .sync_all()
        .map_err(|error| format!("Failed to finish selected library export: {error}"))?;
    staged
        .persist(destination)
        .map_err(|error| format!("Failed to replace selected library export: {}", error.error))?;
    Ok(())
}

/// Stage a picker-owned source into app cache because ZIP needs seekable input
/// while Android and iOS pickers may return provider-backed handles.
fn copy_source_to_temp<R: Runtime>(
    app: &tauri::AppHandle<R>,
    source: FilePath,
    temp_file: &mut File,
    temp_path: &Path,
) -> LibraryTransferResult<()> {
    let scoped_path = source.clone();
    let copy_result: LibraryTransferResult<()> = (|| {
        let mut options = OpenOptions::new();
        options.read(true);
        let input = app.fs().open(source, options).map_err(|err| {
            LibraryTransferError::with_code(
                "unreadable-transfer-file",
                format!("Failed to open selected library package: {err}"),
            )
        })?;
        if let Ok(source_bytes) = input.metadata().map(|metadata| metadata.len()) {
            if source_bytes > MAX_PACKAGE_BYTES {
                return Err("Selected library package is larger than the supported size".into());
            }
            if source_bytes > 0 {
                ensure_available_space(
                    temp_path.parent().ok_or_else(|| {
                        "Temporary library package path has no parent".to_string()
                    })?,
                    source_bytes,
                )?;
            }
        }
        let mut input = BufReader::new(input).take(MAX_PACKAGE_BYTES + 1);
        temp_file.set_len(0).map_err(|err| {
            format!(
                "Failed to reset temporary library package {}: {err}",
                temp_path.display()
            )
        })?;
        temp_file.rewind().map_err(|err| {
            format!(
                "Failed to seek temporary library package {}: {err}",
                temp_path.display()
            )
        })?;
        let mut output = BufWriter::new(temp_file);
        let copied = std::io::copy(&mut input, &mut output)
            .map_err(|err| format!("Failed to read selected library package: {err}"))?;
        output
            .flush()
            .map_err(|err| format!("Failed to stage selected library package: {err}"))?;
        if copied > MAX_PACKAGE_BYTES {
            return Err("Selected library package is larger than the supported size".into());
        }
        Ok(())
    })();
    release_picker_access(app, scoped_path);
    copy_result
}

/// Tauri starts iOS security-scoped access when a picker URL is opened; release
/// it after staging so repeated transfers do not exhaust the process allowance.
/// Cleanup cannot undo a completed copy. Keep its outcome separate and omit the private URL from logs.
#[cfg(target_os = "ios")]
fn release_picker_access<R: Runtime>(app: &tauri::AppHandle<R>, path: FilePath) {
    if app
        .fs()
        .stop_accessing_security_scoped_resource(path)
        .is_err()
    {
        log::warn!("Could not release access to a selected library transfer file");
    }
}

#[cfg(not(target_os = "ios"))]
fn release_picker_access<R: Runtime>(_app: &tauri::AppHandle<R>, _path: FilePath) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_export_copy_preserves_the_existing_backup() {
        struct FailedRead;
        impl Read for FailedRead {
            fn read(&mut self, _buffer: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("read interrupted"))
            }
        }
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("backup.papercut-library");
        fs::write(&destination, b"previous backup").unwrap();
        let mut partial = b"incomplete replacement".as_slice().chain(FailedRead);
        assert!(replace_export_file(&mut partial, &destination).is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"previous backup");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
        replace_export_file(&mut b"new backup".as_slice(), &destination).unwrap();
        assert_eq!(fs::read(destination).unwrap(), b"new backup");
    }

    #[test]
    fn unreadable_folder_metadata_returns_an_organization_issue() {
        let directory = tempfile::tempdir().unwrap();
        let app = test_support::library(directory.path());
        let db = open_document_uploads_db(app.handle()).unwrap();
        db.execute_batch(
            "INSERT INTO uploaded_folders VALUES ('damaged', NULL, X'4142', 0, 0, 1, 1);",
        )
        .unwrap();
        assert!(list_uploads(app.handle()).is_ok());
        let source = TransferOrganization {
            folders: vec![TransferFolder {
                id: "folder".into(),
                parent_id: None,
                name: "Books".into(),
                depth: 0,
                sort_order: 0,
            }],
            ..TransferOrganization::default()
        };
        let (created, failures) = merge_organization(app.handle(), &source, &[]);
        assert_eq!(created, 0);
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].item, "Library organization");
        let (_, failures) = merge_organization(app.handle(), &TransferOrganization::default(), &[]);
        assert!(failures.is_empty());
    }

    #[test]
    fn stale_audiobook_selection_cannot_be_exported_partially() {
        let requested = HashSet::from(["one", "two"]);
        let error = validate_audiobook_matches(&requested, ["one", "one"]).unwrap_err();
        assert_eq!(error.code, "audiobook-selection-changed");
        assert!(validate_audiobook_matches(&requested, ["two", "one"]).is_ok());
    }

    #[test]
    fn progress_names_stay_compatible_with_existing_peers() {
        assert_eq!(
            serde_json::to_value(ProgressPhase::ImportingDocuments).unwrap(),
            "importingDocuments"
        );
        let progress: LibraryTransferProgress = serde_json::from_value(serde_json::json!({
            "operation": "receive",
            "phase": "aFuturePhase",
        }))
        .unwrap();
        assert_eq!(progress.operation, ProgressOperation::Receive);
        assert_eq!(progress.phase, ProgressPhase::Unknown);
    }

    #[test]
    fn folder_matching_is_case_insensitive_and_scoped_to_the_parent() {
        let folders = vec![
            test_folder("root", None, "Politics"),
            test_folder("nested", Some("root"), "History"),
            test_folder("other", None, "History"),
        ];

        assert_eq!(
            matching_target_folder(&folders, Some("root"), "HISTORY")
                .map(|folder| folder.id.as_str()),
            Some("nested")
        );
        assert_eq!(
            matching_target_folder(&folders, None, "history").map(|folder| folder.id.as_str()),
            Some("other")
        );
    }

    #[test]
    fn storage_estimate_keeps_headroom_and_rejects_overflow() {
        assert_eq!(
            required_space_bytes(1024).unwrap(),
            STORAGE_RESERVE_BYTES + 1024
        );
        assert!(required_space_bytes(u64::MAX).is_err());
    }

    #[test]
    fn insufficient_space_error_keeps_retry_and_ipc_details_structured() {
        let error = LibraryTransferError::insufficient_space(100, 50);
        let payload = serde_json::to_value(&error).unwrap();

        assert!(error.is_retryable());
        assert_eq!(payload["code"], INSUFFICIENT_SPACE_CODE);
        assert_eq!(payload["requiredBytes"], 100);
        assert_eq!(payload["availableBytes"], 50);
        assert!(!LibraryTransferError::message("invalid package").is_retryable());
    }

    #[test]
    fn bundled_document_urls_stay_below_the_documents_root() {
        assert!(is_bundled_document_url(
            "/documents/Sample%20Collection/Article.html"
        ));
        assert!(!is_bundled_document_url("data:text/html,<script></script>"));
        assert!(!is_bundled_document_url("/documents/%2e%2e/index.html"));
        assert!(!is_bundled_document_url("/documents/..\\index.html"));
    }

    #[test]
    fn stale_cleanup_only_targets_transfer_temporaries() {
        let stale = STALE_TRANSFER_FILE_AGE;
        assert!(is_stale_transfer_file(
            "library-transfer-export-1-2.tmp",
            stale
        ));
        assert!(is_stale_transfer_file(
            "library-transfer-lan-receive-session.part",
            stale
        ));
        assert!(!is_stale_transfer_file("other-cache.tmp", stale));
        assert!(!is_stale_transfer_file(
            "library-transfer-active.tmp",
            stale - Duration::from_secs(1)
        ));
    }

    #[test]
    fn transfer_storage_is_private_and_cleans_only_transfer_files() {
        let root = std::env::temp_dir().join(format!(
            "papercut-transfer-security-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        create_private_directory(&root).unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&root).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }

        let temp_path = {
            let temp = create_transfer_temp_in(&root, "test").unwrap();
            let path = temp.path().to_path_buf();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(
                    fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                    0o600
                );
            }
            path
        };
        assert!(!temp_path.exists());

        let orphan = root.join("library-transfer-orphan.part");
        let unrelated = root.join("thumbnail.tmp");
        fs::write(&orphan, b"partial").unwrap();
        fs::write(&unrelated, b"keep").unwrap();
        cleanup_orphaned_transfer_files(&root);
        assert!(!orphan.exists());
        assert!(unrelated.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn audiobook_selection_deduplicates_ids_and_enforces_the_package_limit() {
        let ids = ["one".into(), "one".into(), "two".into()];
        let selected = validate_audiobook_selection(&ids).expect("valid selection");
        assert_eq!(selected.len(), 2);

        let too_many = (0..=MAX_AUDIOBOOKS)
            .map(|index| format!("audiobook-{index}"))
            .collect::<Vec<_>>();
        assert!(validate_audiobook_selection(&too_many).is_err());
    }

    #[test]
    fn document_selection_distinguishes_default_all_from_explicit_empty() {
        let documents = vec![test_document("a"), test_document("b")];
        let none_required = HashSet::new();

        assert_eq!(
            resolve_document_selection(&documents, None, &none_required)
                .expect("default selection")
                .len(),
            2
        );
        assert!(
            resolve_document_selection(&documents, Some(&[]), &none_required)
                .expect("explicit empty selection")
                .is_empty()
        );

        let requested = ["b".into()];
        let required = HashSet::from(["a".into()]);
        let selected = resolve_document_selection(&documents, Some(&requested), &required)
            .expect("dependency-expanded selection");
        assert_eq!(selected, HashSet::from(["a".into(), "b".into()]));

        assert!(
            resolve_document_selection(&documents, Some(&["missing".into()]), &none_required,)
                .is_err()
        );
    }

    #[test]
    fn subset_organization_keeps_only_selected_locations_and_ancestors() {
        let organization = crate::document_uploads::UploadedLibraryOrganization {
            folders: vec![
                test_folder("root", None, "Books"),
                test_folder("selected", Some("root"), "Selected"),
                test_folder("other", None, "Other"),
            ],
            document_locations: vec![
                crate::document_uploads::UploadedDocumentLocation {
                    document_id: "a".into(),
                    folder_id: Some("selected".into()),
                    sort_order: 0,
                },
                crate::document_uploads::UploadedDocumentLocation {
                    document_id: "b".into(),
                    folder_id: Some("other".into()),
                    sort_order: 0,
                },
            ],
        };

        let selected = select_organization(organization, &HashSet::from(["a".into()]));
        assert_eq!(
            selected
                .folders
                .iter()
                .map(|folder| folder.id.as_str())
                .collect::<Vec<_>>(),
            vec!["root", "selected"]
        );
        assert_eq!(selected.document_locations.len(), 1);
        assert_eq!(selected.document_locations[0].document_id, "a");
    }

    fn test_document(id: &str) -> UploadedDocument {
        UploadedDocument {
            source_formatting: None,
            import_image_warnings: Default::default(),
            id: id.into(),
            url: format!("/uploads/{id}.html"),
            title: id.into(),
            original_file_name: None,
            format: "html".into(),
            source_kind: "html".into(),
            imported_at_ms: 1,
            bytes: 1,
            sections: 1,
            cover_media_type: None,
            text_status: "ready".into(),
        }
    }

    fn test_folder(id: &str, parent_id: Option<&str>, name: &str) -> UploadedLibraryFolder {
        UploadedLibraryFolder {
            id: id.into(),
            parent_id: parent_id.map(str::to_string),
            name: name.into(),
            depth: usize::from(parent_id.is_some()),
            sort_order: 0,
            created_at_ms: 1,
            updated_at_ms: 1,
        }
    }
}
