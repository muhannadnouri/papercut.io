//! Versioned `.papercut-library` archive contract and trust-boundary checks.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::read::{ArchiveOffset, Config};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::document_uploads::is_reader_asset_file_name;

pub(super) const PACKAGE_KIND: &str = "papercut-library";
pub(super) const AUDIOBOOK_OUTLINE_VERSION: u32 = 7;
pub(super) const DRAFT_PACKAGE_VERSION: u32 = 6;
pub(super) const OUTLINE_PACKAGE_VERSION: u32 = 5;
pub(super) const IMAGE_PACKAGE_VERSION: u32 = 4;
const DOCUMENTS_ONLY_PACKAGE_VERSION: u32 = 1;
const AUDIOBOOK_PACKAGE_VERSION: u32 = 2;
const PDF_PACKAGE_VERSION: u32 = 3;
const MANIFEST_PATH: &str = "manifest.json";
pub(super) const MAX_DOCUMENTS: usize = 500;
pub(super) const MAX_AUDIOBOOKS: usize = 500;
const MAX_AUDIOBOOK_FILES: usize = 100_000;
const MAX_FOLDERS: usize = 2_000;
const MAX_FOLDER_DEPTH: usize = 4;
const MAX_FOLDER_NAME_CHARS: usize = 80;
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
const MAX_NATIVE_AUDIOBOOK_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const MAX_IMPORTED_AUDIOBOOK_SOURCE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_IMPORTED_AUDIOBOOK_METADATA_BYTES: u64 = 4 * 1024 * 1024;
pub(super) const MAX_PACKAGE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
pub(super) const MAX_DOCUMENT_SOURCE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_DOCUMENT_ASSET_BYTES: u64 = 5 * 1024 * 1024;
const MAX_DOCUMENT_ASSETS_BYTES: u64 = 100 * 1024 * 1024;
const MAX_DOCUMENT_ASSETS: usize = 10_000;
const MAX_ARCHIVE_ENTRIES: u64 = 125_000;
const MAX_CENTRAL_DIRECTORY_BYTES: u64 = 64 * 1024 * 1024;
const ZIP_END_BYTES: usize = 22;
const ZIP64_END_BYTES: usize = 56;
const ZIP64_LOCATOR_BYTES: usize = 20;
// Cover ZIP 9's recovery scan, which extends beyond the standard 65,557-byte footer window.
const ZIP_END_SEARCH_BYTES: usize = 128 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TransferManifest {
    pub(super) kind: String,
    pub(super) schema_version: u32,
    pub(super) created_at_ms: u64,
    pub(super) documents: Vec<TransferDocument>,
    pub(super) organization: TransferOrganization,
    #[serde(default)]
    pub(super) audiobooks: Vec<TransferAudiobook>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TransferDocument {
    pub(super) id: String,
    pub(super) title: String,
    #[serde(default)]
    pub(super) original_file_name: Option<String>,
    pub(super) format: String,
    #[serde(default = "default_source_kind")]
    pub(super) source_kind: String,
    pub(super) imported_at_ms: u64,
    pub(super) original_bytes: u64,
    pub(super) source_path: String,
    pub(super) source_bytes: u64,
    pub(super) source_sha256: String,
    #[serde(default)]
    pub(super) assets: Vec<TransferDocumentAsset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) outline: Option<TransferOutline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) original_size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) translation: Option<crate::translation::library_transfer::DraftRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct TransferOutline {
    pub(super) bytes: u64,
    pub(super) sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TransferDocumentAsset {
    pub(super) file_name: String,
    pub(super) path: String,
    pub(super) bytes: u64,
    pub(super) sha256: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TransferOrganization {
    pub(super) folders: Vec<TransferFolder>,
    pub(super) document_locations: Vec<TransferDocumentLocation>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TransferFolder {
    pub(super) id: String,
    pub(super) parent_id: Option<String>,
    pub(super) name: String,
    pub(super) depth: usize,
    pub(super) sort_order: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TransferDocumentLocation {
    pub(super) document_id: String,
    pub(super) folder_id: Option<String>,
    pub(super) sort_order: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TransferAudiobook {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) storage_key: String,
    pub(super) files: Vec<TransferAudiobookFile>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TransferAudiobookFile {
    pub(super) relative_path: String,
    pub(super) path: String,
    pub(super) bytes: u64,
    pub(super) sha256: String,
}

/// Versions 1 and 2 predate explicit source kinds and always carried generated
/// reader HTML, so omitted fields must deserialize as HTML for compatibility.
fn default_source_kind() -> String {
    "html".into()
}

/// Keep each source at one manifest-verifiable canonical path; import rejects
/// mismatched paths before reading any archive payload.
pub(super) fn document_source_path(id: &str, source_kind: &str) -> String {
    format!("documents/{id}/source.{source_kind}")
}

/// Keep v4 reader assets under a manifest-verifiable canonical path. Import
/// compares against this exact value and never extracts a ZIP-provided pathname.
pub(super) fn document_asset_path(id: &str, file_name: &str) -> String {
    format!("documents/{id}/assets/{file_name}")
}

/// Raw originals use the content-derived upload ID as their checksum.
pub(super) fn document_original_path(id: &str) -> String {
    format!("documents/{id}/original")
}

/// The manifest supplies the document ID; outline payload paths are always derived locally.
pub(super) fn document_outline_path(id: &str) -> String {
    format!(
        "documents/{id}/{}",
        crate::document_uploads::OUTLINE_FILE_NAME
    )
}

pub(super) fn audiobook_file_path(storage_key: &str, relative_path: &str) -> String {
    format!("audiobooks/{storage_key}/{relative_path}")
}

/// Hash one buffer at a time so a cancelled send can stop before its package is offered.
pub(super) fn sha256_reader<R: Read>(
    reader: &mut R,
    check: &dyn Fn() -> Result<(), String>,
) -> Result<(String, u64), String> {
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        check()?;
        let read = reader
            .read(&mut buffer)
            .map_err(|err| format!("Failed to read library-transfer payload: {err}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total = total
            .checked_add(read as u64)
            .ok_or_else(|| "Library-transfer payload is too large".to_string())?;
    }
    Ok((format!("{:x}", hasher.finalize()), total))
}

/// Write the prevalidated manifest and payloads. A second hash while writing
/// detects a source file changing between manifest preparation and archive copy.
pub(super) fn write_package<W, O>(
    writer: W,
    manifest: &TransferManifest,
    check: &dyn Fn() -> Result<(), String>,
    mut open_payload: O,
) -> Result<(), String>
where
    W: Write + Seek,
    O: FnMut(&str) -> Result<Box<dyn Read>, String>,
{
    check()?;
    validate_manifest(manifest)?;
    let manifest_json = serde_json::to_vec_pretty(manifest)
        .map_err(|err| format!("Failed to serialize library-transfer manifest: {err}"))?;
    if manifest_json.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("Library-transfer manifest is too large".into());
    }

    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644);
    let mut archive = ZipWriter::new(writer);
    archive
        .start_file(MANIFEST_PATH, options)
        .map_err(zip_write_err)?;
    archive
        .write_all(&manifest_json)
        .map_err(|err| format!("Failed to write library-transfer package: {err}"))?;

    for document in &manifest.documents {
        write_payload(
            &mut archive,
            options,
            &document.source_path,
            document.source_bytes,
            &document.source_sha256,
            check,
            &mut open_payload,
        )?;
        if let Some(bytes) = document.original_size {
            write_payload(
                &mut archive,
                options,
                &document_original_path(&document.id),
                bytes,
                &document.id,
                check,
                &mut open_payload,
            )?;
        }
        if let Some(outline) = &document.outline {
            write_payload(
                &mut archive,
                options,
                &document_outline_path(&document.id),
                outline.bytes,
                &outline.sha256,
                check,
                &mut open_payload,
            )?;
        }
        for asset in &document.assets {
            write_payload(
                &mut archive,
                options,
                &asset.path,
                asset.bytes,
                &asset.sha256,
                check,
                &mut open_payload,
            )?;
        }
    }
    for audiobook in &manifest.audiobooks {
        for file in &audiobook.files {
            write_payload(
                &mut archive,
                options,
                &file.path,
                file.bytes,
                &file.sha256,
                check,
                &mut open_payload,
            )?;
        }
    }

    check()?;
    let mut writer = archive.finish().map_err(zip_write_err)?;
    writer
        .flush()
        .map_err(|err| format!("Failed to flush library-transfer package: {err}"))?;
    Ok(())
}

fn write_payload<W: Write + Seek, O: FnMut(&str) -> Result<Box<dyn Read>, String>>(
    archive: &mut ZipWriter<W>,
    options: SimpleFileOptions,
    path: &str,
    expected_bytes: u64,
    expected_sha256: &str,
    check: &dyn Fn() -> Result<(), String>,
    open_payload: &mut O,
) -> Result<(), String> {
    check()?;
    archive.start_file(path, options).map_err(zip_write_err)?;
    let mut source = open_payload(path)?;
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        check()?;
        let read = source
            .read(&mut buffer)
            .map_err(|err| format!("Failed to read {path}: {err}"))?;
        if read == 0 {
            break;
        }
        archive
            .write_all(&buffer[..read])
            .map_err(|err| format!("Failed to write library-transfer package: {err}"))?;
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    if total != expected_bytes || format!("{:x}", hasher.finalize()) != expected_sha256 {
        return Err(format!("Payload changed while exporting: {path}"));
    }
    Ok(())
}

/// Bound central-directory work before `zip` allocates metadata for every
/// entry. Reject footer recovery and walk only fixed directory headers; `zip`
/// remains responsible for decoding entries and validating their contents.
///
/// shortcut: remove this narrow preflight when `zip` exposes equivalent entry
/// and central-directory byte limits in its stable reader configuration.
fn preflight_archive<R: Read + Seek>(reader: &mut R) -> Result<u64, String> {
    const END_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
    const ZIP64_END_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x06, 0x06];
    const ZIP64_LOCATOR_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x06, 0x07];

    let file_bytes = reader
        .seek(SeekFrom::End(0))
        .map_err(|err| format!("Failed to inspect library-transfer archive: {err}"))?;
    if file_bytes < ZIP_END_BYTES as u64 {
        return Err("Library-transfer archive is missing its central directory".into());
    }

    let tail_bytes = file_bytes.min(ZIP_END_SEARCH_BYTES as u64) as usize;
    reader
        .seek(SeekFrom::End(-(tail_bytes as i64)))
        .map_err(|err| format!("Failed to inspect library-transfer archive: {err}"))?;
    let mut tail = vec![0; tail_bytes];
    reader
        .read_exact(&mut tail)
        .map_err(|err| format!("Failed to inspect library-transfer archive: {err}"))?;

    let mut end_offsets = (0..=tail.len() - ZIP_END_BYTES).filter(|&offset| {
        tail[offset..offset + 4] == END_SIGNATURE
            && offset + ZIP_END_BYTES + read_u16(&tail, offset + 20) as usize <= tail.len()
    });
    let end_offset = end_offsets
        .next()
        .ok_or_else(|| "Library-transfer archive is missing its central directory".to_string())?;
    if end_offsets.next().is_some() {
        return Err("Library-transfer archive has ambiguous end records".into());
    }
    if end_offset + ZIP_END_BYTES + read_u16(&tail, end_offset + 20) as usize != tail.len() {
        return Err("Library-transfer archive has trailing data".into());
    }
    let end_position = file_bytes - tail_bytes as u64 + end_offset as u64;

    let is_zip64 = read_u16(&tail, end_offset + 10) == u16::MAX
        || read_u32(&tail, end_offset + 12) == u32::MAX
        || read_u32(&tail, end_offset + 16) == u32::MAX;
    let (entries, directory_bytes, directory_position, directory_end) = if is_zip64 {
        if end_offset < ZIP64_LOCATOR_BYTES
            || tail[end_offset - ZIP64_LOCATOR_BYTES..end_offset - ZIP64_LOCATOR_BYTES + 4]
                != ZIP64_LOCATOR_SIGNATURE
        {
            return Err("Library-transfer ZIP64 locator is missing".into());
        }
        let locator = &tail[end_offset - ZIP64_LOCATOR_BYTES..end_offset];
        if read_u32(locator, 4) != 0 || read_u32(locator, 16) != 1 {
            return Err("Multi-disk library-transfer archives are not supported".into());
        }
        let zip64_position = read_u64(locator, 8);
        if zip64_position
            .checked_add(ZIP64_END_BYTES as u64)
            .is_none_or(|end| end != end_position - ZIP64_LOCATOR_BYTES as u64)
        {
            return Err("Library-transfer ZIP64 metadata is invalid".into());
        }
        reader
            .seek(SeekFrom::Start(zip64_position))
            .map_err(|err| format!("Failed to inspect library-transfer ZIP64 metadata: {err}"))?;
        let mut zip64 = [0; ZIP64_END_BYTES];
        reader
            .read_exact(&mut zip64)
            .map_err(|err| format!("Failed to inspect library-transfer ZIP64 metadata: {err}"))?;
        if zip64[..4] != ZIP64_END_SIGNATURE
            || read_u64(&zip64, 4) != 44
            || read_u32(&zip64, 16) != 0
            || read_u32(&zip64, 20) != 0
            || read_u64(&zip64, 24) != read_u64(&zip64, 32)
        {
            return Err("Library-transfer ZIP64 metadata is invalid".into());
        }
        (
            read_u64(&zip64, 32),
            read_u64(&zip64, 40),
            read_u64(&zip64, 48),
            zip64_position,
        )
    } else {
        if read_u16(&tail, end_offset + 4) != 0
            || read_u16(&tail, end_offset + 6) != 0
            || read_u16(&tail, end_offset + 8) != read_u16(&tail, end_offset + 10)
        {
            return Err("Multi-disk library-transfer archives are not supported".into());
        }
        (
            read_u16(&tail, end_offset + 10) as u64,
            read_u32(&tail, end_offset + 12) as u64,
            read_u32(&tail, end_offset + 16) as u64,
            end_position,
        )
    };
    validate_central_directory_limits(entries, directory_bytes)?;
    if directory_position.checked_add(directory_bytes) != Some(directory_end) {
        return Err("Library-transfer archive directory bounds are invalid".into());
    }
    // ZIP 9 trusts entry lengths rather than the advertised directory byte count.
    let mut position = directory_position;
    for _ in 0..entries {
        if directory_end.saturating_sub(position) < 46 {
            return Err("Library-transfer archive directory is truncated".into());
        }
        reader
            .seek(SeekFrom::Start(position))
            .map_err(|err| format!("Failed to inspect library-transfer directory: {err}"))?;
        let mut header = [0; 46];
        reader
            .read_exact(&mut header)
            .map_err(|err| format!("Failed to inspect library-transfer directory: {err}"))?;
        if header[..4] != [0x50, 0x4b, 0x01, 0x02] {
            return Err("Library-transfer archive directory header is invalid".into());
        }
        position += 46
            + read_u16(&header, 28) as u64
            + read_u16(&header, 30) as u64
            + read_u16(&header, 32) as u64;
        if position > directory_end {
            return Err("Library-transfer archive entry exceeds directory bounds".into());
        }
    }
    if position != directory_end {
        return Err("Library-transfer archive directory count is inconsistent".into());
    }

    reader
        .rewind()
        .map_err(|err| format!("Failed to rewind library-transfer archive: {err}"))?;
    Ok(entries)
}

pub(super) fn open_archive<R: Read + Seek>(mut reader: R) -> Result<ZipArchive<R>, String> {
    let entries = preflight_archive(&mut reader)?;
    let mut archive = ZipArchive::with_config(
        Config {
            archive_offset: ArchiveOffset::Known(0),
        },
        reader,
    )
    .map_err(|err| format!("Selected file is not a valid Papercut library: {err}"))?;
    // ZIP 9 collapses duplicate names; compare with the original directory count before import.
    if archive.len() as u64 != entries {
        return Err(
            "Library-transfer archive contains duplicate entries or inconsistent metadata".into(),
        );
    }
    archive
        .validate_header_consistency()
        .map_err(|err| format!("Library-transfer archive is inconsistent: {err}"))?;
    Ok(archive)
}

fn validate_central_directory_limits(entries: u64, bytes: u64) -> Result<(), String> {
    if entries > MAX_ARCHIVE_ENTRIES {
        return Err(format!(
            "Library-transfer archive contains more than {MAX_ARCHIVE_ENTRIES} entries"
        ));
    }
    if bytes > MAX_CENTRAL_DIRECTORY_BYTES {
        return Err("Library-transfer archive directory is too large".into());
    }
    Ok(())
}

fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(
        bytes[offset..offset + 2]
            .try_into()
            .expect("bounded ZIP field"),
    )
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("bounded ZIP field"),
    )
}

fn read_u64(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("bounded ZIP field"),
    )
}

/// Read and validate the manifest and exact archive entry set before any target
/// storage is mutated. Payload contents are checksum-verified per document later.
pub(super) fn read_manifest<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<TransferManifest, String> {
    let manifest = {
        let mut entry = archive
            .by_name(MANIFEST_PATH)
            .map_err(|_| "Library-transfer package is missing manifest.json".to_string())?;
        if entry.is_dir() || entry.size() > MAX_MANIFEST_BYTES {
            return Err("Library-transfer manifest is invalid or too large".into());
        }
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut bytes)
            .map_err(|err| format!("Failed to read library-transfer manifest: {err}"))?;
        serde_json::from_slice::<TransferManifest>(&bytes)
            .map_err(|err| format!("Failed to parse library-transfer manifest: {err}"))?
    };
    validate_manifest(&manifest)?;
    validate_archive_entries(archive, &manifest)?;
    Ok(manifest)
}

/// Read one exact manifest-owned payload with both decompressed-size and digest checks.
pub(super) fn read_document_source<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    document: &TransferDocument,
) -> Result<Vec<u8>, String> {
    read_payload(
        archive,
        &document.source_path,
        document.source_bytes,
        &document.source_sha256,
    )
}

pub(super) fn read_document_asset<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    asset: &TransferDocumentAsset,
) -> Result<Vec<u8>, String> {
    read_payload(archive, &asset.path, asset.bytes, &asset.sha256)
}

/// Enforce the validated manifest size on both the ZIP declaration and decompressed stream.
pub(super) fn read_payload<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    path: &str,
    size: u64,
    sha256: &str,
) -> Result<Vec<u8>, String> {
    let entry = archive
        .by_name(path)
        .map_err(|_| format!("Library-transfer payload is missing: {path}"))?;
    if entry.is_dir() || entry.size() != size {
        return Err(format!(
            "Library-transfer payload size does not match: {path}"
        ));
    }
    let mut bytes = Vec::with_capacity(size as usize);
    entry
        .take(size + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Failed to read {path}: {err}"))?;
    if bytes.len() as u64 != size || format!("{:x}", Sha256::digest(&bytes)) != sha256 {
        return Err(format!(
            "Library-transfer payload checksum does not match: {path}"
        ));
    }
    Ok(bytes)
}

/// Stream one declared binary payload to a staged path while enforcing its
/// decompressed size and checksum. No archive pathname is ever extracted.
pub(super) fn copy_audiobook_file<R: Read + Seek, W: Write>(
    archive: &mut ZipArchive<R>,
    file: &TransferAudiobookFile,
    target: &mut W,
) -> Result<(), String> {
    let mut entry = archive
        .by_name(&file.path)
        .map_err(|_| format!("Library-transfer payload is missing: {}", file.path))?;
    if entry.is_dir() || entry.size() != file.bytes {
        return Err(format!(
            "Library-transfer payload size does not match: {}",
            file.path
        ));
    }
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = entry
            .read(&mut buffer)
            .map_err(|err| format!("Failed to read {}: {err}", file.path))?;
        if read == 0 {
            break;
        }
        target
            .write_all(&buffer[..read])
            .map_err(|err| format!("Failed to restore {}: {err}", file.path))?;
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    if total != file.bytes || format!("{:x}", hasher.finalize()) != file.sha256 {
        return Err(format!(
            "Library-transfer payload checksum does not match: {}",
            file.path
        ));
    }
    Ok(())
}

/// Enforce package bounds and referential integrity before export or import.
/// Archive entry validation remains separate because export has no ZIP to read.
fn validate_manifest(manifest: &TransferManifest) -> Result<(), String> {
    if manifest.kind != PACKAGE_KIND
        || !matches!(
            manifest.schema_version,
            DOCUMENTS_ONLY_PACKAGE_VERSION
                | AUDIOBOOK_PACKAGE_VERSION
                | PDF_PACKAGE_VERSION
                | IMAGE_PACKAGE_VERSION
                | AUDIOBOOK_OUTLINE_VERSION
                | DRAFT_PACKAGE_VERSION
                | OUTLINE_PACKAGE_VERSION
        )
    {
        return Err(format!(
            "Unsupported library-transfer package {:?} version {}",
            manifest.kind, manifest.schema_version
        ));
    }
    if manifest.documents.is_empty() && manifest.audiobooks.is_empty() {
        return Err("Library-transfer package contains no content".into());
    }
    if manifest.schema_version == DOCUMENTS_ONLY_PACKAGE_VERSION && !manifest.audiobooks.is_empty()
    {
        return Err("Library-transfer package version 1 cannot contain audiobooks".into());
    }
    if manifest.documents.len() > MAX_DOCUMENTS {
        return Err(format!(
            "Library-transfer package contains more than {MAX_DOCUMENTS} documents"
        ));
    }
    if manifest.organization.folders.len() > MAX_FOLDERS {
        return Err("Library-transfer package contains too many folders".into());
    }

    let mut document_ids = HashSet::new();
    let mut source_paths = HashSet::new();
    let mut total_source_bytes = 0u64;
    for document in &manifest.documents {
        validate_hex_id(&document.id, "document")?;
        if !document_ids.insert(document.id.as_str()) {
            return Err(format!(
                "Duplicate transferred document id: {}",
                document.id
            ));
        }
        if manifest.schema_version < PDF_PACKAGE_VERSION && document.source_kind != "html" {
            return Err("Library-transfer package versions 1 and 2 cannot contain PDFs".into());
        }
        if manifest.schema_version < IMAGE_PACKAGE_VERSION && !document.assets.is_empty() {
            return Err(
                "Library-transfer package versions 1 through 3 cannot contain document assets"
                    .into(),
            );
        }
        let valid_source = matches!(
            (document.format.as_str(), document.source_kind.as_str()),
            ("html" | "epub" | "txt" | "markdown", "html") | ("pdf", "pdf")
        );
        if !valid_source {
            return Err(format!(
                "Unsupported transferred document format/source pair: {}/{}",
                document.format, document.source_kind
            ));
        }
        let expected_path = document_source_path(&document.id, &document.source_kind);
        if document.source_path != expected_path
            || !source_paths.insert(document.source_path.as_str())
        {
            return Err(format!(
                "Invalid transferred document path: {}",
                document.source_path
            ));
        }
        if document.imported_at_ms > i64::MAX as u64 {
            return Err("Transferred document timestamp is invalid".into());
        }
        if document.original_bytes > i64::MAX as u64 {
            return Err("Transferred document byte count is invalid".into());
        }
        if document.source_bytes == 0 || document.source_bytes > MAX_DOCUMENT_SOURCE_BYTES {
            return Err(format!(
                "Transferred document payload is too large: {}",
                document.title
            ));
        }
        validate_sha256(&document.source_sha256)?;
        total_source_bytes = total_source_bytes
            .checked_add(document.source_bytes)
            .ok_or_else(|| "Library-transfer package is too large".to_string())?;
        if manifest.schema_version < DRAFT_PACKAGE_VERSION
            && (document.translation.is_some() || document.original_size.is_some())
        {
            return Err("Translation payloads require library package version 6".into());
        }
        if let Some(draft) = &document.translation {
            draft.validate(&document.id)?;
            if document.format != "html" || document.original_size.is_some() {
                return Err("Invalid translated reader declaration".into());
            }
        }
        if let Some(bytes) = document.original_size {
            let limit = match document.format.as_str() {
                "epub" => crate::document_uploads::MAX_EPUB_UPLOAD_BYTES,
                "html" => crate::document_uploads::MAX_UPLOAD_BYTES,
                _ => return Err("Unsupported original file format".into()),
            };
            validate_sha256(&document.id)?;
            if bytes == 0 || bytes > limit || bytes != document.original_bytes {
                return Err("Invalid original file size".into());
            }
            total_source_bytes = total_source_bytes
                .checked_add(bytes)
                .ok_or("Library-transfer package is too large")?;
        }
        if let Some(outline) = &document.outline {
            if manifest.schema_version < OUTLINE_PACKAGE_VERSION
                || document.format != "epub"
                || outline.bytes == 0
                || outline.bytes > crate::document_uploads::MAX_OUTLINE_BYTES as u64
            {
                return Err("Invalid transferred EPUB outline declaration".into());
            }
            validate_sha256(&outline.sha256)?;
            total_source_bytes = total_source_bytes
                .checked_add(outline.bytes)
                .ok_or("Library-transfer package is too large")?;
        }
        if total_source_bytes > MAX_PACKAGE_BYTES {
            return Err("Library-transfer package expands beyond the supported size".into());
        }
        if !document.assets.is_empty()
            && document.format != "epub"
            && document.translation.is_none()
        {
            return Err(
                "Only transferred EPUBs and translation drafts can contain reader images".into(),
            );
        }
        if document.assets.len() > MAX_DOCUMENT_ASSETS {
            return Err(format!(
                "Transferred document contains too many reader images: {}",
                document.title
            ));
        }
        let mut document_asset_bytes = 0u64;
        let mut file_names = HashSet::new();
        for asset in &document.assets {
            let expected_path = document_asset_path(&document.id, &asset.file_name);
            if !is_reader_asset_file_name(&asset.file_name)
                || asset.path != expected_path
                || !file_names.insert(asset.file_name.as_str())
                || !source_paths.insert(asset.path.as_str())
                || asset.bytes == 0
                || asset.bytes > MAX_DOCUMENT_ASSET_BYTES
            {
                return Err(format!("Invalid transferred reader image: {}", asset.path));
            }
            validate_sha256(&asset.sha256)?;
            document_asset_bytes = document_asset_bytes
                .checked_add(asset.bytes)
                .ok_or_else(|| "Transferred document reader images are too large".to_string())?;
            if document_asset_bytes > MAX_DOCUMENT_ASSETS_BYTES {
                return Err(format!(
                    "Transferred document reader images are too large: {}",
                    document.title
                ));
            }
            total_source_bytes = total_source_bytes
                .checked_add(asset.bytes)
                .ok_or_else(|| "Library-transfer package is too large".to_string())?;
            if total_source_bytes > MAX_PACKAGE_BYTES {
                return Err("Library-transfer package expands beyond the supported size".into());
            }
        }
    }

    validate_organization(&manifest.organization, &document_ids)?;
    validate_audiobooks(
        &manifest.audiobooks,
        manifest.schema_version,
        &mut total_source_bytes,
    )
}

/// Validate the exact canonical audiobook file set without interpreting native
/// manifest JSON; the native registry performs that semantic check after staging.
fn validate_audiobooks(
    audiobooks: &[TransferAudiobook],
    version: u32,
    total_payload_bytes: &mut u64,
) -> Result<(), String> {
    if audiobooks.len() > MAX_AUDIOBOOKS {
        return Err(format!(
            "Library-transfer package contains more than {MAX_AUDIOBOOKS} audiobooks"
        ));
    }
    let mut ids = HashSet::new();
    let mut paths = HashSet::new();
    let mut file_count = 0usize;
    for audiobook in audiobooks {
        if audiobook.id.is_empty()
            || audiobook.id.len() > 4096
            || audiobook.id.chars().any(char::is_control)
            || !ids.insert(audiobook.id.as_str())
        {
            return Err("Transferred audiobook id is invalid or duplicated".into());
        }
        validate_hex_id(&audiobook.storage_key, "audiobook storage")?;
        if audiobook.storage_key.len() != 16 || audiobook.title.trim().is_empty() {
            return Err("Transferred audiobook metadata is invalid".into());
        }
        let mut relative_paths = HashSet::new();
        let mut has_manifest = false;
        let mut has_chunk = false;
        let mut has_source = false;
        for file in &audiobook.files {
            file_count += 1;
            if file_count > MAX_AUDIOBOOK_FILES {
                return Err("Library-transfer package contains too many audiobook files".into());
            }
            let valid_relative = file.relative_path == "manifest.json"
                || file.relative_path == "source/source.html"
                || file.relative_path == "source/metadata.json"
                || (version >= AUDIOBOOK_OUTLINE_VERSION
                    && file.relative_path == "source/outline.json")
                || is_canonical_chunk_path(&file.relative_path);
            let expected_path = audiobook_file_path(&audiobook.storage_key, &file.relative_path);
            if !valid_relative
                || file.path != expected_path
                || !relative_paths.insert(file.relative_path.as_str())
                || !paths.insert(file.path.as_str())
                || file.bytes == 0
            {
                return Err(format!("Invalid transferred audiobook path: {}", file.path));
            }
            let exceeds_role_limit = (file.relative_path == "manifest.json"
                && file.bytes > MAX_NATIVE_AUDIOBOOK_MANIFEST_BYTES)
                || (file.relative_path == "source/source.html"
                    && file.bytes > MAX_IMPORTED_AUDIOBOOK_SOURCE_BYTES)
                || (file.relative_path == "source/outline.json"
                    && file.bytes > crate::document_uploads::MAX_OUTLINE_BYTES as u64)
                || (file.relative_path == "source/metadata.json"
                    && file.bytes > MAX_IMPORTED_AUDIOBOOK_METADATA_BYTES);
            if exceeds_role_limit {
                return Err(format!(
                    "Transferred audiobook payload is too large: {}",
                    file.path
                ));
            }
            has_manifest |= file.relative_path == "manifest.json";
            has_chunk |= file.relative_path.starts_with("chunks/");
            has_source |= file.relative_path == "source/source.html";
            validate_sha256(&file.sha256)?;
            *total_payload_bytes = total_payload_bytes
                .checked_add(file.bytes)
                .ok_or_else(|| "Library-transfer package is too large".to_string())?;
            if *total_payload_bytes > MAX_PACKAGE_BYTES {
                return Err("Library-transfer package expands beyond the supported size".into());
            }
        }
        let has_source_metadata = relative_paths.contains("source/metadata.json")
            || relative_paths.contains("source/outline.json");
        if !has_manifest || !has_chunk || (has_source_metadata && !has_source) {
            return Err(format!(
                "Transferred audiobook payload is incomplete: {}",
                audiobook.title
            ));
        }
    }
    Ok(())
}

/// Accept exactly one normal filename below `chunks`; rejecting both separator
/// forms keeps validation identical on Unix and Windows hosts.
fn is_canonical_chunk_path(relative_path: &str) -> bool {
    let Some(file_name) = relative_path.strip_prefix("chunks/") else {
        return false;
    };
    if file_name.is_empty()
        || !file_name.ends_with(".wav")
        || file_name.contains(['/', '\\'])
        || file_name.chars().any(char::is_control)
    {
        return false;
    }
    let mut components = Path::new(file_name).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

/// Validate the folder graph and document placements without trusting order in
/// the manifest; parents may appear before or after their children.
fn validate_organization(
    organization: &TransferOrganization,
    document_ids: &HashSet<&str>,
) -> Result<(), String> {
    let mut folders = HashMap::new();
    for folder in &organization.folders {
        validate_hex_id(&folder.id, "folder")?;
        if folder.name.trim().is_empty() || folder.name.chars().count() > MAX_FOLDER_NAME_CHARS {
            return Err("Transferred folder name is invalid".into());
        }
        if folder.depth > MAX_FOLDER_DEPTH || folders.insert(folder.id.as_str(), folder).is_some() {
            return Err(format!(
                "Transferred folder metadata is invalid: {}",
                folder.name
            ));
        }
    }

    let mut sibling_names = HashSet::new();
    for folder in organization.folders.iter() {
        let expected_depth = match folder.parent_id.as_deref() {
            Some(parent_id) => {
                let parent = folders.get(parent_id).ok_or_else(|| {
                    format!("Transferred folder parent is missing: {}", folder.name)
                })?;
                parent.depth + 1
            }
            None => 0,
        };
        if expected_depth != folder.depth {
            return Err(format!(
                "Transferred folder depth is invalid: {}",
                folder.name
            ));
        }
        let sibling_key = (
            folder.parent_id.as_deref().unwrap_or_default(),
            folder.name.to_lowercase(),
        );
        if !sibling_names.insert(sibling_key) {
            return Err(format!(
                "Duplicate transferred folder name: {}",
                folder.name
            ));
        }
    }

    let mut located_documents = HashSet::new();
    for location in &organization.document_locations {
        if !document_ids.contains(location.document_id.as_str())
            || !located_documents.insert(location.document_id.as_str())
        {
            return Err("Transferred document placement is invalid".into());
        }
        if let Some(folder_id) = location.folder_id.as_deref() {
            if !folders.contains_key(folder_id) {
                return Err("Transferred document folder is missing".into());
            }
        }
    }
    Ok(())
}

/// Reject duplicate and unmanifested entries rather than delegating extraction
/// to ZIP paths, closing traversal and hidden-payload classes of archive bugs.
fn validate_archive_entries<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    manifest: &TransferManifest,
) -> Result<(), String> {
    let outline_paths: Vec<_> = manifest
        .documents
        .iter()
        .filter(|d| d.outline.is_some())
        .map(|d| document_outline_path(&d.id))
        .collect();
    let mut expected: HashSet<&str> = manifest
        .documents
        .iter()
        .map(|document| document.source_path.as_str())
        .collect();
    expected.extend(
        manifest
            .documents
            .iter()
            .flat_map(|document| document.assets.iter().map(|asset| asset.path.as_str())),
    );
    expected.extend(
        manifest
            .audiobooks
            .iter()
            .flat_map(|audiobook| audiobook.files.iter().map(|file| file.path.as_str())),
    );
    let original_paths: Vec<_> = manifest
        .documents
        .iter()
        .filter(|d| d.original_size.is_some())
        .map(|d| document_original_path(&d.id))
        .collect();
    expected.extend(original_paths.iter().map(String::as_str));
    expected.extend(outline_paths.iter().map(String::as_str));
    expected.insert(MANIFEST_PATH);
    let mut seen = HashSet::new();
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|err| format!("Failed to inspect library-transfer archive: {err}"))?;
        let name = entry
            .name()
            .map_err(|err| format!("Invalid library-transfer archive filename: {err}"))?
            .into_owned();
        if entry.is_dir() || !expected.contains(name.as_str()) || !seen.insert(name.clone()) {
            return Err(format!("Unexpected library-transfer archive entry: {name}"));
        }
    }
    if seen.len() != expected.len() {
        return Err("Library-transfer package is missing a required payload".into());
    }
    Ok(())
}

fn validate_hex_id(id: &str, label: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 128 || !id.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(format!("Transferred {label} id is invalid"));
    }
    Ok(())
}

fn validate_sha256(value: &str) -> Result<(), String> {
    if value.len() != 64 || !value.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err("Transferred document checksum is invalid".into());
    }
    Ok(())
}

fn zip_write_err(err: zip::result::ZipError) -> String {
    format!("Failed to write library-transfer package: {err}")
}

#[cfg(test)]
mod tests {
    use std::io::{self, Cursor, Seek, SeekFrom, Write};

    use super::*;

    #[test]
    fn hashing_checks_cancellation_between_chunks() {
        let checks = std::cell::Cell::new(0);
        let mut reader = Cursor::new(vec![1; 256 * 1024]);
        let error = sha256_reader(&mut reader, &|| {
            checks.set(checks.get() + 1);
            if checks.get() == 2 {
                return Err("cancelled".into());
            }
            Ok(())
        })
        .unwrap_err();
        assert_eq!(error, "cancelled");
        assert_eq!(reader.position(), 64 * 1024);
    }

    #[test]
    fn writing_checks_cancellation_during_a_payload() {
        let source = vec![1; 256 * 1024];
        let manifest = test_manifest(&source);
        let checks = std::cell::Cell::new(0);
        let error = write_package(
            Cursor::new(Vec::new()),
            &manifest,
            &|| {
                checks.set(checks.get() + 1);
                if checks.get() == 4 {
                    return Err("cancelled after first payload buffer".into());
                }
                Ok(())
            },
            |_| Ok(Box::new(Cursor::new(source.clone()))),
        )
        .unwrap_err();
        assert_eq!(error, "cancelled after first payload buffer");
    }

    /// Accepts every ZIP write but exposes an error only at the final flush,
    /// matching the storage failure that `BufWriter::drop` would otherwise hide.
    struct FlushFailWriter(Cursor<Vec<u8>>);

    #[derive(Debug)]
    struct ReadBudget(Cursor<Vec<u8>>, usize);

    impl Read for ReadBudget {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if buffer.len() > self.1 {
                return Err(io::Error::other("metadata read budget exceeded"));
            }
            let read = self.0.read(buffer)?;
            self.1 -= read;
            Ok(read)
        }
    }

    impl Seek for ReadBudget {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.0.seek(position)
        }
    }

    impl Write for FlushFailWriter {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            self.0.write(buffer)
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("simulated flush failure"))
        }
    }

    impl Seek for FlushFailWriter {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.0.seek(position)
        }
    }

    // Fixed vectors from zip 0.6.6, so reader compatibility does not depend on the current writer.
    #[test]
    fn patched_reader_accepts_legacy_stored_and_deflated_unicode_payloads() {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        let legacy_archives = [
            concat!(
                "UEsDBBQAAAAAAAAAIQBYPm3WKAAAACgAAAALAAAAc2FtcGxlLmh0bWw8cD5BcmNoaXZlIGNvbXBhdGliaWxpdHk6INmF2LHY",
                "rdio2Kc8L3A+UEsBAi4DFAAAAAAAAAAhAFg+bdYoAAAAKAAAAAsAAAAAAAAAAAAAAKSBAAAAAHNhbXBsZS5odG1sUEsFBgAA",
                "AAABAAEAOQAAAFEAAAAAAA==",
            ),
            concat!(
                "UEsDBBQAAAAIAAAAIQBYPm3WKwAAACgAAAALAAAAc2FtcGxlLmh0bWyzKbBzLErOyCxLVUjOzy1ILMlMyszJLKm0UrjZemPj",
                "jbU3VtxYbqNfYAcAUEsBAi4DFAAAAAgAAAAhAFg+bdYrAAAAKAAAAAsAAAAAAAAAAAAAAKSBAAAAAHNhbXBsZS5odG1sUEsF",
                "BgAAAAABAAEAOQAAAFQAAAAAAA==",
            ),
        ];
        for encoded in legacy_archives {
            let bytes = STANDARD.decode(encoded).unwrap();
            let mut archive =
                open_archive(Cursor::new(bytes)).expect("legacy ZIP remains readable");
            let mut source = String::new();
            archive
                .by_name("sample.html")
                .unwrap()
                .read_to_string(&mut source)
                .unwrap();
            assert_eq!(source, "<p>Archive compatibility: مرحبا</p>");
        }
    }

    #[test]
    fn package_accepts_streamed_unicode_entries_with_data_descriptors() {
        let mut writer = ZipWriter::new_stream(Vec::new());
        writer
            .start_file(
                "مرحبا.html",
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
            )
            .unwrap();
        writer.write_all("<p>مرحبا</p>".as_bytes()).unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        assert_ne!(read_u16(&bytes, 6) & 8, 0, "fixture uses a data descriptor");
        let mut archive = open_archive(Cursor::new(bytes)).expect("valid streamed ZIP");
        let mut text = String::new();
        archive
            .by_name("مرحبا.html")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "<p>مرحبا</p>");
    }

    #[test]
    fn package_rejects_inconsistent_local_headers_before_import() {
        let original = package_directory_fixture(2, false, b"");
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
            assert!(
                open_archive(Cursor::new(bytes))
                    .expect_err(field)
                    .contains("header inconsistency"),
                "{field} must be checked before manifest or payload import"
            );
        }
    }

    #[test]
    fn package_rejects_payloads_overlapping_the_central_directory() {
        let mut bytes = package_directory_fixture(2, false, b"");
        let directory = read_u32(&bytes, bytes.len() - ZIP_END_BYTES + 16) as usize;
        let payload = 30 + read_u16(&bytes, 26) as usize + read_u16(&bytes, 28) as usize;
        let size = (directory - payload + 1) as u32;
        // Both headers agree, but the advertised payload extends into the directory.
        bytes[18..22].copy_from_slice(&size.to_le_bytes());
        bytes[directory + 20..directory + 24].copy_from_slice(&size.to_le_bytes());
        assert!(open_archive(Cursor::new(bytes))
            .unwrap_err()
            .contains("overlapping entries"));
    }

    #[test]
    fn duplicate_archive_names_are_rejected_before_the_reader_can_hide_them() {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        let bytes = STANDARD.decode(concat!(
                "UEsDBBQAAAAIAAAAIQDl1F0/BQAAAAMAAAAJAAAAc2FtZS5odG1sy89JAQBQSwMEFAAAAAgAAAAhAEVE42sFAAAAAwAAAAkA",
                "AABzYW1lLmh0bWzLSy0HAFBLAQIuAxQAAAAIAAAAIQDl1F0/BQAAAAMAAAAJAAAAAAAAAAAAAACkgQAAAABzYW1lLmh0bWxQ",
                "SwECLgMUAAAACAAAACEARUTjawUAAAADAAAACQAAAAAAAAAAAAAApIEsAAAAc2FtZS5odG1sUEsFBgAAAAACAAIAbgAAAFgA",
                "AAAAAA==",
            )).unwrap();
        assert_eq!(ZipArchive::new(Cursor::new(&bytes)).unwrap().len(), 1);
        assert!(open_archive(Cursor::new(bytes))
            .unwrap_err()
            .contains("duplicate entries"));
    }

    #[test]
    fn package_round_trip_validates_manifest_entries_and_checksum() {
        let source = b"<html><title>Test</title><body><p>Hello</p></body></html>".to_vec();
        let manifest = test_manifest(&source);
        let mut bytes = Cursor::new(Vec::new());
        write_package(&mut bytes, &manifest, &|| Ok(()), |_| {
            Ok(Box::new(Cursor::new(source.clone())))
        })
        .expect("write package");

        bytes.set_position(0);
        let mut archive = open_archive(bytes).expect("open package");
        let restored_manifest = read_manifest(&mut archive).expect("read manifest");
        let restored = read_document_source(&mut archive, &restored_manifest.documents[0])
            .expect("read source");

        assert_eq!(restored, source);
    }

    #[test]
    fn v5_rejects_original_and_translation_fields_independently() {
        let mut manifest = test_manifest(b"<p>Reader</p>");
        manifest.schema_version = OUTLINE_PACKAGE_VERSION;
        manifest.documents[0].original_size = Some(manifest.documents[0].original_bytes);
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("version 6"));
        manifest.documents[0].original_size = None;
        manifest.documents[0].id = "f8e92353e937f4d4".into();
        manifest.documents[0].source_path = document_source_path(&manifest.documents[0].id, "html");
        manifest.documents[0].translation = Some(
            serde_json::from_value(serde_json::json!({
                "sourceUrl":"/uploads/abcd.html", "title":"English", "sourceLanguage":"fr",
                "targetLanguage":"en", "modelId":"model", "engineId":"engine",
                "qualityMode":"balanced", "settings":"{}", "createdAtMs":1, "updatedAtMs":1
            }))
            .unwrap(),
        );
        assert!(validate_manifest(&manifest)
            .unwrap_err()
            .contains("version 6"));
        manifest.schema_version = DRAFT_PACKAGE_VERSION;
        validate_manifest(&manifest).unwrap();
    }

    #[test]
    fn damaged_original_fails_before_install_or_backfill() {
        use super::super::{list_uploads, restore_document, test_support::library, upload_dir};
        let root = tempfile::tempdir().unwrap();
        let recipient = library(root.path());
        let source = b"<p>Good reader</p>";
        let mut manifest = test_manifest(source);
        manifest.schema_version = DRAFT_PACKAGE_VERSION;
        let document = &mut manifest.documents[0];
        document.id = format!("{:x}", Sha256::digest(source));
        document.source_path = document_source_path(&document.id, "html");
        document.original_size = Some(source.len() as u64);
        let original_path = document_original_path(&document.id);
        // A normal ZIP with correct sizes and CRCs, but different original bytes.
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        for (name, bytes) in [
            (MANIFEST_PATH, serde_json::to_vec(&manifest).unwrap()),
            (manifest.documents[0].source_path.as_str(), source.to_vec()),
            (&original_path, b"<p>Fake reader</p>".to_vec()),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(&bytes).unwrap();
        }
        let mut archive = open_archive(zip.finish().unwrap()).unwrap();
        let incoming = read_manifest(&mut archive).unwrap();
        let document = &incoming.documents[0];
        let dir = upload_dir(recipient.handle(), &document.id).unwrap();
        let missing = HashSet::new();
        let fresh_error =
            restore_document(recipient.handle(), &mut archive, document, &missing).unwrap_err();
        assert!(fresh_error.contains("checksum") && fresh_error.contains(&original_path));
        assert!(list_uploads(recipient.handle()).unwrap().is_empty());
        assert!(!dir.exists());

        // The same recipient now has a reader-only import eligible for backfill.
        manifest.documents[0].original_size = None;
        assert!(restore_document(
            recipient.handle(),
            &mut archive,
            &manifest.documents[0],
            &missing
        )
        .unwrap());
        let reader = std::fs::read(dir.join("source.html")).unwrap();
        let present = HashSet::from([document.id.clone()]);
        assert_eq!(
            restore_document(recipient.handle(), &mut archive, document, &present).unwrap_err(),
            fresh_error
        );
        assert!(!dir.join(crate::document_uploads::original::FILE).exists());
        assert_eq!(std::fs::read(dir.join("source.html")).unwrap(), reader);
        assert_eq!(list_uploads(recipient.handle()).unwrap().len(), 1);
    }

    #[test]
    fn package_reports_final_flush_failure() {
        let source = b"<p>Hello</p>".to_vec();
        let manifest = test_manifest(&source);

        let error = write_package(
            FlushFailWriter(Cursor::new(Vec::new())),
            &manifest,
            &|| Ok(()),
            |_| Ok(Box::new(Cursor::new(source.clone()))),
        )
        .expect_err("final flush failure");

        assert!(error.contains("Failed to flush library-transfer package"));
    }

    #[test]
    fn package_preflight_bounds_standard_and_zip64_directory_metadata() {
        let mut oversized_directory =
            Cursor::new(zip_end(1, (MAX_CENTRAL_DIRECTORY_BYTES + 1) as u32));
        assert!(preflight_archive(&mut oversized_directory)
            .expect_err("oversized central directory")
            .contains("directory is too large"));

        let mut too_many_entries = Cursor::new(zip64_end(MAX_ARCHIVE_ENTRIES + 1, 0));
        assert!(preflight_archive(&mut too_many_entries)
            .expect_err("too many ZIP64 entries")
            .contains("more than"));

        let mut empty_zip64 = Cursor::new(zip64_end(0, 0));
        preflight_archive(&mut empty_zip64).expect("bounded ZIP64 metadata");
        ZipArchive::new(empty_zip64).expect("ZIP reader accepts bounded ZIP64 metadata");
    }

    #[test]
    fn standard_zip_comment_cannot_hide_duplicate_directory_entries() {
        let mut fake_end = zip_end(2, 0);
        fake_end[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        let bytes = package_directory_fixture(3, false, &fake_end);
        assert!(preflight_archive(&mut Cursor::new(&bytes))
            .expect_err("reject before ZIP metadata allocation")
            .contains("ambiguous"));
        assert!(open_archive(Cursor::new(bytes)).is_err());
    }

    #[test]
    fn zip64_comment_cannot_hide_an_over_limit_directory() {
        let mut fake_end = zip_end(2, 0);
        fake_end[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        let bytes = package_directory_fixture(MAX_ARCHIVE_ENTRIES as usize + 1, true, &fake_end);
        assert!(preflight_archive(&mut Cursor::new(&bytes))
            .expect_err("reject before ZIP metadata allocation")
            .contains("ambiguous"));
        let mut without_comment = bytes[..bytes.len() - fake_end.len()].to_vec();
        let end = without_comment.len() - ZIP_END_BYTES;
        without_comment[end + 20..end + 22].copy_from_slice(&0u16.to_le_bytes());
        assert!(preflight_archive(&mut Cursor::new(without_comment))
            .expect_err("the real ZIP64 count exceeds the limit")
            .contains("more than"));
        assert!(
            open_archive(ReadBudget(Cursor::new(bytes), ZIP_END_SEARCH_BYTES))
                .expect_err(
                    "reject within the bounded tail read, without parsing the large directory"
                )
                .contains("ambiguous")
        );
    }

    #[test]
    fn footer_recovery_outside_the_standard_comment_window_is_rejected() {
        for zip64 in [false, true] {
            let mut comment = vec![0; u16::MAX as usize];
            let mut fake_end = zip_end(2, 0);
            fake_end[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
            fake_end[20..22].copy_from_slice(&15u16.to_le_bytes());
            let offset = comment.len() - fake_end.len();
            comment[offset..].copy_from_slice(&fake_end);
            let mut bytes = package_directory_fixture(3, zip64, &comment);
            bytes.extend_from_slice(&[0; 15]);
            // ZIP 9 also considers an older footer whose comment ends before EOF.
            assert!(open_archive(Cursor::new(bytes))
                .unwrap_err()
                .contains("ambiguous"));
        }
    }

    #[test]
    fn standard_and_zip64_packages_accept_ordinary_comments_and_payloads() {
        for zip64 in [false, true] {
            // A signature without a complete end record is ordinary comment data.
            for comment in [
                b"Archive comment: PK\x05\x06".to_vec(),
                vec![b'x'; u16::MAX as usize],
            ] {
                let bytes = package_directory_fixture(2, zip64, &comment);
                let mut archive = open_archive(Cursor::new(bytes)).expect("unambiguous package");
                let manifest = read_manifest(&mut archive).unwrap();
                assert_eq!(
                    read_document_source(&mut archive, &manifest.documents[0]).unwrap(),
                    b"<p>Synthetic archive fixture</p>"
                );
            }
        }
    }

    #[test]
    fn standard_and_zip64_directory_lengths_are_checked_before_decoding() {
        for zip64 in [false, true] {
            let original = package_directory_fixture(2, zip64, b"");
            let end = original.len() - ZIP_END_BYTES;
            let metadata = if zip64 {
                end - ZIP64_LOCATOR_BYTES - ZIP64_END_BYTES
            } else {
                end
            };
            let (count_offset, size_offset, position_offset) =
                if zip64 { (32, 40, 48) } else { (10, 12, 16) };
            let directory_position = if zip64 {
                read_u64(&original, metadata + position_offset) as usize
            } else {
                read_u32(&original, metadata + position_offset) as usize
            };

            let mut invalid_bounds = original.clone();
            invalid_bounds[metadata + size_offset] ^= 1;
            assert!(open_archive(Cursor::new(invalid_bounds))
                .unwrap_err()
                .contains("bounds"));

            let mut long_entry = original.clone();
            long_entry[directory_position + 28..directory_position + 30]
                .copy_from_slice(&u16::MAX.to_le_bytes());
            assert!(open_archive(Cursor::new(long_entry))
                .unwrap_err()
                .contains("exceeds directory bounds"));

            let mut wrong_count = original.clone();
            wrong_count[metadata + count_offset] = 1;
            wrong_count[metadata + count_offset - if zip64 { 8 } else { 2 }] = 1;
            assert!(open_archive(Cursor::new(wrong_count))
                .unwrap_err()
                .contains("count is inconsistent"));

            let mut truncated = original.clone();
            truncated[metadata + count_offset] = 3;
            truncated[metadata + count_offset - if zip64 { 8 } else { 2 }] = 3;
            assert!(open_archive(Cursor::new(truncated))
                .unwrap_err()
                .contains("truncated"));

            let mut invalid_header = original;
            invalid_header[directory_position] = 0;
            assert!(open_archive(Cursor::new(invalid_header))
                .unwrap_err()
                .contains("header is invalid"));
        }
    }

    #[test]
    fn zip64_metadata_cannot_redirect_or_expand_the_preflight() {
        let original = package_directory_fixture(2, true, b"");
        let end = original.len() - ZIP_END_BYTES;
        let locator = end - ZIP64_LOCATOR_BYTES;
        let record = locator - ZIP64_END_BYTES;
        for (offset, value) in [(locator + 8, 0u64), (record + 4, u64::MAX)] {
            let mut bytes = original.clone();
            bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            assert!(open_archive(Cursor::new(bytes))
                .unwrap_err()
                .contains("ZIP64 metadata is invalid"));
        }
        let mut no_locator = original.clone();
        no_locator[locator] = 0;
        assert!(open_archive(Cursor::new(no_locator))
            .unwrap_err()
            .contains("ZIP64 locator is missing"));

        // ZIP 9 ignores the locator without a ZIP64 sentinel in the standard footer.
        let mut no_sentinel = original;
        no_sentinel[end..].copy_from_slice(&zip_end(2, record as u32));
        assert!(open_archive(Cursor::new(no_sentinel)).is_err());
    }

    #[test]
    fn package_rejects_trailing_data_and_inferred_archive_offsets() {
        for zip64 in [false, true] {
            let original = package_directory_fixture(2, zip64, b"");
            let mut trailing = original.clone();
            trailing.extend_from_slice(b"unexpected trailing data");
            assert!(open_archive(Cursor::new(trailing))
                .unwrap_err()
                .contains("trailing data"));
            let mut prepended = b"unexpected prefix".to_vec();
            prepended.extend_from_slice(&original);
            assert!(open_archive(Cursor::new(prepended)).is_err());
        }
    }

    #[test]
    fn package_accepts_normalized_text_reader_sources() {
        let source = b"<html><body><p>Plain text</p></body></html>".to_vec();
        for format in ["txt", "markdown"] {
            let mut manifest = test_manifest(&source);
            manifest.documents[0].format = format.into();
            validate_manifest(&manifest).expect("text document manifest");
        }
    }

    #[test]
    fn package_rejects_an_unmanifested_entry() {
        let source = b"<p>Hello</p>".to_vec();
        let manifest = test_manifest(&source);
        let mut bytes = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut bytes);
            let options = SimpleFileOptions::default();
            zip.start_file(MANIFEST_PATH, options).unwrap();
            zip.write_all(&serde_json::to_vec(&manifest).unwrap())
                .unwrap();
            zip.start_file(&manifest.documents[0].source_path, options)
                .unwrap();
            zip.write_all(&source).unwrap();
            zip.start_file("../unexpected", options).unwrap();
            zip.write_all(b"nope").unwrap();
            zip.finish().unwrap();
        }

        bytes.set_position(0);
        let mut archive = ZipArchive::new(bytes).unwrap();
        assert!(read_manifest(&mut archive)
            .expect_err("unexpected entry")
            .contains("Unexpected"));
    }

    #[test]
    fn package_rejects_a_payload_checksum_mismatch() {
        let source = b"<p>Hello</p>".to_vec();
        let manifest = test_manifest(&source);
        let mut bytes = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut bytes);
            let options = SimpleFileOptions::default();
            zip.start_file(MANIFEST_PATH, options).unwrap();
            zip.write_all(&serde_json::to_vec(&manifest).unwrap())
                .unwrap();
            zip.start_file(&manifest.documents[0].source_path, options)
                .unwrap();
            zip.write_all(b"<p>Jello</p>").unwrap();
            zip.finish().unwrap();
        }

        bytes.set_position(0);
        let mut archive = ZipArchive::new(bytes).unwrap();
        let manifest = read_manifest(&mut archive).expect("valid manifest");
        assert!(read_document_source(&mut archive, &manifest.documents[0]).is_err());
    }

    #[test]
    fn package_v3_round_trips_a_canonical_pdf_source() {
        let source = b"%PDF-1.7\nfixture".to_vec();
        let mut manifest = test_manifest(&source);
        manifest.schema_version = PDF_PACKAGE_VERSION;
        let document = &mut manifest.documents[0];
        document.format = "pdf".into();
        document.source_kind = "pdf".into();
        document.source_path = document_source_path(&document.id, &document.source_kind);
        let mut bytes = Cursor::new(Vec::new());

        write_package(&mut bytes, &manifest, &|| Ok(()), |_| {
            Ok(Box::new(Cursor::new(source.clone())))
        })
        .expect("write PDF package");
        bytes.set_position(0);
        let mut archive = ZipArchive::new(bytes).expect("open PDF package");
        let restored_manifest = read_manifest(&mut archive).expect("read PDF manifest");
        assert_eq!(
            read_document_source(&mut archive, &restored_manifest.documents[0])
                .expect("read PDF source"),
            source
        );
    }

    #[test]
    fn outlines_require_v5_epub_and_a_bounded_payload() {
        let mut manifest = test_manifest(b"<p>Chapter</p>");
        assert_eq!(super::super::export_version(&manifest.documents, true), 1);
        assert_eq!(super::super::export_version(&manifest.documents, false), 4);
        manifest.documents[0].format = "epub".into();
        manifest.documents[0].outline = Some(TransferOutline {
            bytes: 10,
            sha256: "a".repeat(64),
        });
        for version in 1..=4 {
            manifest.schema_version = version;
            assert!(validate_manifest(&manifest).is_err());
        }
        manifest.schema_version = 5;
        assert!(validate_manifest(&manifest).is_ok());
        manifest.documents[0].format = "html".into();
        assert!(validate_manifest(&manifest).is_err());
        manifest.documents[0].format = "epub".into();
        for size in [0, crate::document_uploads::MAX_OUTLINE_BYTES as u64 + 1] {
            manifest.documents[0].outline.as_mut().unwrap().bytes = size;
            assert!(validate_manifest(&manifest).is_err());
        }
    }

    #[test]
    fn space_estimates_count_outline_and_images_once() {
        let manifest = test_manifest(b"1234567");
        let mut document = manifest.documents.into_iter().next().unwrap();
        document.outline = Some(TransferOutline {
            bytes: 5,
            sha256: "a".repeat(64),
        });
        document.assets.push(TransferDocumentAsset {
            file_name: "image.png".into(),
            path: "image.png".into(),
            bytes: 3,
            sha256: "b".repeat(64),
        });
        assert_eq!(
            super::super::document_storage_bytes(&document, 1).unwrap(),
            15
        );
        assert_eq!(
            super::super::document_storage_bytes(&document, 3).unwrap(),
            29
        );
    }

    #[test]
    fn package_v4_round_trips_epub_reader_images() {
        for (extension, image) in [
            ("png", b"PNG fixture".as_slice()),
            (
                "svg",
                br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#.as_slice(),
            ),
        ] {
            let file_name = format!("image-{}.{extension}", "b".repeat(64));
            let source = format!("<p><img data-papercut-asset=\"{file_name}\"></p>").into_bytes();
            let image = image.to_vec();
            let mut manifest = test_manifest(&source);
            let document = &mut manifest.documents[0];
            document.format = "epub".into();
            document.assets.push(TransferDocumentAsset {
                path: document_asset_path(&document.id, &file_name),
                file_name,
                bytes: image.len() as u64,
                sha256: format!("{:x}", Sha256::digest(&image)),
            });
            let asset_path = document.assets[0].path.clone();
            let mut bytes = Cursor::new(Vec::new());

            write_package(&mut bytes, &manifest, &|| Ok(()), |path| {
                let payload = if path == asset_path.as_str() {
                    image.clone()
                } else {
                    source.clone()
                };
                Ok(Box::new(Cursor::new(payload)))
            })
            .expect("write EPUB package");
            bytes.set_position(0);
            let mut archive = ZipArchive::new(bytes).expect("open EPUB package");
            let restored = read_manifest(&mut archive).expect("read EPUB manifest");

            assert_eq!(
                read_document_asset(&mut archive, &restored.documents[0].assets[0])
                    .expect("read image"),
                image
            );
        }
    }

    #[test]
    fn legacy_packages_cannot_smuggle_pdf_sources() {
        let source = b"%PDF-1.7\nfixture".to_vec();
        let mut manifest = test_manifest(&source);
        manifest.schema_version = AUDIOBOOK_PACKAGE_VERSION;
        let document = &mut manifest.documents[0];
        document.format = "pdf".into();
        document.source_kind = "pdf".into();
        document.source_path = document_source_path(&document.id, &document.source_kind);

        assert!(validate_manifest(&manifest)
            .expect_err("legacy PDF package")
            .contains("cannot contain PDFs"));
    }

    #[test]
    fn package_rejects_duplicate_document_ids_before_writing() {
        let source = b"<p>Hello</p>".to_vec();
        let mut manifest = test_manifest(&source);
        let mut duplicate_manifest = test_manifest(&source);
        let mut duplicate = duplicate_manifest.documents.remove(0);
        duplicate.title = "Duplicate".into();
        manifest.documents.push(duplicate);
        let mut bytes = Cursor::new(Vec::new());

        assert!(write_package(&mut bytes, &manifest, &|| Ok(()), |_| {
            Ok(Box::new(Cursor::new(source.clone())))
        })
        .expect_err("duplicate id")
        .contains("Duplicate transferred document id"));
    }

    #[test]
    fn package_round_trip_streams_optional_audiobook_files() {
        let document = b"<p>Hello</p>".to_vec();
        let native_manifest = br#"{"version":4}"#.to_vec();
        let wav = b"RIFF-test".to_vec();
        let mut manifest = test_manifest(&document);
        let storage_key = "b".repeat(16);
        manifest.audiobooks.push(TransferAudiobook {
            id: "kokoro|test".into(),
            title: "Test audio".into(),
            storage_key: storage_key.clone(),
            files: vec![
                test_audiobook_file(&storage_key, "manifest.json", &native_manifest),
                test_audiobook_file(&storage_key, "chunks/00001-test.wav", &wav),
            ],
        });
        let mut bytes = Cursor::new(Vec::new());
        write_package(&mut bytes, &manifest, &|| Ok(()), |path| {
            let payload = if path == manifest.documents[0].source_path.as_str() {
                document.clone()
            } else if path.ends_with("manifest.json") {
                native_manifest.clone()
            } else {
                wav.clone()
            };
            Ok(Box::new(Cursor::new(payload)))
        })
        .expect("write package with audiobook");

        bytes.set_position(0);
        let mut archive = ZipArchive::new(bytes).expect("open package");
        let restored = read_manifest(&mut archive).expect("read manifest");
        let mut output = Vec::new();
        copy_audiobook_file(&mut archive, &restored.audiobooks[0].files[1], &mut output)
            .expect("copy audio");
        assert_eq!(output, wav);
    }

    #[test]
    fn audiobook_outline_requires_v7_bounded_bytes_and_source_html() {
        let mut manifest = test_manifest(b"<p>Sample</p>");
        let key = "b".repeat(16);
        manifest.audiobooks.push(TransferAudiobook {
            id: "kokoro|test".into(),
            title: "Test audio".into(),
            storage_key: key.clone(),
            files: vec![
                test_audiobook_file(&key, "manifest.json", b"{}"),
                test_audiobook_file(&key, "chunks/00001-test.wav", b"RIFF"),
                test_audiobook_file(&key, "source/outline.json", b"[]"),
            ],
        });
        manifest.schema_version = AUDIOBOOK_OUTLINE_VERSION;
        assert!(validate_manifest(&manifest).is_err());
        manifest.audiobooks[0].files.push(test_audiobook_file(
            &key,
            "source/source.html",
            b"<p>Text</p>",
        ));
        assert!(validate_manifest(&manifest).is_ok());
        manifest.schema_version = DRAFT_PACKAGE_VERSION;
        assert!(validate_manifest(&manifest).is_err());
        manifest.schema_version = AUDIOBOOK_OUTLINE_VERSION;
        manifest.audiobooks[0].files[2].bytes =
            crate::document_uploads::MAX_OUTLINE_BYTES as u64 + 1;
        assert!(validate_manifest(&manifest).is_err());
    }

    #[test]
    fn package_rejects_windows_chunk_path_traversal() {
        let document = b"<p>Hello</p>".to_vec();
        let native_manifest = br#"{"version":4}"#.to_vec();
        let wav = b"RIFF-test".to_vec();
        let mut manifest = test_manifest(&document);
        let storage_key = "b".repeat(16);
        manifest.audiobooks.push(TransferAudiobook {
            id: "kokoro|test".into(),
            title: "Test audio".into(),
            storage_key: storage_key.clone(),
            files: vec![
                test_audiobook_file(&storage_key, "manifest.json", &native_manifest),
                test_audiobook_file(&storage_key, "chunks/..\\outside.wav", &wav),
            ],
        });

        let error = validate_manifest(&manifest).expect_err("backslash traversal");
        assert!(error.contains("Invalid transferred audiobook path"));
    }

    fn test_manifest(source: &[u8]) -> TransferManifest {
        let id = "a".repeat(64);
        TransferManifest {
            kind: PACKAGE_KIND.into(),
            schema_version: IMAGE_PACKAGE_VERSION,
            created_at_ms: 1,
            documents: vec![TransferDocument {
                source_path: document_source_path(&id, "html"),
                id,
                title: "Test".into(),
                original_file_name: Some("test.html".into()),
                format: "html".into(),
                source_kind: "html".into(),
                imported_at_ms: 1,
                original_bytes: source.len() as u64,
                source_bytes: source.len() as u64,
                source_sha256: format!("{:x}", Sha256::digest(source)),
                assets: Vec::new(),
                outline: None,
                original_size: None,
                translation: None,
            }],
            organization: TransferOrganization::default(),
            audiobooks: Vec::new(),
        }
    }

    fn test_audiobook_file(
        storage_key: &str,
        relative_path: &str,
        payload: &[u8],
    ) -> TransferAudiobookFile {
        TransferAudiobookFile {
            relative_path: relative_path.into(),
            path: audiobook_file_path(storage_key, relative_path),
            bytes: payload.len() as u64,
            sha256: format!("{:x}", Sha256::digest(payload)),
        }
    }

    // Repeat real directory records while keeping valid manifest, payload and checksum data.
    fn package_directory_fixture(entries: usize, zip64: bool, comment: &[u8]) -> Vec<u8> {
        let source = b"<p>Synthetic archive fixture</p>".to_vec();
        let manifest = test_manifest(&source);
        let mut original = Cursor::new(Vec::new());
        write_package(&mut original, &manifest, &|| Ok(()), |_| {
            Ok(Box::new(Cursor::new(source.clone())))
        })
        .unwrap();
        let original = original.into_inner();
        let end = original.len() - ZIP_END_BYTES;
        let directory_start = read_u32(&original, end + 16) as usize;
        let directory = &original[directory_start..end];
        let first_entry_bytes = 46
            + read_u16(directory, 28) as usize
            + read_u16(directory, 30) as usize
            + read_u16(directory, 32) as usize;
        let mut bytes = original[..directory_start].to_vec();
        bytes.extend_from_slice(&directory[..first_entry_bytes]);
        for _ in 1..entries {
            bytes.extend_from_slice(&directory[first_entry_bytes..]);
        }
        let directory_bytes = bytes.len() - directory_start;
        if zip64 {
            let zip64_position = bytes.len() as u64;
            let mut footer = zip64_end(entries as u64, directory_bytes as u64);
            footer[48..56].copy_from_slice(&(directory_start as u64).to_le_bytes());
            footer[ZIP64_END_BYTES + 8..ZIP64_END_BYTES + 16]
                .copy_from_slice(&zip64_position.to_le_bytes());
            bytes.extend_from_slice(&footer);
        } else {
            let mut footer = zip_end(entries as u16, directory_bytes as u32);
            footer[16..20].copy_from_slice(&(directory_start as u32).to_le_bytes());
            bytes.extend_from_slice(&footer);
        }
        let end = bytes.len() - ZIP_END_BYTES;
        bytes[end + 20..end + 22].copy_from_slice(&(comment.len() as u16).to_le_bytes());
        bytes.extend_from_slice(comment);
        bytes
    }

    fn zip_end(entries: u16, directory_bytes: u32) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(ZIP_END_BYTES);
        bytes.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&entries.to_le_bytes());
        bytes.extend_from_slice(&entries.to_le_bytes());
        bytes.extend_from_slice(&directory_bytes.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes
    }

    fn zip64_end(entries: u64, directory_bytes: u64) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(ZIP64_END_BYTES + ZIP64_LOCATOR_BYTES + ZIP_END_BYTES);
        bytes.extend_from_slice(&[0x50, 0x4b, 0x06, 0x06]);
        bytes.extend_from_slice(&44u64.to_le_bytes());
        bytes.extend_from_slice(&45u16.to_le_bytes());
        bytes.extend_from_slice(&45u16.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&entries.to_le_bytes());
        bytes.extend_from_slice(&entries.to_le_bytes());
        bytes.extend_from_slice(&directory_bytes.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&[0x50, 0x4b, 0x06, 0x07]);
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&zip_end(u16::MAX, u32::MAX));
        bytes
    }
}
