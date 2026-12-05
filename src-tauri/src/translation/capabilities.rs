use super::models::catalog::{
    manifest_by_id, resolve_translation_model_dir, HY_MT3_MANIFEST, HY_MT3_NAME, SMALL_MANIFEST,
    SMALL_NAME,
};
use super::state::TranslationState;
use super::types::{
    TranslationCapabilities, TranslationModelInfo, TranslationModelStatus,
    TranslationModelStatusRequest,
};

pub(super) fn translation_capabilities() -> TranslationCapabilities {
    let available = super::inference::COMPILED;
    TranslationCapabilities {
        available,
        backend: if available {
            "llama.cpp"
        } else {
            "translation-unavailable"
        }
        .into(),
        reason: if available {
            "Offline French and Spanish to English document translation is available."
        } else {
            "Hy-MT3 is unavailable in this build."
        }
        .into(),
        platform: std::env::consts::OS.into(),
        default_quality_mode: super::DEFAULT_TRANSLATION_QUALITY_MODE.into(),
        models: if cfg!(mobile) && !available {
            vec![]
        } else {
            [
                (HY_MT3_MANIFEST, HY_MT3_NAME, "quality"),
                (SMALL_MANIFEST, SMALL_NAME, "experimental"),
            ]
            .into_iter()
            .map(|(manifest, name, tier)| TranslationModelInfo {
                id: manifest.model_id.into(),
                available,
                name: name.into(),
                engine: "llama.cpp".into(),
                tier: tier.into(),
                manifest_state: "pinned-file-manifest".into(),
                source_languages: vec!["es".into(), "fr".into()],
                target_languages: vec!["en".into()],
                default_quality_mode: super::DEFAULT_TRANSLATION_QUALITY_MODE.into(),
                recommended_platforms: if !cfg!(mobile) && tier == "quality" {
                    vec!["desktop".into()]
                } else {
                    vec![]
                },
                license_notes: "See Tencent’s model card and license at the pinned revision."
                    .into(),
                size_notes: format!("{:.2} GB GGUF.", manifest.total_bytes() as f64 / 1e9),
                notes: "Paragraph-based Spanish and French to English translation.".into(),
            })
            .collect()
        },
    }
}

pub(super) fn translation_model_status<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    state: &TranslationState,
    request: TranslationModelStatusRequest,
) -> TranslationModelStatus {
    let Some(manifest) = manifest_by_id(&request.model_id) else {
        return TranslationModelStatus {
            model_id: request.model_id,
            installed: false,
            has_stored_files: false,
            installing: false,
            model_dir: None,
            source_url: String::new(),
            source_label: "Unknown offline translation model".into(),
            archive_bytes: 0,
            installed_bytes: 0,
            sha256: String::new(),
            message: "Translation model is not in the planned catalog.".into(),
        };
    };

    let installing = state.model_operation_active(manifest.directory_name);
    // Unsafe/unreadable roots stay unadvertised; the removal command still performs its own checks.
    let (has_stored_files, stored_bytes) =
        super::models::install::model_storage(app, manifest).unwrap_or_default();
    match resolve_translation_model_dir(app, manifest) {
        Ok(model_dir) => TranslationModelStatus {
            model_id: manifest.model_id.into(),
            installed: true,
            has_stored_files,
            installing,
            model_dir: Some(model_dir.display().to_string()),
            source_url: manifest.source_url.into(),
            source_label: manifest.source_label.into(),
            archive_bytes: manifest.total_bytes(),
            installed_bytes: stored_bytes,
            sha256: String::new(),
            message: "Offline translation model installed".into(),
        },
        Err(_) => TranslationModelStatus {
            model_id: manifest.model_id.into(),
            installed: false,
            has_stored_files,
            installing,
            model_dir: None,
            source_url: manifest.source_url.into(),
            source_label: manifest.source_label.into(),
            archive_bytes: manifest.total_bytes(),
            installed_bytes: stored_bytes,
            sha256: String::new(),
            message: "Hy-MT3 is missing or incomplete.".into(),
        },
    }
}
