//! Exact picker bytes, kept separately from the sanitized reader and its transferable files.
use super::storage::{source_upload_id, MAX_EPUB_UPLOAD_BYTES, MAX_UPLOAD_BYTES};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

const FILE: &str = "original-import.bin";
pub(crate) const UNAVAILABLE: &str =
    "The exact original file is unavailable. Reimport the same HTML or EPUB file to export this pair.";

pub(super) fn store(dir: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(write_error)?;
    temp.write_all(bytes).map_err(write_error)?;
    temp.persist(dir.join(FILE))
        .map_err(|e| write_error(e.error))?;
    Ok(())
}

fn write_error(error: std::io::Error) -> String {
    format!("Could not preserve the original imported file: {error}")
}

pub(crate) fn read(dir: &Path, id: &str, format: &str) -> Result<Vec<u8>, String> {
    let limit = match format {
        "epub" => MAX_EPUB_UPLOAD_BYTES,
        "html" => MAX_UPLOAD_BYTES,
        _ => return Err(UNAVAILABLE.into()),
    };
    let path = dir.join(FILE);
    let metadata = fs::symlink_metadata(&path).map_err(|_| UNAVAILABLE)?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(UNAVAILABLE.into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|_| UNAVAILABLE)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNAVAILABLE)?;
    if bytes.len() as u64 > limit || source_upload_id(&bytes) != id {
        return Err(UNAVAILABLE.into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reimport_restores_identical_bytes_and_damaged_originals_refuse_export() {
        let dir = tempfile::tempdir().unwrap();
        let original = b"\xff\xfe<\0p\0>\0";
        let id = source_upload_id(original);
        fs::write(dir.path().join("source.html"), "<p>reader</p>").unwrap();
        assert_eq!(read(dir.path(), &id, "html").unwrap_err(), UNAVAILABLE);
        store(dir.path(), original).unwrap();
        assert_eq!(read(dir.path(), &id, "html").unwrap(), original);
        fs::write(dir.path().join(FILE), b"other").unwrap();
        assert_eq!(read(dir.path(), &id, "html").unwrap_err(), UNAVAILABLE);
    }
}
