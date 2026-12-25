//! Import a `.papercut-audiobook` bundle and restore it into app data.
//!
//! Flow: read + validate the manifest, then walk its file entries in payload
//! order, copying the source HTML and each chunk WAV out of the bundle and into
//! the app's user-uploads / audiobook-cache directories. Finally write a save
//! manifest so the restored audiobook is indistinguishable from one generated
//! locally. The combined single-track WAV is restored as the native playback cache,
//! while per-chunk files remain the canonical editable/exportable audio.
//!
//! Rust notes: structs that `#[derive(Deserialize)]` can be built directly from
//! JSON by `serde_json`. `#[serde(rename_all = "camelCase")]` maps the JSON's
//! `camelCase` keys onto Rust's `snake_case` field names automatically.

use std::fs;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::Deserialize;
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_fs::{FsExt, OpenOptions};

use super::super::config::{BUNDLE_MAGIC, CACHE_VERSION};
use super::super::file_commit::commit_staged_file;
use super::super::manifest::{validate_transferred_audiobook, write_manifest};
use super::super::models::model_definition;
use super::super::paths::{
    audiobook_dir, audiobooks_dir, chunk_path, create_native_audiobook_id, imported_upload_dir,
    playback_track_path, speakable_chunks, stable_hex_hash,
};
use super::super::silma_sidecar::DEFAULT_SILMA_NFE_STEP;
use crate::document_uploads::{
    release_source_access, restore_audiobook_pdf, sanitize_html, MAX_OUTLINE_BYTES,
    OUTLINE_FILE_NAME,
};
use crate::native_tts::lock_audiobook_directory;
use crate::native_tts::types::{
    NativeAudiobookImportResponse, NativeAudiobookInstallReceipt, NativeAudiobookSaveRequest,
    NativeTtsInputChunk,
};

const MAX_BUNDLE_SOURCE_HTML_BYTES: u64 = 256 * 1024 * 1024;
const MAX_BUNDLE_SOURCE_PDF_BYTES: u64 = 250 * 1024 * 1024;

/// Version-2 bundles predating preprocessing represent original, undiacritized text.
fn default_text_preprocessor() -> String {
    "none".into()
}

fn default_source_kind() -> String {
    "html".into()
}

/// The bundle's top-level JSON manifest, parsed from the header.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeAudiobookBundleManifest {
    version: u32,
    kind: String,
    #[serde(default = "default_source_kind")]
    source_kind: String,
    source_document_url: String,
    title: String,
    voice: String,
    speed: f32,
    dtype: String,
    silma_nfe_step: Option<i32>,
    model_id: String,
    #[serde(default = "default_text_preprocessor")]
    text_preprocessor: String,
    cache_version: String,
    chunks: Vec<NativeTtsInputChunk>,
    files: Vec<NativeAudiobookBundleFile>,
    audio: NativeAudiobookBundleAudio,
}

/// One packed file inside the bundle: where its bytes live and what it is.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeAudiobookBundleFile {
    path: String,
    role: String,
    content_type: String,
    bytes: u64,
    payload_offset: u64,
    chunk_index: Option<usize>,
}

/// Summary of the combined audio track (used only for the response totals).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeAudiobookBundleAudio {
    format: String,
    single_track: bool,
    duration_sec: f32,
    bytes: usize,
}

/// Own one import-only directory so every early error removes staged payloads
/// without touching an existing live audiobook or imported document.
struct ImportWorkDir {
    path: PathBuf,
}

impl Drop for ImportWorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Top-level import entry point.
///
/// Prompts for a bundle file when no source was handed over (the open-with
/// route passes one), reads/validates its manifest, derives a stable
/// upload id (so re-importing the same content reuses the same slot), restores
/// the payloads, and writes a save manifest. Returns metadata for the UI.
pub(crate) fn import_audiobook_native(
    app: tauri::AppHandle,
    source: Option<FilePath>,
) -> Result<NativeAudiobookImportResponse, String> {
    let source = match source {
        Some(source) => source,
        // Native "Open File" dialog; None means the user cancelled.
        None => app
            .dialog()
            .file()
            .set_title("Import Audiobook Bundle")
            .add_filter("Papercut Audiobook", &["papercut-audiobook"])
            .blocking_pick_file()
            .ok_or_else(|| "Audiobook import cancelled".to_string())?,
    };

    let import_result = (|| {
        let mut options = OpenOptions::new();
        options.read(true);
        let file = app
            .fs()
            .open(source.clone(), options)
            .map_err(|err| format!("Failed to open selected audiobook bundle: {err}"))?;
        import_audiobook_core(app.clone(), BufReader::new(file))
    })();
    // The core owns its reader, so it drops before access is released on either outcome.
    let release_result = release_source_access(&app, source);
    let imported = import_result?;
    release_result?;
    Ok(imported)
}

/// Report whether an open-with source starts with the bundle magic, so opaque
/// mobile provider URLs (which may carry no `.papercut-audiobook` extension)
/// can be routed before document import rejects them. The read is bounded to
/// the magic length and the source access is released immediately afterwards,
/// matching the document importer's inspection pattern.
pub(crate) fn audiobook_source_is_bundle(
    app: tauri::AppHandle,
    source: FilePath,
) -> Result<bool, String> {
    let read_result: Result<bool, String> = (|| {
        let mut options = OpenOptions::new();
        options.read(true);
        let mut file = app
            .fs()
            .open(source.clone(), options)
            .map_err(|err| format!("Failed to inspect audiobook source: {err}"))?;
        let mut magic = [0u8; BUNDLE_MAGIC.len()];
        let mut read = 0usize;
        while read < magic.len() {
            let count = file
                .read(&mut magic[read..])
                .map_err(|err| format!("Failed to inspect audiobook source: {err}"))?;
            if count == 0 {
                break;
            }
            read += count;
        }
        Ok(&magic[..read] == BUNDLE_MAGIC)
    })();
    let release_result = release_source_access(&app, source);
    let is_bundle = read_result?;
    release_result?;
    Ok(is_bundle)
}

/// Shared validation/restore pipeline behind dialog and open-with imports.
/// Hold the destination's writer lease through restore; imported WAVs never inherit the current engine's provenance.
fn import_audiobook_core<R: Read>(
    app: tauri::AppHandle,
    mut reader: BufReader<R>,
) -> Result<NativeAudiobookImportResponse, String> {
    let manifest = read_bundle_manifest(&mut reader)?;
    validate_bundle_manifest(&manifest)?;

    // HTML bundles retain their audiobook-owned virtual upload. PDF bundles
    // restore their canonical content-addressed URL into the normal library.
    let html_upload_destination = if manifest.source_kind == "html" {
        let upload_id = imported_upload_id(&manifest);
        let dir = imported_upload_dir(&app, &upload_id)?;
        Some((upload_id, dir))
    } else {
        None
    };
    let document_url = html_upload_destination
        .as_ref()
        .map(|(upload_id, _)| format!("/user-uploads/{upload_id}.html"))
        .unwrap_or_else(|| manifest.source_document_url.clone());

    let mut audiobook_id = create_native_audiobook_id(
        &manifest.model_id,
        &document_url,
        &manifest.voice,
        manifest.speed,
        &manifest.dtype,
        &manifest.text_preprocessor,
    );
    if manifest.model_id == "silma-ai/silma-tts"
        && manifest.silma_nfe_step != Some(DEFAULT_SILMA_NFE_STEP)
    {
        if let Some(step) = manifest.silma_nfe_step {
            audiobook_id = add_silma_nfe_to_audiobook_id(&audiobook_id, step);
        }
    }
    let destination_audiobook_dir = audiobook_dir(&app, &audiobook_id)?;
    let _book_lease = lock_audiobook_directory(&destination_audiobook_dir)?;
    let storage_key = destination_audiobook_dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Imported audiobook cache path is invalid".to_string())?;
    let audiobook_root = audiobooks_dir(&app)?;
    fs::create_dir_all(&audiobook_root)
        .map_err(|err| format!("Failed to create native audiobook directory: {err}"))?;
    let work_dir = import_staging_path(&destination_audiobook_dir)?;
    fs::create_dir_all(&work_dir).map_err(|err| {
        format!(
            "Failed to create audiobook import work directory {}: {err}",
            work_dir.display()
        )
    })?;
    let _work_guard = ImportWorkDir {
        path: work_dir.clone(),
    };
    let staged_audiobook_dir = work_dir.join(storage_key);
    let staged_html_upload_dir = work_dir.join("source");
    fs::create_dir_all(staged_audiobook_dir.join("chunks")).map_err(|err| {
        format!(
            "Failed to stage imported audiobook cache {}: {err}",
            staged_audiobook_dir.display()
        )
    })?;

    // Walk entries in ascending payload offset so the single read cursor only
    // ever moves forward. `consumed` tracks how many payload bytes we've passed.
    let mut entries = manifest.files.iter().collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.payload_offset);
    let mut consumed = 0u64;
    let mut imported_chunks = 0usize;
    let mut imported_source = false;
    let mut imported_pdf_source = None;
    // Unknown roles are skippable in v2. Ignore ambiguous or oversized optional outlines.
    let accept_outline = html_upload_destination.is_some()
        && manifest
            .files
            .iter()
            .filter(|file| file.role == "publisherOutline")
            .count()
            == 1;
    let mut imported_metadata = false;
    let mut imported_track = false;
    // Keep the imported single track staged until the source document, every
    // canonical chunk, and the new manifest validate. Failed imports cannot
    // replace a working track.
    let imported_track_staging = staged_audiobook_dir.join("playback.import.wav");

    for entry in entries {
        // Offsets must be monotonically increasing; a backward offset means a
        // corrupt/hostile bundle we can't stream.
        if entry.payload_offset < consumed {
            return Err(format!(
                "Audiobook bundle entry {} overlaps an earlier payload",
                entry.path
            ));
        }
        // Skip any gap between the cursor and this entry's start.
        if entry.payload_offset > consumed {
            skip_payload(&mut reader, entry.payload_offset - consumed)?;
            consumed = entry.payload_offset;
        }

        // Restore by role. `match` is like a switch but exhaustive; the final
        // `_` arm skips unknown optional file kinds.
        match entry.role.as_str() {
            "sourceHtml" => {
                html_upload_destination.as_ref().ok_or_else(|| {
                    "PDF audiobook bundle declared an HTML source payload".to_string()
                })?;
                copy_sanitized_html_payload_to_path(
                    &mut reader,
                    &staged_html_upload_dir.join("source.html"),
                    entry.bytes,
                )?;
                imported_source = true;
            }
            "publisherOutline" if accept_outline && entry.bytes <= MAX_OUTLINE_BYTES as u64 => {
                copy_payload_to_path(
                    &mut reader,
                    &staged_html_upload_dir.join(OUTLINE_FILE_NAME),
                    entry.bytes,
                )?;
            }
            "sourcePdf" => {
                imported_pdf_source = Some(read_pdf_payload(&mut reader, entry.bytes)?);
                imported_source = true;
            }
            "metadata" => {
                if html_upload_destination.is_some() {
                    copy_payload_to_path(
                        &mut reader,
                        &staged_html_upload_dir.join("metadata.json"),
                        entry.bytes,
                    )?;
                } else {
                    skip_payload(&mut reader, entry.bytes)?;
                }
                imported_metadata = true;
            }
            "chunkWav" => {
                let index = entry.chunk_index.ok_or_else(|| {
                    format!(
                        "Audiobook bundle chunk entry {} is missing chunkIndex",
                        entry.path
                    )
                })?;
                let chunk = manifest.chunks.get(index).ok_or_else(|| {
                    format!(
                        "Audiobook bundle chunk entry {} has invalid chunkIndex",
                        entry.path
                    )
                })?;
                let target = chunk_path(&staged_audiobook_dir, index, chunk);
                copy_payload_to_path(&mut reader, &target, entry.bytes)?;
                imported_chunks += 1;
            }
            "singleTrackWav" => {
                copy_payload_to_path(&mut reader, &imported_track_staging, entry.bytes)?;
                imported_track = true;
            }
            _ => {
                skip_payload(&mut reader, entry.bytes)?;
            }
        }
        consumed += entry.bytes;
    }

    // Validate we got everything a usable audiobook needs.
    let speakable = speakable_chunks(&manifest.chunks);
    if !imported_source {
        return Err("Audiobook bundle did not contain its source document".into());
    }
    if imported_chunks != speakable.len() {
        return Err(format!(
            "Audiobook bundle restored {imported_chunks}/{} audio chunks",
            speakable.len()
        ));
    }
    if !imported_metadata {
        if html_upload_destination.is_some() {
            fs::create_dir_all(&staged_html_upload_dir)
                .map_err(|err| format!("Failed to stage imported audiobook metadata: {err}"))?;
            fs::write(staged_html_upload_dir.join("metadata.json"), b"{}" as &[u8])
                .map_err(|err| format!("Failed to stage imported audiobook metadata: {err}"))?;
        }
    }

    // Write the same manifest a local save would, so playback treats this
    // imported audiobook exactly like a generated one.
    let save_request = NativeAudiobookSaveRequest {
        job_id: "import".into(),
        audiobook_id,
        document_url: document_url.clone(),
        title: manifest.title.clone(),
        model_id: manifest.model_id.clone(),
        text_preprocessor: manifest.text_preprocessor.clone(),
        chunks: manifest.chunks.clone(),
        voice: manifest.voice.clone(),
        speed: manifest.speed,
        thread_count: None,
        silma_nfe_step: manifest.silma_nfe_step,
        restart_generation_token: None,
    };
    // Wall-clock timestamps can repeat after a replacement. Bind rollback to this install.
    let mut token_bytes = [0u8; 16];
    getrandom::fill(&mut token_bytes)
        .map_err(|err| format!("Failed to identify audiobook import: {err}"))?;
    let rollback_token = URL_SAFE_NO_PAD.encode(token_bytes);
    write_manifest(
        &staged_audiobook_dir,
        &save_request,
        &speakable,
        0,
        None,
        Some(rollback_token.clone()),
    )?;
    // write_manifest invalidates old derived playback files. Commit staged bundle
    // track afterward so first mobile Play can rebuild only its tiny sidecar.
    if imported_track {
        let track_path = playback_track_path(&staged_audiobook_dir);
        commit_staged_file(
            &imported_track_staging,
            &track_path,
            "imported playback track",
        )?;
    }
    validate_transferred_audiobook(&staged_audiobook_dir, &save_request.audiobook_id)?;

    if let Some(source) = imported_pdf_source {
        restore_audiobook_pdf(&app, &document_url, manifest.title.clone(), source)?;
    }
    let installed_html_upload = if let Some((_, destination)) = &html_upload_destination {
        if staged_html_upload_dir.join(OUTLINE_FILE_NAME).is_file() {
            let html = fs::read_to_string(staged_html_upload_dir.join("source.html"))
                .map_err(|err| format!("Failed to read staged audiobook HTML: {err}"))?;
            crate::document_uploads::normalize_audiobook_outline(&staged_html_upload_dir, &html)?;
        }
        install_staged_html_upload(&staged_html_upload_dir, destination)?
    } else {
        false
    };
    let installed = install_staged_audiobook(
        &staged_audiobook_dir,
        &destination_audiobook_dir,
        &save_request.audiobook_id,
    )
    .inspect_err(|_| {
        if installed_html_upload {
            if let Some((_, destination)) = &html_upload_destination {
                let _ = fs::remove_dir_all(destination);
            }
        }
    })?;

    if !installed_html_upload {
        if let Some((_, destination)) = &html_upload_destination {
            upgrade_missing_outline(&staged_html_upload_dir, destination);
        }
    }

    Ok(NativeAudiobookImportResponse {
        document_url,
        source_kind: manifest.source_kind,
        title: manifest.title,
        model_id: manifest.model_id,
        text_preprocessor: manifest.text_preprocessor,
        voice: manifest.voice,
        speed: manifest.speed,
        dtype: manifest.dtype,
        silma_nfe_step: manifest.silma_nfe_step,
        chunks: speakable.len(),
        audio_duration_sec: manifest.audio.duration_sec,
        wav_bytes: manifest.audio.bytes,
        installed_audio: installed.then_some(NativeAudiobookInstallReceipt {
            audiobook_id: save_request.audiobook_id,
            rollback_token,
        }),
    })
}

/// Promote a validated imported HTML source only when no readable copy exists.
///
/// Stable bundle ids make repeated imports target the same source slot. Keeping
/// an existing readable source prevents a failed retry from replacing data that
/// an already-valid saved audiobook still uses.
fn install_staged_html_upload(staged: &Path, destination: &Path) -> Result<bool, String> {
    if destination.join("source.html").is_file() {
        return Ok(false);
    }
    if destination.exists() {
        return Err(format!(
            "Existing imported audiobook source is incomplete: {}",
            destination.display()
        ));
    }
    let parent = destination
        .parent()
        .ok_or_else(|| "Imported audiobook source destination is invalid".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|err| format!("Failed to create imported audiobook directory: {err}"))?;
    fs::rename(staged, destination).map_err(|err| {
        format!(
            "Failed to install imported audiobook source {}: {err}",
            destination.display()
        )
    })?;
    Ok(true)
}

/// Promote a fully validated audiobook directory without replacing valid data.
///
/// Re-importing the same stable identity is idempotent. An incomplete live
/// directory is left untouched and reported instead of being recursively
/// deleted, because it may belong to a resumable save running elsewhere.
/// Only a newly promoted directory can be rolled back by this import.
fn install_staged_audiobook(
    staged: &Path,
    destination: &Path,
    audiobook_id: &str,
) -> Result<bool, String> {
    if destination.is_dir() {
        validate_transferred_audiobook(destination, audiobook_id)?;
        return Ok(false);
    }
    if destination.exists() {
        return Err(format!(
            "Existing audiobook cache path is not a directory: {}",
            destination.display()
        ));
    }
    fs::rename(staged, destination).map_err(|err| {
        format!(
            "Failed to install imported audiobook {}: {err}",
            destination.display()
        )
    })?;
    Ok(true)
}

/// Insert SILMA's NFE cache segment before the normalized document URL.
fn add_silma_nfe_to_audiobook_id(audiobook_id: &str, step: i32) -> String {
    match audiobook_id.rsplit_once('|') {
        Some((prefix, document_url)) => format!("{prefix}|nfe{step}|{document_url}"),
        None => audiobook_id.to_string(),
    }
}

/// Read and JSON-parse the bundle header from the front of `reader`.
///
/// Checks the magic bytes, reads the u64 little-endian manifest length, guards
/// it against an absurd size, then reads exactly that many bytes and parses
/// them. `R: Read` makes this generic over any byte source. After it returns,
/// the reader sits exactly at the first payload byte.
fn read_bundle_manifest<R: Read>(reader: &mut R) -> Result<NativeAudiobookBundleManifest, String> {
    let mut magic = vec![0u8; BUNDLE_MAGIC.len()];
    reader
        .read_exact(&mut magic)
        .map_err(|err| format!("Failed to read audiobook bundle header: {err}"))?;
    if magic != BUNDLE_MAGIC {
        return Err("Selected file is not a current Papercut audiobook bundle".into());
    }

    let mut len_bytes = [0u8; 8];
    reader
        .read_exact(&mut len_bytes)
        .map_err(|err| format!("Failed to read audiobook bundle manifest length: {err}"))?;
    let manifest_len = u64::from_le_bytes(len_bytes);
    if manifest_len == 0 || manifest_len > 32 * 1024 * 1024 {
        return Err("Audiobook bundle manifest has an invalid size".into());
    }

    let mut manifest_bytes = vec![0u8; manifest_len as usize];
    reader
        .read_exact(&mut manifest_bytes)
        .map_err(|err| format!("Failed to read audiobook bundle manifest: {err}"))?;
    serde_json::from_slice(&manifest_bytes)
        .map_err(|err| format!("Failed to parse audiobook bundle manifest: {err}"))
}

/// Reject bundles we can't safely restore: wrong version/kind, a different TTS
/// model or cache version (audio wouldn't match), non-WAV audio, no chunks, or a
/// file entry missing its content type.
fn validate_bundle_manifest(manifest: &NativeAudiobookBundleManifest) -> Result<(), String> {
    if !matches!(manifest.version, 2 | 3) || manifest.kind != "papercut-audiobook-bundle" {
        return Err("Selected file is not a supported Papercut audiobook bundle".into());
    }
    if manifest.version == 2 && manifest.source_kind != "html" {
        return Err("Version 2 audiobook bundles must contain HTML source".into());
    }
    let source_role = match manifest.source_kind.as_str() {
        "html" => "sourceHtml",
        "pdf" if manifest.version == 3 => "sourcePdf",
        _ => return Err("Audiobook bundle has an unsupported source kind".into()),
    };
    let mut source_entries = manifest
        .files
        .iter()
        .filter(|entry| matches!(entry.role.as_str(), "sourceHtml" | "sourcePdf"));
    if source_entries.next().map(|entry| entry.role.as_str()) != Some(source_role)
        || source_entries.next().is_some()
    {
        return Err("Audiobook bundle must contain exactly one source document".into());
    }
    let model = model_definition(&manifest.model_id)?;
    model.speaker_id(&manifest.voice)?;
    if !model.supports_text_preprocessor(&manifest.text_preprocessor) {
        return Err(format!(
            "Audiobook bundle uses unsupported text preprocessor {:?}",
            manifest.text_preprocessor
        ));
    }
    if manifest.cache_version != CACHE_VERSION {
        return Err(
            "Audiobook bundle was generated for an incompatible audio cache version".into(),
        );
    }
    if manifest.audio.format != "wav" || !manifest.audio.single_track {
        return Err("Audiobook bundle does not contain the expected WAV audio".into());
    }
    if manifest.chunks.is_empty() {
        return Err("Audiobook bundle does not contain narration chunks".into());
    }
    if manifest
        .files
        .iter()
        .any(|entry| entry.content_type.trim().is_empty())
    {
        return Err("Audiobook bundle contains a file entry without a content type".into());
    }
    Ok(())
}

/// Copy exactly `bytes` from the bundle reader into a new file at `path`.
///
/// `reader.take(bytes)` caps the copy at one payload's length so we never read
/// into the next entry. Writes to a temp file and renames into place; verifies
/// the copied length matches to catch truncated bundles.
fn copy_payload_to_path<R: Read>(reader: &mut R, path: &Path, bytes: u64) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create directory {}: {err}", parent.display()))?;
    }
    let temp_path = import_staging_path(path)?;
    let file = fs::File::create(&temp_path).map_err(|err| {
        format!(
            "Failed to create imported audiobook file {}: {err}",
            temp_path.display()
        )
    })?;
    let mut writer = BufWriter::new(file);
    let copied = std::io::copy(&mut reader.take(bytes), &mut writer).map_err(|err| {
        format!(
            "Failed to write imported audiobook file {}: {err}",
            path.display()
        )
    })?;
    writer.flush().map_err(|err| {
        format!(
            "Failed to flush imported audiobook file {}: {err}",
            path.display()
        )
    })?;
    if copied != bytes {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "Audiobook bundle ended while reading payload for {}",
            path.display()
        ));
    }
    commit_staged_file(&temp_path, path, "imported audiobook file")
}

/// Read and sanitize a bundle's HTML payload before atomically exposing it.
///
/// Unlike WAV payloads, source HTML must be parsed before it reaches the stored
/// reader path. Keeping the unsafe bytes in memory also prevents a failed UTF-8
/// decode or sanitizer pass from replacing an existing imported document.
fn copy_sanitized_html_payload_to_path<R: Read>(
    reader: &mut R,
    path: &Path,
    bytes: u64,
) -> Result<(), String> {
    if bytes > MAX_BUNDLE_SOURCE_HTML_BYTES {
        return Err("Audiobook bundle source HTML exceeds the 256 MB limit".into());
    }
    let mut source = Vec::with_capacity(bytes.min(32 * 1024 * 1024) as usize);
    let copied = reader
        .take(bytes)
        .read_to_end(&mut source)
        .map_err(|err| format!("Failed to read imported audiobook HTML: {err}"))?;
    if copied as u64 != bytes {
        return Err("Audiobook bundle ended while reading source HTML".into());
    }
    let source = String::from_utf8(source)
        .map_err(|err| format!("Audiobook bundle source HTML is not valid UTF-8: {err}"))?;
    let sanitized = sanitize_html(&source);

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create directory {}: {err}", parent.display()))?;
    }
    let temp_path = import_staging_path(path)?;
    fs::write(&temp_path, sanitized.as_bytes()).map_err(|err| {
        format!(
            "Failed to write imported audiobook HTML {}: {err}",
            temp_path.display()
        )
    })?;
    commit_staged_file(&temp_path, path, "imported audiobook HTML")
}

/// Read one bounded canonical PDF payload before content-id validation/storage.
fn read_pdf_payload<R: Read>(reader: &mut R, bytes: u64) -> Result<Vec<u8>, String> {
    if bytes > MAX_BUNDLE_SOURCE_PDF_BYTES {
        return Err("Audiobook bundle PDF exceeds the 250 MB import limit".into());
    }
    let mut source = Vec::with_capacity(bytes.min(32 * 1024 * 1024) as usize);
    let copied = reader
        .take(bytes)
        .read_to_end(&mut source)
        .map_err(|err| format!("Failed to read audiobook bundle PDF: {err}"))?;
    if copied as u64 != bytes {
        return Err("Audiobook bundle ended while reading source PDF".into());
    }
    Ok(source)
}

fn import_staging_path(path: &Path) -> Result<std::path::PathBuf, String> {
    Ok(path.with_extension(format!(
        "import.{}.tmp",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|err| format!("System clock error: {err}"))?
            .as_nanos()
    )))
}

/// Discard `bytes` from the reader by copying them into a null sink. Used to
/// jump over gaps and payloads for unknown optional file kinds.
fn skip_payload<R: Read>(reader: &mut R, bytes: u64) -> Result<(), String> {
    let copied = std::io::copy(&mut reader.take(bytes), &mut std::io::sink())
        .map_err(|err| format!("Failed to skip audiobook bundle payload: {err}"))?;
    if copied != bytes {
        return Err("Audiobook bundle ended unexpectedly".into());
    }
    Ok(())
}

/// A repeat import can add navigation to an older installation after audio commits.
/// The stable upload ID alone does not establish identical source markup.
fn upgrade_missing_outline(staged: &Path, destination: &Path) {
    let outline = staged.join(OUTLINE_FILE_NAME);
    let target = destination.join(OUTLINE_FILE_NAME);
    if !outline.is_file() || target.exists() {
        return;
    }
    fn source_digest(dir: &Path) -> std::io::Result<[u8; 32]> {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        std::io::copy(&mut fs::File::open(dir.join("source.html"))?, &mut hash)?;
        Ok(hash.finalize().into())
    }
    if let (Ok(current), Ok(incoming)) = (source_digest(destination), source_digest(staged)) {
        if current == incoming {
            if let Err(error) = fs::rename(outline, target) {
                log::warn!("Could not add audiobook outline: {error}");
            }
        }
    }
}

/// Derive a stable 24-char hex id from the bundle's identifying fields (title,
/// source URL, model, preprocessor, voice, speed, dtype, and chunk text hashes).
/// Same content in
/// → same id out, so importing the same bundle twice reuses one upload slot.
fn imported_upload_id(manifest: &NativeAudiobookBundleManifest) -> String {
    stable_hex_hash(&format!(
        "{}|{}|{}|{}|{:.2}|{}|{}|{}",
        manifest.model_id,
        manifest.title,
        manifest.source_document_url,
        manifest.voice,
        manifest.speed,
        manifest.dtype,
        manifest.text_preprocessor,
        manifest
            .chunks
            .iter()
            .map(|chunk| chunk
                .text_hash
                .clone()
                .unwrap_or_else(|| stable_hex_hash(&chunk.text)))
            .collect::<Vec<_>>()
            .join("|")
    ))
    .chars()
    .take(24)
    .collect()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn bundle_manifest(
        version: u32,
        source_kind: Option<&str>,
        source_role: &str,
    ) -> NativeAudiobookBundleManifest {
        let mut value = serde_json::json!({
            "version": version,
            "kind": "papercut-audiobook-bundle",
            "sourceDocumentUrl": "/uploads/0123456789abcdef.pdf",
            "title": "Fixture",
            "voice": "af_heart",
            "speed": 1.0,
            "dtype": "native",
            "modelId": "sherpa-onnx/kokoro-multi-lang-v1_0",
            "cacheVersion": CACHE_VERSION,
            "chunks": [{ "id": "chunk-1", "text": "Hello", "textHash": null }],
            "files": [{
                "path": if source_role == "sourcePdf" { "source.pdf" } else { "source.html" },
                "role": source_role,
                "contentType": if source_role == "sourcePdf" { "application/pdf" } else { "text/html" },
                "bytes": 5,
                "payloadOffset": 0,
                "chunkIndex": null
            }],
            "audio": {
                "format": "wav",
                "singleTrack": true,
                "durationSec": 1.0,
                "bytes": 44
            }
        });
        if let Some(source_kind) = source_kind {
            value["sourceKind"] = serde_json::Value::String(source_kind.into());
        }
        serde_json::from_value(value).expect("fixture bundle manifest")
    }

    #[test]
    fn accepts_legacy_html_and_current_pdf_bundle_sources() {
        let legacy = bundle_manifest(2, None, "sourceHtml");
        assert_eq!(legacy.source_kind, "html");
        validate_bundle_manifest(&legacy).expect("version 2 HTML bundle");

        let pdf = bundle_manifest(3, Some("pdf"), "sourcePdf");
        validate_bundle_manifest(&pdf).expect("version 3 PDF bundle");
    }

    /// Import old audio intact; only the post-index PDF status check decides whether it needs regeneration.
    #[test]
    fn hyphenation_repair_keeps_existing_pdf_and_html_bundles_importable() {
        for (version, kind, role) in [(3, Some("pdf"), "sourcePdf"), (2, None, "sourceHtml")] {
            let mut manifest = bundle_manifest(version, kind, role);
            manifest.cache_version = "native-save-v4-segmented".into();
            manifest.chunks[0].text = "An envi- ronment.".into();
            validate_bundle_manifest(&manifest).expect("existing audio cache remains supported");
        }
    }

    #[test]
    fn rejects_source_kind_and_payload_role_mismatches() {
        let manifest = bundle_manifest(3, Some("pdf"), "sourceHtml");
        assert!(validate_bundle_manifest(&manifest).is_err());
    }

    #[test]
    fn sanitizes_bundle_html_before_committing_it() {
        let source = br##"<body><a href="java&#x73;cript:alert(1)">Bad</a><a href="#note">Note</a><p id="note">Safe</p></body>"##;
        let dir = std::env::temp_dir().join(format!(
            "papercut-bundle-html-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("test clock should be valid")
                .as_nanos()
        ));
        let path = dir.join("source.html");

        copy_sanitized_html_payload_to_path(&mut Cursor::new(source), &path, source.len() as u64)
            .expect("bundle HTML should import");
        let stored = fs::read_to_string(&path).expect("sanitized HTML should be stored");

        assert!(!stored.contains("javascript:"));
        assert!(stored.contains(r##"href="#note""##));
        assert!(stored.contains(r#"id="note""#));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn publisher_outline_survives_import_reexport_and_matching_legacy_upgrade() {
        use crate::document_uploads::{audiobook_outline, normalize_audiobook_outline};
        let book: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../scripts/fixtures/epub/publisher-outline-3.reader.json"
        ))
        .unwrap();
        let staged = tempfile::tempdir().unwrap();
        let existing = tempfile::tempdir().unwrap();
        let html = sanitize_html(book["html"].as_str().unwrap());
        fs::write(staged.path().join("source.html"), &html).unwrap();
        let bytes = serde_json::to_vec(&book["outline"]).unwrap();
        let path = staged.path().join(OUTLINE_FILE_NAME);
        copy_payload_to_path(&mut Cursor::new(&bytes), &path, bytes.len() as u64).unwrap();
        normalize_audiobook_outline(staged.path(), &html).unwrap();

        fs::write(existing.path().join("source.html"), "different").unwrap();
        upgrade_missing_outline(staged.path(), existing.path());
        assert!(!existing.path().join(OUTLINE_FILE_NAME).exists());
        fs::write(existing.path().join("source.html"), &html).unwrap();
        upgrade_missing_outline(staged.path(), existing.path());
        let bytes = super::super::export::fixture_bundle(existing.path(), &html);
        let mut reader = Cursor::new(bytes);
        let manifest = read_bundle_manifest(&mut reader).unwrap();
        validate_bundle_manifest(&manifest).unwrap();
        assert_eq!(manifest.version, 2);
        let start = reader.position();
        for file in manifest.files {
            assert_eq!(reader.position(), start + file.payload_offset);
            match file.role.as_str() {
                "publisherOutline" => copy_payload_to_path(&mut reader, &path, file.bytes).unwrap(),
                "sourceHtml" => copy_sanitized_html_payload_to_path(
                    &mut reader,
                    &staged.path().join("source.html"),
                    file.bytes,
                )
                .unwrap(),
                _ => skip_payload(&mut reader, file.bytes).unwrap(),
            }
        }
        assert_eq!(reader.position(), reader.get_ref().len() as u64);
        let restored = audiobook_outline(
            staged.path(),
            &fs::read_to_string(staged.path().join("source.html")).unwrap(),
        );
        assert_eq!(serde_json::to_value(restored).unwrap(), book["outline"]);
        assert!(audiobook_outline(existing.path(), "<p>Changed</p>").is_empty());

        for invalid in [
            "bad JSON",
            "[]",
            r#"[{"label":"Missing","target":"chapter-9","children":[]}]"#,
        ] {
            fs::write(&path, invalid).unwrap();
            normalize_audiobook_outline(staged.path(), &html).unwrap();
            assert!(!path.exists());
        }
    }

    #[test]
    fn failed_import_cleanup_preserves_an_existing_source() {
        let root = std::env::temp_dir().join(format!(
            "papercut-bundle-staging-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("test clock should be valid")
                .as_nanos()
        ));
        let live = root.join("live");
        let work = root.join("work");
        let staged = work.join("source");
        fs::create_dir_all(&live).expect("create live source");
        fs::create_dir_all(&staged).expect("create staged source");
        fs::write(live.join("source.html"), "existing").expect("write live source");
        fs::write(staged.join("source.html"), "staged").expect("write staged source");

        {
            let _guard = ImportWorkDir { path: work.clone() };
            assert!(!install_staged_html_upload(&staged, &live).expect("keep live source"));
        }

        assert_eq!(
            fs::read_to_string(live.join("source.html")).expect("read live source"),
            "existing"
        );
        assert!(!work.exists());
        let _ = fs::remove_dir_all(root);
    }
}
