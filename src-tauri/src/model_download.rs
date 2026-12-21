use sha2::{Digest, Sha256};
use std::io::{Read, Write};

/// Shared integrity boundary for downloaded streams, cached files and loader bytes.
pub(crate) fn copy_verified(
    reader: &mut impl Read,
    writer: &mut impl Write,
    bytes: u64,
    sha256: &str,
    mut check_cancel: impl FnMut() -> Result<(), String>,
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    let mut hash = Sha256::new();
    let mut count = 0u64;
    let mut buffer = [0; 64 * 1024];
    loop {
        check_cancel()?;
        let read = reader.read(&mut buffer).map_err(|err| err.to_string())?;
        if read == 0 {
            break;
        }
        count += read as u64;
        if count > bytes {
            return Err("Incorrect model file size".into());
        }
        writer
            .write_all(&buffer[..read])
            .map_err(|err| err.to_string())?;
        hash.update(&buffer[..read]);
        progress(count);
    }
    check_cancel()?;
    if count != bytes {
        return Err("Incorrect model file size".into());
    }
    if format!("{:x}", hash.finalize()) != sha256 {
        return Err("Incorrect model file checksum".into());
    }
    Ok(())
}
