use super::page::PageReader;
use crate::model_download::copy_verified;
use std::{
    fs::{self, File},
    io::sink,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

pub(super) const REVISION: &str = "cb972d4a26b23913321752586b580e673c678feb";
const SNAPSHOT: &str = "https://huggingface.co/greasebird/myna-ocr/resolve";

fn files() -> impl Iterator<Item = (&'static str, u64, &'static str)> {
    include_str!("model-files.txt").lines().skip(1).map(|line| {
        let mut fields = line.split_ascii_whitespace();
        let name = fields.next().expect("model file name");
        let size = fields
            .next()
            .expect("model file size")
            .parse()
            .expect("valid model file size");
        (name, size, fields.next().expect("model file checksum"))
    })
}

pub(super) fn download_bytes() -> u64 {
    files().map(|(_, bytes, _)| bytes).sum()
}

fn present(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir())
        && files().all(|(name, size, _)| {
            fs::symlink_metadata(dir.join(name))
                .is_ok_and(|meta| meta.is_file() && meta.len() == size)
        })
}

pub(super) fn verify(dir: &Path, check: impl Fn() -> Result<(), String>) -> Result<(), String> {
    if !present(dir) {
        return Err("Download Myna from Manage Models before using it.".into());
    }
    for (name, bytes, hash) in files() {
        let mut input = File::open(dir.join(name)).map_err(|error| error.to_string())?;
        copy_verified(&mut input, &mut sink(), bytes, hash, &check, |_| {})?;
    }
    Ok(())
}

pub(super) fn load(
    dir: &Path,
    check: impl Fn() -> Result<(), String>,
) -> Result<PageReader, String> {
    verify(dir, check)?;
    PageReader::new(dir).map_err(|error| error.to_string())
}

pub(super) fn remove(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

pub(super) fn install(
    dir: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, bool),
) -> Result<(), String> {
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err("Myna download cancelled".into())
        } else {
            Ok(())
        }
    };
    if verify(dir, check).is_ok() {
        return Ok(());
    }
    check()?;
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .user_agent("Papercut Myna model installer")
        .build()
        .map_err(|error| error.to_string())?;
    publish(
        dir,
        check,
        &mut progress,
        |name, bytes, hash, output, bytes_read| {
            let mut response = client
                .get(format!("{SNAPSHOT}/{REVISION}/{name}"))
                .send()
                .and_then(|response| response.error_for_status())
                .map_err(|error| format!("Could not download {name}: {error}"))?;
            copy_verified(&mut response, output, bytes, hash, check, bytes_read)
                .map_err(|error| format!("{name}: {error}"))
        },
    )
}

fn publish(
    dir: &Path,
    check: impl Fn() -> Result<(), String>,
    mut progress: impl FnMut(u64, bool),
    mut fetch: impl FnMut(&str, u64, &str, &mut File, &mut dyn FnMut(u64)) -> Result<(), String>,
) -> Result<(), String> {
    let parent = dir.parent().ok_or("Myna model directory is invalid")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let staging = dir.with_extension("installing");
    if !fs::symlink_metadata(&staging).is_ok_and(|meta| meta.is_dir()) {
        fs::create_dir(&staging).map_err(|error| error.to_string())?;
    }
    // A completed file is durable and independently verified. Interrupted
    // HTTP responses never become checkpoints and are fetched again.
    let mut completed = 0;
    let mut pending = Vec::new();
    for (name, bytes, hash) in files() {
        check()?;
        let path = staging.join(name);
        if fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() == bytes)
            && File::open(&path).is_ok_and(|mut file| {
                copy_verified(&mut file, &mut sink(), bytes, hash, &check, |_| {}).is_ok()
            })
        {
            completed += bytes;
        } else {
            pending.push((name, bytes, hash));
        }
    }
    if completed < download_bytes() {
        crate::library_transfer::ensure_available_space(parent, download_bytes() - completed)
            .map_err(|error| error.to_string())?;
    }
    let part_path = staging.join(".part");
    match fs::remove_file(&part_path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    for (name, bytes, hash) in pending {
        check()?;
        let mut part = File::create_new(&part_path).map_err(|error| error.to_string())?;
        let result = fetch(name, bytes, hash, &mut part, &mut |read| {
            progress(completed + read, false)
        })
        .and_then(|_| part.sync_all().map_err(|error| error.to_string()));
        drop(part);
        if let Err(error) = result {
            let _ = fs::remove_file(&part_path);
            return Err(error);
        }
        let destination = staging.join(name);
        if fs::symlink_metadata(&destination).is_ok() {
            fs::remove_file(&destination).map_err(|error| error.to_string())?;
        }
        fs::rename(&part_path, destination).map_err(|error| error.to_string())?;
        completed += bytes;
    }
    progress(completed, true);
    let mut reader = load(&staging, &check)?;
    reader.verify_models().map_err(|error| error.to_string())?;
    drop(reader);
    check()?;
    remove(dir)?;
    fs::rename(staging, dir).map_err(|error| error.to_string())
}

#[cfg(test)]
pub(super) fn install_from_fixture(dir: &Path, fixture: &Path) -> Result<(), String> {
    publish(
        dir,
        || Ok(()),
        |_, _| {},
        |name, bytes, hash, output, _| {
            let mut input = File::open(fixture.join(name)).map_err(|error| error.to_string())?;
            copy_verified(&mut input, output, bytes, hash, || Ok(()), |_| {})
        },
    )
}
