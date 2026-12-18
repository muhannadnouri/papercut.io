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

pub(super) fn present(dir: &Path) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir())
        && files().all(|(name, size, _)| {
            fs::symlink_metadata(dir.join(name))
                .is_ok_and(|meta| meta.is_file() && meta.len() == size)
        })
}

pub(super) fn load(
    dir: &Path,
    check: impl Fn() -> Result<(), String>,
) -> Result<PageReader, String> {
    if !present(dir) {
        return Err("Download Myna from Manage Models before using it.".into());
    }
    for (name, bytes, hash) in files() {
        let mut input = File::open(dir.join(name)).map_err(|error| error.to_string())?;
        copy_verified(&mut input, &mut sink(), bytes, hash, &check, |_| {})?;
    }
    PageReader::new(dir).map_err(|error| error.to_string())
}

pub(super) fn remove(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

pub(super) fn install(dir: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err("Myna download cancelled".into())
        } else {
            Ok(())
        }
    };
    if load(dir, check).is_ok() {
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
    publish(dir, check, |name, bytes, hash, output| {
        let mut response = client
            .get(format!("{SNAPSHOT}/{REVISION}/{name}"))
            .send()
            .and_then(|response| response.error_for_status())
            .map_err(|error| format!("Could not download {name}: {error}"))?;
        copy_verified(&mut response, output, bytes, hash, check, |_| {})
            .map_err(|error| format!("{name}: {error}"))
    })
}

fn publish(
    dir: &Path,
    check: impl Fn() -> Result<(), String>,
    mut fetch: impl FnMut(&str, u64, &str, &mut File) -> Result<(), String>,
) -> Result<(), String> {
    let parent = dir.parent().ok_or("Myna model directory is invalid")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    crate::library_transfer::ensure_available_space(parent, download_bytes())
        .map_err(|error| error.to_string())?;
    let staging = dir.with_extension("installing");
    remove(&staging)?;
    fs::create_dir(&staging).map_err(|error| error.to_string())?;
    let stage = tempfile::Builder::new()
        .tempdir_in(staging)
        .map_err(|error| error.to_string())?;
    for (name, bytes, hash) in files() {
        check()?;
        let mut output =
            File::create(stage.path().join(name)).map_err(|error| error.to_string())?;
        fetch(name, bytes, hash, &mut output)?;
        output.sync_all().map_err(|error| error.to_string())?;
    }
    let mut reader = load(stage.path(), &check)?;
    reader.verify_models().map_err(|error| error.to_string())?;
    drop(reader);
    check()?;
    remove(dir)?;
    fs::rename(stage.path(), dir).map_err(|error| error.to_string())
}

#[cfg(test)]
pub(super) fn install_from_fixture(dir: &Path, fixture: &Path) -> Result<(), String> {
    publish(
        dir,
        || Ok(()),
        |name, bytes, hash, output| {
            let mut input = File::open(fixture.join(name)).map_err(|error| error.to_string())?;
            copy_verified(&mut input, output, bytes, hash, || Ok(()), |_| {})
        },
    )
}
