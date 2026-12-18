//! Save portable document archives through the platform picker.

pub(crate) mod pdf;

use std::fs::File;
use std::io::{self, Read, Seek};
#[cfg(not(target_os = "ios"))]
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use tauri::{Manager, Runtime};
#[cfg(not(target_os = "ios"))]
use tauri_plugin_dialog::{DialogExt, FilePath};
#[cfg(not(target_os = "ios"))]
use tauri_plugin_fs::{FsExt, OpenOptions};

const CACHE_DIR: &str = "document-exports";
const IOS_STAGE_PREFIX: &str = "document-ios-export-";

fn export_cache<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<PathBuf, String> {
    let path = crate::library_transfer::transfer_cache_dir(app)?.join(CACHE_DIR);
    crate::library_transfer::create_private_directory(&path)?;
    Ok(path)
}

/// Only called at startup and by app reset once exports have stopped.
pub(crate) fn cleanup_orphaned_exports(cache: &Path) {
    let path = cache.join(CACHE_DIR);
    if let Ok(metadata) = std::fs::symlink_metadata(&path) {
        if metadata.is_dir() {
            let _ = std::fs::remove_dir_all(path);
        } else {
            let _ = std::fs::remove_file(path);
        }
    }
    // Older iOS exports used named folders directly in the cache root.
    if let Ok(entries) = std::fs::read_dir(cache) {
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(IOS_STAGE_PREFIX))
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

pub(crate) struct ZipExport {
    #[cfg_attr(target_os = "ios", allow(dead_code))]
    pub(crate) title: &'static str,
    pub(crate) file_name: &'static str,
}

pub(crate) fn save_zip<R: Runtime>(
    app: &tauri::AppHandle<R>,
    export: ZipExport,
    write: impl FnOnce(&mut File) -> Result<(), String>,
) -> Result<bool, String> {
    // This is also the reservation held by Erase Everything during its wipe.
    let _batch = app
        .state::<crate::document_uploads::DocumentUploadState>()
        .begin_batch()?;
    #[cfg(target_os = "ios")]
    {
        let stage = tempfile::Builder::new()
            .prefix(IOS_STAGE_PREFIX)
            .tempdir_in(export_cache(app)?)
            .map_err(save_error)?;
        let path = stage.path().join(export.file_name);
        let mut file = File::create_new(&path).map_err(save_error)?;
        write(&mut file)?;
        file.sync_all().map_err(save_error)?;
        drop(file);
        return tauri_plugin_library_transfer::export_package(app, &path).map_err(save_error);
    }
    #[cfg(not(target_os = "ios"))]
    {
        let Some(destination) = app
            .dialog()
            .file()
            .set_title(export.title)
            .set_file_name(export.file_name)
            .add_filter("ZIP archive", &["zip"])
            .blocking_save_file()
        else {
            return Ok(false);
        };
        if let Ok(path) = destination.clone().into_path() {
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
            {
                return Err("Choose a .zip filename for the export.".into());
            }
            write_local_file(&path, write)?;
        } else {
            let mut stage =
                tempfile::NamedTempFile::new_in(export_cache(app)?).map_err(save_error)?;
            write(stage.as_file_mut())?;
            stage.as_file().sync_all().map_err(save_error)?;
            copy_staged_file(app, stage.path(), destination)?;
        }
        Ok(true)
    }
}

pub(crate) fn write_zip_entry<W: io::Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    name: &str,
    content: &mut impl Read,
) -> Result<u64, String> {
    zip.start_file(
        name,
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated),
    )
    .map_err(save_error)?;
    io::copy(content, zip).map_err(save_error)
}

pub(crate) fn save_error(error: impl std::fmt::Display) -> String {
    format!("Could not save the export: {error}")
}

/// Content URIs use the handle granted by Android's create-document picker.
#[cfg(not(target_os = "ios"))]
pub(crate) fn copy_staged_file<R: Runtime>(
    app: &tauri::AppHandle<R>,
    source: &Path,
    destination: FilePath,
) -> Result<(), String> {
    let mut source = BufReader::new(File::open(source).map_err(save_error)?);
    if let Ok(path) = destination.clone().into_path() {
        return write_local_file(&path, |file| {
            io::copy(&mut source, file).map(|_| ()).map_err(save_error)
        });
    }
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    let output = app.fs().open(destination, options).map_err(save_error)?;
    let mut output = BufWriter::new(output);
    io::copy(&mut source, &mut output).map_err(save_error)?;
    output.flush().map_err(save_error)
}

#[cfg(any(not(target_os = "ios"), test))]
pub(crate) fn write_local_file(
    destination: &Path,
    write: impl FnOnce(&mut File) -> Result<(), String>,
) -> Result<(), String> {
    let directory = destination.parent().ok_or("Invalid export destination")?;
    let mut stage = tempfile::Builder::new()
        .prefix(".papercut-export-")
        .tempfile_in(directory)
        .map_err(save_error)?;
    write(stage.as_file_mut())?;
    stage.as_file().sync_all().map_err(save_error)?;
    stage
        .persist(destination)
        .map_err(|err| save_error(err.error))?;
    Ok(())
}

#[cfg(test)]
#[test]
fn removes_only_app_owned_export_staging() {
    let cache = tempfile::tempdir().unwrap();
    let path = cache.path();
    for directory in [CACHE_DIR, "document-ios-export-legacy", "unrelated"] {
        std::fs::create_dir(path.join(directory)).unwrap();
        std::fs::write(path.join(directory).join("archive"), "private document").unwrap();
    }
    cleanup_orphaned_exports(path);
    assert!(!path.join(CACHE_DIR).exists());
    assert!(!path.join("document-ios-export-legacy").exists());
    assert!(path.join("unrelated/archive").exists());
}
