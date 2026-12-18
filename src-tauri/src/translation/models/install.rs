//! Offline translation model installation and removal.
//!
//! Model installation stays separate from inference: large files are streamed,
//! SHA-256 verified, staged beside their destination, then promoted with recovery
//! only after every required file is checked. Translation jobs
//! load a successfully installed model through the engine boundary.

use std::fs;
use std::path::Path;

mod transaction;
#[cfg(all(test, feature = "native-translation-llama"))]
use transaction::WorkDirGuard;

use tauri::{Emitter, Runtime};

use super::catalog::{
    installed_translation_model_dir, manifest_by_id, TranslationModelFile, TranslationModelManifest,
};
use crate::translation::state::TranslationState;
use crate::translation::types::{
    TranslationModelInstallProgress, TranslationModelInstallResponse,
    TranslationModelRemoveResponse,
};

pub(crate) async fn install_translation_model<R: Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, TranslationState>,
    model_id: String,
) -> Result<TranslationModelInstallResponse, String> {
    let manifest = manifest_by_id(&model_id)
        .ok_or_else(|| format!("Translation model {model_id:?} is not in the planned catalog"))?;
    if !crate::translation::inference::COMPILED {
        return Err("Hy-MT3 is not compiled in this build".into());
    }
    let operation = state.claim_model_install(manifest.directory_name)?;

    let app_for_task = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = operation;
        install_model_blocking(app_for_task, manifest)
    })
    .await
    .map_err(|err| format!("Translation model install task failed: {err}"))
    .and_then(|inner| inner)
}

/// Remove the Hy-MT3 installation independently of saved translations.
pub(crate) async fn remove_translation_model<R: Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, TranslationState>,
    model_id: String,
) -> Result<TranslationModelRemoveResponse, String> {
    let manifest = manifest_by_id(&model_id)
        .ok_or_else(|| format!("Translation model {model_id:?} is not in the planned catalog"))?;
    let operation = state.claim_model_removal(manifest.directory_name)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = operation;
        remove_model_blocking(&app, manifest)
    })
    .await
    .map_err(|err| format!("Translation model removal task failed: {err}"))
    .and_then(|inner| inner)
}

/// Report removable storage without treating partial files as an installed model or changing recovery state.
pub(in crate::translation) fn model_storage<R: Runtime>(
    app: &tauri::AppHandle<R>,
    manifest: TranslationModelManifest,
) -> Result<(bool, u64), String> {
    manifest.validate()?;
    let paths = transaction::Paths::new(installed_translation_model_dir(app, manifest)?)?;
    paths.storage()
}

/// Delete only installer-owned roots; translated documents and caches live elsewhere.
fn remove_model_blocking<R: Runtime>(
    app: &tauri::AppHandle<R>,
    manifest: TranslationModelManifest,
) -> Result<TranslationModelRemoveResponse, String> {
    manifest.validate()?;
    let paths = transaction::Paths::new(installed_translation_model_dir(app, manifest)?)?;
    let (removed, bytes_freed) = paths.remove()?;
    Ok(TranslationModelRemoveResponse {
        model_id: manifest.model_id.into(),
        removed,
        bytes_freed,
    })
}

fn install_model_blocking<R: Runtime>(
    app: tauri::AppHandle<R>,
    manifest: TranslationModelManifest,
) -> Result<TranslationModelInstallResponse, String> {
    manifest.validate()?;
    let paths = transaction::Paths::new(installed_translation_model_dir(&app, manifest)?)?;
    emit_model_progress(
        &app,
        manifest,
        "starting",
        "Preparing translation model download",
        0,
    );
    let bytes = transaction::install(
        &paths,
        manifest,
        |file, target, total| {
            download_and_verify_file(&app, manifest, file, target, total)?;
            if *total == manifest.total_bytes() {
                // The transaction still verifies the staged files and flushes them to disk.
                emit_model_progress(
                    &app,
                    manifest,
                    "verifying",
                    "Verifying translation model",
                    *total,
                );
            }
            Ok(())
        },
        |parent, bytes| {
            crate::library_transfer::ensure_available_space(parent, bytes)
                .map_err(|e| e.to_string())
        },
        |from, to| fs::rename(from, to),
    )?;

    emit_model_progress(
        &app,
        manifest,
        "installed",
        "Translation model installed",
        manifest.total_bytes(),
    );
    Ok(TranslationModelInstallResponse {
        model_id: manifest.model_id.into(),
        model_dir: paths.final_dir.display().to_string(),
        bytes,
    })
}

/// Hash the saved prefix and incoming bytes together. Only an exact partial response may be appended.
#[cfg(feature = "native-translation-llama")]
fn download_and_verify_file<R: Runtime>(
    app: &tauri::AppHandle<R>,
    manifest: TranslationModelManifest,
    file: &TranslationModelFile,
    target: &Path,
    downloaded_total: &mut u64,
) -> Result<(), String> {
    use reqwest::{header, StatusCode};
    use sha2::{Digest, Sha256};
    use std::io::{BufWriter, Read, Write};
    use std::time::{Duration, Instant};

    let mut offset = match fs::symlink_metadata(target) {
        Ok(meta) if meta.is_file() && meta.len() <= file.bytes => meta.len(),
        Ok(_) => return Err("Invalid staged translation model file".into()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => 0,
        Err(err) => return Err(err.to_string()),
    };
    if offset == file.bytes {
        if super::catalog::verified::verify(target.parent().unwrap(), file, file.bytes).is_ok() {
            *downloaded_total += offset;
            return Ok(());
        }
        offset = 0;
    }

    let url = model_file_url(manifest, file);
    let message = format!("Downloading {}", file.path);
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60 * 30))
        .user_agent("Papercut offline translation model installer")
        .build()
        .map_err(|err| format!("Failed to create translation model downloader: {err}"))?;
    let request = || client.get(&url).header(header::ACCEPT_ENCODING, "identity");
    let send_error = |err| format!("Failed to download translation model file from {url}: {err}");
    let mut response = if offset == 0 {
        request().send().map_err(send_error)?
    } else {
        let reply = request()
            .header(header::RANGE, format!("bytes={offset}-"))
            .send()
            .map_err(send_error)?;
        if reply.status() == StatusCode::PARTIAL_CONTENT
            && matches_remaining_range(reply.headers(), offset, file.bytes)
        {
            reply
        } else {
            offset = 0;
            match reply.status() {
                StatusCode::OK => reply,
                StatusCode::PARTIAL_CONTENT | StatusCode::RANGE_NOT_SATISFIABLE => {
                    request().send().map_err(send_error)?
                }
                _ => {
                    return Err(format!(
                        "Failed to resume {}: {}",
                        file.path,
                        reply.status()
                    ))
                }
            }
        }
    };
    if offset == 0 && response.status() != StatusCode::OK {
        return Err(format!(
            "Expected a full download for {}, got {}",
            file.path,
            response.status()
        ));
    }

    let mut hasher = Sha256::new();
    if offset != 0 {
        let hashed = std::io::copy(
            &mut fs::File::open(target)
                .map_err(|e| e.to_string())?
                .take(offset),
            &mut hasher,
        )
        .map_err(|e| e.to_string())?;
        if hashed != offset {
            return Err("Partial translation model changed before resuming".into());
        }
    }
    let output = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(offset == 0)
        .append(offset != 0)
        .open(target)
        .map_err(|err| format!("Failed to open staged translation model file: {err}"))?;
    let mut writer = BufWriter::new(output);
    let mut downloaded_file = offset;
    *downloaded_total += offset;
    emit_model_progress(app, manifest, "downloading", &message, *downloaded_total);
    let mut last_report = Instant::now();
    let mut buffer = [0u8; 256 * 1024];
    loop {
        let read = response
            .read(&mut buffer)
            .map_err(|err| format!("Failed while downloading translation model file: {err}"))?;
        if read == 0 {
            break;
        }
        if downloaded_file.saturating_add(read as u64) > file.bytes {
            drop(writer);
            fs::remove_file(target).map_err(|e| e.to_string())?;
            return Err("Translation model download exceeded its pinned size".into());
        }
        writer
            .write_all(&buffer[..read])
            .map_err(|err| format!("Failed to write staged translation model file: {err}"))?;
        hasher.update(&buffer[..read]);
        downloaded_file += read as u64;
        *downloaded_total += read as u64;
        if last_report.elapsed() >= Duration::from_millis(500) || downloaded_file == file.bytes {
            last_report = Instant::now();
            emit_model_progress(app, manifest, "downloading", &message, *downloaded_total);
        }
    }
    writer
        .flush()
        .map_err(|err| format!("Failed to finish staged translation model file: {err}"))?;
    if downloaded_file != file.bytes {
        return Err(format!(
            "Translation model download interrupted at {downloaded_file} of {} bytes",
            file.bytes
        ));
    }
    if format!("{:x}", hasher.finalize()) != file.sha256 {
        drop(writer);
        fs::remove_file(target).map_err(|e| e.to_string())?;
        return Err(format!(
            "Translation model file {} checksum mismatch",
            file.path
        ));
    }
    Ok(())
}

/// A range response must start at the saved byte and cover the entire remaining pinned file.
#[cfg(feature = "native-translation-llama")]
fn matches_remaining_range(headers: &reqwest::header::HeaderMap, offset: u64, size: u64) -> bool {
    let expected = format!("bytes {offset}-{}/{size}", size - 1);
    let mut values = headers.get_all(reqwest::header::CONTENT_RANGE).iter();
    values
        .next()
        .is_some_and(|range| range.as_bytes() == expected.as_bytes())
        && values.next().is_none()
}

#[cfg(not(feature = "native-translation-llama"))]
fn download_and_verify_file<R: Runtime>(
    _app: &tauri::AppHandle<R>,
    _manifest: TranslationModelManifest,
    _file: &TranslationModelFile,
    _target: &Path,
    _downloaded_total: &mut u64,
) -> Result<(), String> {
    Err("Offline translation model downloads are not compiled in this build".into())
}

// Only the feature-gated downloader builds URLs; keep the helper compiled in
// all builds so it stays reviewed alongside the manifest shape.
#[cfg_attr(not(feature = "native-translation-llama"), allow(dead_code))]
fn model_file_url(manifest: TranslationModelManifest, file: &TranslationModelFile) -> String {
    if let Some(url) = file.download_url {
        return url.into();
    }
    format!(
        "https://huggingface.co/{}/resolve/{}/{}",
        manifest.source_label, manifest.revision, file.path
    )
}

fn emit_model_progress<R: Runtime>(
    app: &tauri::AppHandle<R>,
    manifest: TranslationModelManifest,
    status: &str,
    message: &str,
    downloaded_bytes: u64,
) {
    let _ = app.emit(
        "translation-model-install-progress",
        TranslationModelInstallProgress {
            model_id: manifest.model_id.into(),
            status: status.into(),
            message: message.into(),
            downloaded_bytes,
            total_bytes: manifest.total_bytes(),
            percent: download_percent(downloaded_bytes, manifest.total_bytes()),
        },
    );
}

fn download_percent(downloaded: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    ((downloaded.saturating_mul(100) / total).min(100)) as u8
}

#[cfg(test)]
mod tests;
