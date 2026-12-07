//! Translation model manifest and cache path helpers.
//!
//! This layer mirrors the TTS model-store boundary. Installation remains
//! separate from inference so the UI never claims translation is ready before
//! a native engine can load the verified model.

use std::fs;
use std::path::{Path, PathBuf};

use tauri::{Manager, Runtime};

pub(in crate::translation) mod verified;

#[derive(Clone, Copy, Debug)]
pub(crate) struct TranslationModelManifest {
    pub(crate) model_id: &'static str,
    pub(crate) directory_name: &'static str,
    pub(crate) source_label: &'static str,
    pub(crate) source_url: &'static str,
    /// Read only by the feature-gated downloader when building resolve URLs.
    #[cfg_attr(not(feature = "native-translation-llama"), allow(dead_code))]
    pub(crate) revision: &'static str,
    pub(crate) files: &'static [TranslationModelFile],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TranslationModelFile {
    pub(crate) path: &'static str,
    /// A local test server can supply the same byte stream as the pinned model revision.
    pub(crate) download_url: Option<&'static str>,
    pub(crate) bytes: u64,
    /// Checked during download and again before loading the weights.
    pub(crate) sha256: &'static str,
}

impl TranslationModelManifest {
    /// Routine status checks file sizes. Loading and installing also verify the pinned digest.
    pub(crate) fn has_required_files(self, dir: &Path) -> bool {
        self.validate().is_ok()
            && fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir())
            && self.files.iter().all(|file| {
                fs::symlink_metadata(dir.join(file.path))
                    .is_ok_and(|m| m.is_file() && m.len() == file.bytes)
            })
    }

    /// Validate trusted inventory before constructing installer paths or summing download sizes.
    pub(crate) fn validate(self) -> Result<(), String> {
        let mut paths = std::collections::BTreeSet::new();
        if !verified::valid_name(self.directory_name) || self.files.is_empty() {
            return Err("Invalid translation model inventory".into());
        }
        self.files.iter().try_fold(0u64, |total, pin| {
            if !verified::valid_name(pin.path)
                || !paths.insert(pin.path)
                || pin.bytes == 0
                || pin.bytes == u64::MAX
                || pin.sha256.len() != 64
                || !pin.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("Invalid translation model file inventory".to_string());
            }
            total
                .checked_add(pin.bytes)
                .ok_or_else(|| "Translation model size overflow".into())
        })?;
        Ok(())
    }

    /// Stream hashes at install/repair admission; routine native status avoids hashing gigabytes.
    pub(crate) fn verify_files(self, dir: &Path) -> Result<(), String> {
        self.validate()?;
        for pin in self.files {
            verified::verify(dir, pin, pin.bytes)
                .map_err(|_| format!("Translation model file {} failed verification", pin.path))?;
        }
        Ok(())
    }

    pub(crate) fn total_bytes(self) -> u64 {
        self.files.iter().map(|file| file.bytes).sum()
    }
}

pub(in crate::translation) const HY_MT3_NAME: &str = "Hy-MT3 7B Q4_K_M";
pub(in crate::translation) const HY_MT3_ID: &str = "hy-mt3-7b-q4-k-m";

pub(in crate::translation) const HY_MT3_MANIFEST: TranslationModelManifest = TranslationModelManifest {
    model_id: HY_MT3_ID,
    directory_name: HY_MT3_ID,
    source_label: "tencent/Hy-MT3-7B-GGUF",
    source_url: "https://huggingface.co/tencent/Hy-MT3-7B-GGUF/tree/4447cb3fa166b0a9b7219fe942a7fa979ac46423",
    revision: "4447cb3fa166b0a9b7219fe942a7fa979ac46423",
    files: &[HY_MT3_FILE],
};

pub(in crate::translation) const SMALL_ID: &str = "hy-mt3-1.8b-q4-k-m";
pub(in crate::translation) const SMALL_NAME: &str = "Hy-MT3 1.8B Q4_K_M";
pub(in crate::translation) const SMALL_MANIFEST: TranslationModelManifest = TranslationModelManifest {
    model_id: SMALL_ID,
    directory_name: SMALL_ID,
    source_label: "tencent/Hy-MT3-1.8B-GGUF",
    source_url: "https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF/tree/02969629feae5b30a9c084179517a5de188f8862",
    revision: "02969629feae5b30a9c084179517a5de188f8862",
    files: &[TranslationModelFile {
        path: "Hy-MT3-1.8B-Q4_K_M.gguf",
        download_url: None,
        bytes: 1_348_432_160,
        sha256: "bae6e591103654ff43ef0de7d1492f6e6df1f955505f6bb2cc52e86fc399a942",
    }],
};

pub(in crate::translation) const Q8_ID: &str = "hy-mt3-7b-q8-0";
pub(in crate::translation) const Q8_NAME: &str = "Hy-MT3 7B Q8_0";
const Q8_MANIFEST: TranslationModelManifest = TranslationModelManifest {
    model_id: Q8_ID,
    directory_name: Q8_ID,
    files: &[TranslationModelFile {
        path: "Hy-MT3-7B-Q8_0.gguf",
        download_url: None,
        bytes: 8_725_748_608,
        sha256: "f116ef733c802630375183ba5f6c8f92506f2d354ed708f5b2b9efb7cf621849",
    }],
    ..HY_MT3_MANIFEST
};

pub(in crate::translation) fn catalog(
) -> impl Iterator<Item = (TranslationModelManifest, &'static str, &'static str)> {
    [
        (HY_MT3_MANIFEST, HY_MT3_NAME, "quality"),
        (SMALL_MANIFEST, SMALL_NAME, "compact"),
        (Q8_MANIFEST, Q8_NAME, "experimental"),
    ]
    .into_iter()
    .filter(|(manifest, _, _)| !cfg!(mobile) || manifest.model_id != Q8_ID)
}

pub(in crate::translation) fn manifest_by_id(id: &str) -> Option<TranslationModelManifest> {
    if cfg!(mobile) && !crate::translation::inference::COMPILED {
        return None;
    }
    catalog()
        .map(|(manifest, _, _)| manifest)
        .find(|m| m.model_id == id)
}

/// Permanent location for verified translation models.
///
/// Translation models are separate from TTS models and generated translated
/// documents: `<app-data>/translation/models/{model-id}`. Keeping these roots
/// split makes future cleanup and per-feature storage accounting simpler.
pub(crate) fn installed_translation_model_dir<R: Runtime>(
    app: &tauri::AppHandle<R>,
    manifest: TranslationModelManifest,
) -> Result<PathBuf, String> {
    Ok(translation_models_root(app)?.join(manifest.directory_name))
}

pub(crate) fn resolve_translation_model_dir<R: Runtime>(
    app: &tauri::AppHandle<R>,
    manifest: TranslationModelManifest,
) -> Result<PathBuf, String> {
    let model_dir = installed_translation_model_dir(app, manifest)?;
    if manifest.has_required_files(&model_dir) {
        return Ok(model_dir);
    }

    Err(format!(
        "Offline translation model {} is not installed. Checked: {}",
        manifest.model_id,
        model_dir.display()
    ))
}

pub(crate) fn directory_size(path: &Path) -> Result<u64, String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("Failed to inspect translation model storage: {e}")),
    };
    // Never follow a replaced cache/model entry into unrelated files or a directory cycle.
    if metadata.is_symlink() || (!metadata.is_file() && !metadata.is_dir()) {
        return Err("Invalid translation model storage type".into());
    }
    if metadata.is_file() {
        return Ok(metadata.len());
    }

    let mut total = 0u64;
    for entry in fs::read_dir(path).map_err(|err| {
        format!(
            "Failed to read translation model storage {}: {err}",
            path.display()
        )
    })? {
        let entry =
            entry.map_err(|err| format!("Failed to inspect translation model file: {err}"))?;
        total = total
            .checked_add(directory_size(&entry.path())?)
            .ok_or("Model storage size overflow")?;
    }
    Ok(total)
}

fn translation_models_root<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<PathBuf, String> {
    let app_data = app.path().app_data_dir().map_err(|err| {
        format!("Failed to resolve app data dir for offline translation model: {err}")
    })?;
    Ok(app_data.join("translation").join("models"))
}

pub(in crate::translation) const HY_MT3_FILE: TranslationModelFile = TranslationModelFile {
    download_url: None,
    path: "Hy-MT3-7B-Q4_K_M.gguf",
    bytes: 5_145_531_232,
    sha256: "e08a5098918c6615e1a84fbe714637237bfdc832e17761bdde4bb65878eb17c9",
};
