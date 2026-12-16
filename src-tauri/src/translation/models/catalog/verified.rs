//! Shared local asset admission. Only verified snapshots leave this boundary.
use std::{fs, io::Read, path::Path};

use sha2::{Digest, Sha256};

use super::TranslationModelFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssetError {
    Path,
    Missing,
    Size,
    Read,
    Integrity,
}

/// Stream large weights without retaining a second model-sized buffer; this grants no future load lease.
pub(crate) fn verify(dir: &Path, pin: &TranslationModelFile, limit: u64) -> Result<(), AssetError> {
    checked(dir, pin, limit)
}

/// Manifest names are single normal components on every supported OS, not relative paths.
pub(crate) fn valid_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(std::path::Component::Normal(_)))
        && parts.next().is_none()
        && !name.contains(['/', '\\', ':'])
}

/// Paths are flat manifest-owned names, never caller input or a URL-derived filename.
fn checked(dir: &Path, pin: &TranslationModelFile, limit: u64) -> Result<(), AssetError> {
    if pin.bytes == 0 || pin.bytes > limit || pin.bytes.checked_add(1).is_none() {
        return Err(AssetError::Size);
    }
    if !valid_name(pin.path) {
        return Err(AssetError::Path);
    }
    if !fs::symlink_metadata(dir)
        .map_err(|_| AssetError::Missing)?
        .is_dir()
    {
        return Err(AssetError::Path);
    }
    let root = dir.canonicalize().map_err(|_| AssetError::Missing)?;
    let path = dir.join(pin.path);
    let meta = fs::symlink_metadata(&path).map_err(|_| AssetError::Missing)?;
    if !meta.is_file()
        || path.canonicalize().map_err(|_| AssetError::Path)?.parent() != Some(root.as_path())
    {
        return Err(AssetError::Path);
    }
    if meta.len() != pin.bytes {
        return Err(AssetError::Size);
    }
    let file = fs::File::open(path).map_err(|_| AssetError::Read)?;
    checked_contents(file, pin.bytes, pin.sha256)
}

/// Verify the externally supplied weights used by desktop acceptance tests.
#[cfg(all(test, not(mobile), feature = "native-translation-llama"))]
pub(crate) fn verify_local_model(path: &Path, size: u64, sha256: &str) -> Result<(), AssetError> {
    if !fs::metadata(path)
        .map_err(|_| AssetError::Missing)?
        .is_file()
    {
        return Err(AssetError::Path);
    }
    let file = fs::File::open(path).map_err(|_| AssetError::Read)?;
    checked_contents(file, size, sha256)
}

/// Read one byte beyond the declared size to catch growth after the metadata check.
/// Stream large models so verification uses bounded memory.
fn checked_contents(file: fs::File, size: u64, sha256: &str) -> Result<(), AssetError> {
    let opened = file.metadata().map_err(|_| AssetError::Read)?;
    if !opened.is_file() || opened.len() != size {
        return Err(AssetError::Size);
    }
    let mut input = file.take(size.checked_add(1).ok_or(AssetError::Size)?);
    let mut hash = Sha256::new();
    let mut total = 0u64;
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = input.read(&mut buffer).map_err(|_| AssetError::Read)?;
        if count == 0 {
            break;
        }
        total += count as u64;
        hash.update(&buffer[..count]);
    }
    if total != size || format!("{:x}", hash.finalize()) != sha256 {
        return Err(AssetError::Integrity);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
