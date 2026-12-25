//! Local outline metadata shares the upload directory's write, rollback, and delete lifecycle.
use std::{
    fs,
    io::{ErrorKind, Read},
    path::Path,
};

use super::super::parsed::OutlineEntry;
use super::outline::{MAX_DEPTH, MAX_ENTRIES, MAX_LABEL_BYTES};

pub(crate) const OUTLINE_FILE_NAME: &str = "outline.json";
// Allow JSON escaping and entry fields for a navigation source bounded at 4 MiB.
pub(crate) const MAX_OUTLINE_BYTES: usize = 32 * 1024 * 1024;

/// Omit empty outlines, including when repairing a partially missing upload.
pub(in crate::document_uploads) fn store_outline(
    dir: &Path,
    outline: &[OutlineEntry],
) -> Result<(), String> {
    let path = dir.join(OUTLINE_FILE_NAME);
    if outline.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            result => result.map_err(|e| format!("Failed to remove stale EPUB outline: {e}")),
        };
    }
    let bytes = serde_json::to_vec(outline).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_OUTLINE_BYTES {
        return Err("EPUB outline exceeds storage limit".into());
    }
    fs::write(path, bytes).map_err(|e| format!("Failed to write EPUB outline: {e}"))
}

/// A missing sidecar is normal. Return other errors so the reader can log them and still open the HTML.
pub(in crate::document_uploads) fn read_outline(dir: &Path) -> Result<Vec<OutlineEntry>, String> {
    match read_outline_bytes(dir)? {
        Some(bytes) => decode_outline(&bytes),
        None => Ok(Vec::new()),
    }
}

/// Keep absence distinct from an empty or invalid declared payload during export.
pub(crate) fn read_outline_bytes(dir: &Path) -> Result<Option<Vec<u8>>, String> {
    let path = dir.join(OUTLINE_FILE_NAME);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(value) => value,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if !metadata.is_file() || metadata.len() > MAX_OUTLINE_BYTES as u64 {
        return Err("Invalid EPUB outline file".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_OUTLINE_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    Ok(Some(bytes))
}

/// Local reads and transfer restore enforce the same sidecar contract.
fn decode_outline(bytes: &[u8]) -> Result<Vec<OutlineEntry>, String> {
    if bytes.len() > MAX_OUTLINE_BYTES {
        return Err("EPUB outline exceeds storage limit".into());
    }
    let entries: Vec<OutlineEntry> = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut remaining = MAX_ENTRIES;
    if !valid_entries(&entries, 1, &mut remaining) {
        return Err("Invalid EPUB outline entries".into());
    }
    Ok(entries)
}

/// A transferred target must resolve uniquely inside the restored, sanitized reader body.
pub(crate) fn validate_transfer_outline(
    bytes: &[u8],
    html: &str,
) -> Result<Vec<OutlineEntry>, String> {
    use kuchikiki::{parse_html, traits::TendrilSink};
    use std::collections::HashMap;

    let entries = decode_outline(bytes)?;
    if entries.is_empty() {
        return Err("Declared EPUB outline is empty".into());
    }
    let mut matches = HashMap::new();
    let mut pending: Vec<_> = entries.iter().collect();
    while let Some(entry) = pending.pop() {
        if let Some(id) = &entry.target {
            matches.insert(id.as_str(), 0usize);
        }
        pending.extend(&entry.children);
    }
    let dom = parse_html().one(html).document_node;
    for node in dom
        .select("body [id], body [name]")
        .expect("static selector")
    {
        let attrs = node.attributes.borrow();
        let id = attrs.get("id");
        for name in id
            .into_iter()
            .chain(attrs.get("name").filter(|name| Some(*name) != id))
        {
            if let Some(count) = matches.get_mut(name) {
                *count += 1;
            }
        }
    }
    if matches.values().any(|&n| n != 1) {
        return Err("Transferred EPUB outline destination is missing or ambiguous".into());
    }
    Ok(entries)
}

/// Recheck parser bounds and the generated reader-ID grammar before exposing stored JSON.
fn valid_entries(entries: &[OutlineEntry], depth: usize, remaining: &mut usize) -> bool {
    if entries.is_empty() {
        return true;
    }
    if depth > MAX_DEPTH || entries.len() > *remaining {
        return false;
    }
    *remaining -= entries.len();
    entries.iter().all(|entry| {
        !entry.label.trim().is_empty()
            && entry.label.len() <= MAX_LABEL_BYTES
            && match &entry.target {
                None => !entry.children.is_empty(),
                Some(id) => valid_target(id),
            }
            && valid_entries(&entry.children, depth + 1, remaining)
    })
}

/// Imports generate IDs such as `chapter-0` and `ch0-valley`. The leading hash belongs to the reader link.
fn valid_target(id: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(index) = id.strip_prefix("chapter-") {
        return digits(index);
    }
    id.strip_prefix("ch")
        .and_then(|s| s.split_once('-'))
        .is_some_and(|(index, anchor)| {
            digits(index)
                && !anchor.is_empty()
                && anchor
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':' | b'.'))
        })
}

/// An optional publisher outline must resolve against today's sanitized source.
/// A stale or damaged sidecar leaves the reader free to generate heading navigation.
pub(crate) fn audiobook_outline(dir: &Path, html: &str) -> Vec<OutlineEntry> {
    read_outline_bytes(dir)
        .and_then(|bytes| match bytes {
            Some(bytes) => validate_transfer_outline(&bytes, html),
            None => Ok(Vec::new()),
        })
        .unwrap_or_else(|error| {
            log::warn!("Ignoring audiobook outline: {error}");
            Vec::new()
        })
}

/// Only install canonical, validated entries from an untrusted bundle or transfer.
/// Invalid navigation must not prevent restoring otherwise usable audio.
pub(crate) fn normalize_audiobook_outline(dir: &Path, html: &str) -> Result<(), String> {
    if dir.join(OUTLINE_FILE_NAME).is_file() {
        store_outline(dir, &audiobook_outline(dir, html))?;
    }
    Ok(())
}

/// Publish only normalized, staged navigation after the recording commits.
/// The stable upload ID alone does not establish identical source markup.
pub(crate) fn upgrade_missing_outline(staged: &Path, destination: &Path) {
    if let Err(error) = try_install_outline(staged, destination) {
        if error.kind() != ErrorKind::AlreadyExists {
            log::warn!("Could not add audiobook outline: {error}");
        }
    }
}

fn try_install_outline(staged: &Path, destination: &Path) -> std::io::Result<bool> {
    let outline = staged.join(OUTLINE_FILE_NAME);
    let target = destination.join(OUTLINE_FILE_NAME);
    if !outline.is_file() || target.exists() {
        return Ok(false);
    }
    fn source_digest(dir: &Path) -> std::io::Result<[u8; 32]> {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        std::io::copy(&mut fs::File::open(dir.join("source.html"))?, &mut hash)?;
        Ok(hash.finalize().into())
    }
    if source_digest(destination)? != source_digest(staged)? {
        return Ok(false);
    }
    // Different recordings can share this directory. The existence check above
    // saves hashing work, but only the no-clobber operation decides who wins.
    tempfile::TempPath::try_from_path(outline)?
        .persist_noclobber(target)
        .map_err(|err| err.error)?;
    Ok(true)
}

#[test]
fn concurrent_recordings_publish_exactly_one_complete_outline() {
    let live = tempfile::tempdir().unwrap();
    let html = r#"<p id="chapter-0">Intro</p>"#;
    fs::write(live.path().join("source.html"), html).unwrap();
    let barrier = std::sync::Barrier::new(2);
    let publish = |label: &str| {
        let staged = tempfile::tempdir().unwrap();
        fs::write(staged.path().join("source.html"), html).unwrap();
        let json = format!(r#"[{{"label":"{label}","target":"chapter-0","children":[]}}]"#);
        fs::write(staged.path().join(OUTLINE_FILE_NAME), &json).unwrap();
        barrier.wait();
        match try_install_outline(staged.path(), live.path()) {
            Ok(true) => Some(json),
            Ok(false) => None,
            Err(err) if err.kind() == ErrorKind::AlreadyExists => None,
            Err(err) => panic!("{err}"),
        }
    };
    let winners = std::thread::scope(|scope| {
        let first = scope.spawn(|| publish("First"));
        let second = scope.spawn(|| publish("Second"));
        [first.join().unwrap(), second.join().unwrap()]
    });
    let installed: Vec<_> = winners.into_iter().flatten().collect();
    assert_eq!(
        installed,
        [fs::read_to_string(live.path().join(OUTLINE_FILE_NAME)).unwrap()]
    );
}
