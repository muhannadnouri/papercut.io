//! Merge transferred drafts under the same writer lock as local translation saves.
use super::*;
use crate::document_uploads::{parsed::READER_ASSET_DIR_NAME, store::find_upload_by_id};
use std::io::{ErrorKind, Write};

/// Recheck ownership under the writer lock because the manifest predates the restore.
/// Return true only for a newly installed upload. Repairing an older reader in
/// place must preserve its local folder and reading position.
#[allow(clippy::too_many_arguments)]
pub(crate) fn restore_derived_document<R: Runtime>(
    app: &tauri::AppHandle<R>,
    db: &mut Connection,
    id: &str,
    title: &str,
    html: &str,
    assets: &[ParsedDocumentAsset],
    imported_at_ms: u64,
    has_metadata: impl FnOnce(&Connection) -> Result<bool, String>,
    persist_metadata: impl FnOnce(&Transaction<'_>) -> Result<(), String>,
) -> Result<bool, String> {
    validate_upload_id(id)?;
    let dir = upload_dir(app, id)?;
    let url = upload_url(id, StoredSourceKind::Html);
    let incoming = prepare_derived_document(title, "html", html, assets)?;
    crate::document_uploads::with_document_reference_lock(|| {
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_err)?;
        validate_upload_deletion_id(&tx, id)?;
        pipeline::recover_stored_document_deletion(&dir, id)?;
        recover_interrupted_replacement(
            &tx,
            id,
            &dir,
            &dir.with_file_name(format!(".{id}.replacing")),
        )?;
        if has_metadata(&tx)? {
            return Ok(false);
        }
        let Some(local) = find_upload_by_id(&tx, id)? else {
            let staging = dir.with_file_name(format!(".{id}.staging"));
            // A first save has no backup. Its marker is written before the live rename,
            // so an owned directory without a committed row can be rebuilt from the package.
            let interrupted = [
                (&dir, is_interrupted_import(&dir, false)?),
                (&staging, is_interrupted_import(&staging, true)?),
            ];
            for (path, exists) in interrupted {
                if exists {
                    // Free the retry path in one rename so interrupted cleanup
                    // cannot leave a half-deleted generation in the way.
                    let abandoned = tempfile::tempdir_in(path.parent().expect("upload parent"))
                        .map_err(io_error)?;
                    fs::rename(path, abandoned.path().join("draft")).map_err(io_error)?;
                    abandoned.close().map_err(io_error)?;
                }
            }
            publish_derived_document(
                &dir,
                tx,
                id,
                &url,
                incoming,
                imported_at_ms.into(),
                persist_metadata,
            )?;
            return Ok(true);
        };
        if local.url != url
            || local.format != "html"
            || local.original_file_name.is_some()
            || local.source_kind != "html"
            || dir
                .join(super::super::original::FILE)
                .try_exists()
                .map_err(io_error)?
            || !fs::symlink_metadata(&dir).map_err(io_error)?.is_dir()
        {
            return Ok(false);
        }
        // A v1–v5 transfer stored only a generated reader. Keep its upload row,
        // title, placements, files and locators, and require matching reader content.
        let mut expected = None;
        for name in ["source.html", "reader.html"] {
            let path = dir.join(name);
            if name == "reader.html" && !path.try_exists().map_err(io_error)? {
                continue;
            }
            if !fs::symlink_metadata(&path).map_err(io_error)?.is_file() {
                return Ok(false);
            }
            let local = fs::read_to_string(path).map_err(io_error)?;
            if local != incoming.view_html
                && canonical_reader(&local)
                    != *expected.get_or_insert_with(|| canonical_reader(&incoming.view_html))
            {
                return Ok(false);
            }
        }
        repair_assets_and_metadata(
            &dir.join(READER_ASSET_DIR_NAME),
            &incoming.assets,
            tx,
            persist_metadata,
        )?;
        // Only newly created uploads receive organization from the package.
        Ok(false)
    })
}

/// Refuse paths outside the derived writer's ownership, including symbolic links.
fn is_interrupted_import(path: &Path, staging: bool) -> Result<bool, String> {
    const CONFLICT: &str = "Transferred draft conflicts with unowned document storage";
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(CONFLICT.into()),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(io_error(error)),
    }

    let marker = path.join(DERIVED_GENERATION_FILE);
    match fs::symlink_metadata(&marker) {
        Ok(meta) if meta.is_file() && meta.len() <= 41 => {
            let value = fs::read_to_string(&marker).map_err(io_error)?;
            if value.split_once(':').is_some_and(|(timestamp, bytes)| {
                timestamp.parse::<u64>().is_ok() && bytes.parse::<u64>().is_ok()
            }) {
                for entry in fs::read_dir(path).map_err(io_error)? {
                    let entry = entry.map_err(io_error)?;
                    let kind = entry.file_type().map_err(io_error)?;
                    let name = entry.file_name();
                    if !((kind.is_file()
                        && (name == DERIVED_GENERATION_FILE || name == "source.html"))
                        || (kind.is_dir() && name == READER_ASSET_DIR_NAME))
                    {
                        return Err(CONFLICT.into());
                    }
                }
                return Ok(true);
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        _ => return Err(CONFLICT.into()),
    }
    // An interruption during the first marker write can only leave the reserved
    // staging directory empty or containing the incomplete marker alone.
    if staging {
        for entry in fs::read_dir(path).map_err(io_error)? {
            if entry.map_err(io_error)?.file_name() != DERIVED_GENERATION_FILE {
                return Err(CONFLICT.into());
            }
        }
        return Ok(true);
    }
    Err(CONFLICT.into())
}

// Older reader snapshots may lack generated section locators or serialize their HTML
// attributes in a different order. Compare the DOM that today's reader reconstructs.
fn canonical_reader(html: &str) -> String {
    use kuchikiki::{parse_html, traits::TendrilSink};
    let html = crate::document_uploads::html::add_section_locators(&sanitize_html(html));
    let dom = parse_html().one(html).document_node;
    for node in dom.select("*").expect("static selector") {
        node.attributes.borrow_mut().map.sort_keys();
    }
    dom.to_string()
}

/// Check every existing image before adding any. On a conflict the local copy wins.
/// If the metadata commit fails, remove only the files added by this restore.
fn repair_assets_and_metadata(
    dir: &Path,
    assets: &[ParsedDocumentAsset],
    tx: Transaction<'_>,
    persist_metadata: impl FnOnce(&Transaction<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let mut missing: std::collections::HashMap<_, _> =
        assets.iter().map(|a| (a.file_name.as_str(), a)).collect();
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() => {
            for entry in fs::read_dir(dir).map_err(io_error)? {
                let entry = entry.map_err(io_error)?;
                let name = entry.file_name();
                let Some(asset) = name.to_str().and_then(|name| missing.remove(name)) else {
                    return Ok(());
                };
                if !entry.file_type().map_err(io_error)?.is_file()
                    || entry.metadata().map_err(io_error)?.len() != asset.bytes.len() as u64
                    || fs::read(entry.path()).map_err(io_error)? != asset.bytes
                {
                    return Ok(());
                }
            }
        }
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(io_error(e)),
    }
    let mut installed = Vec::new();
    let result = (|| {
        if !missing.is_empty() {
            fs::create_dir_all(dir).map_err(io_error)?;
        }
        for asset in missing.into_values() {
            let path = dir.join(&asset.file_name);
            // A crash before publication must not leave an extra file in the asset inventory.
            let mut temp =
                tempfile::NamedTempFile::new_in(dir.parent().expect("asset directory parent"))
                    .map_err(io_error)?;
            temp.write_all(&asset.bytes).map_err(io_error)?;
            temp.persist_noclobber(&path)
                .map_err(|e| io_error(e.error))?;
            installed.push(path);
        }
        persist_metadata(&tx)?;
        tx.commit().map_err(db_err)
    })();
    if result.is_err() {
        for path in installed {
            fs::remove_file(path).map_err(io_error)?;
        }
    }
    result
}

fn io_error(e: std::io::Error) -> String {
    format!("Cannot restore transferred draft files: {e}")
}
