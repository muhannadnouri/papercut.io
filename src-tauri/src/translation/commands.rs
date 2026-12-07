//! Tauri command edge for offline translation.
//!
//! Commands are intentionally thin. Model installs, translation jobs, and
//! translated-document storage live behind backend modules so the Tauri command
//! surface stays stable as engines and packaging evolve.

use super::capabilities::{
    translation_capabilities as translation_capabilities_backend,
    translation_model_status as translation_model_status_backend,
};
use super::models::install::{
    install_translation_model as install_translation_model_backend,
    remove_translation_model as remove_translation_model_backend,
};
use super::runtime::{
    cancel_translation as cancel_translation_backend,
    start_translation as start_translation_backend,
};
use super::state::TranslationState;
use super::storage::{
    delete_translated_document as delete_translated_document_storage,
    list_translated_documents as list_translated_documents_storage,
};
use super::types::{
    TranslatedDocumentInfo, TranslationCancelRequest, TranslationCapabilities,
    TranslationCommandError, TranslationDeleteRequest, TranslationDeleteResponse,
    TranslationModelInstallResponse, TranslationModelRemoveResponse, TranslationModelStatus,
    TranslationModelStatusRequest, TranslationStartRequest, TranslationStartResponse,
};

const PREVIEW_MODEL_ENV: &str = "PAPERCUT_HY_MT3_MODEL";
const PREVIEW_MODEL_BYTES: u64 = super::models::catalog::HY_MT3_FILE.bytes;
const PREVIEW_MODEL_SHA256: &str = super::models::catalog::HY_MT3_FILE.sha256;

fn preview_model_path() -> Option<std::path::PathBuf> {
    if cfg!(mobile) || !super::inference::COMPILED {
        return None;
    }
    std::env::var_os(PREVIEW_MODEL_ENV)
        .filter(|path| !path.is_empty())
        .map(std::path::PathBuf::from)
}

/// Opt-in is separate from full-document model admission.
#[tauri::command]
pub fn paragraph_translation_preview_enabled() -> bool {
    preview_model_path().is_some()
}

/// The selection locates a paragraph in the saved reader. Only that paragraph's native plan
/// supplies model input and resolves returned markers into links and formatting.
#[tauri::command]
pub async fn preview_translation_paragraph<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::WebviewWindow<R>,
    state: tauri::State<'_, TranslationState>,
    document_url: String,
    paragraph_text: String,
    source_language: String,
    section_ordinal: Option<usize>,
) -> Result<super::passage_markup::ParagraphPreview, String> {
    if window.label() != "main" {
        return Err("Paragraph preview requires the main reader window.".into());
    }
    let model = preview_model_path().ok_or("The local paragraph preview is not enabled.")?;
    if !matches!(source_language.as_str(), "es" | "fr") {
        return Err("Choose Spanish or French for this English preview.".into());
    }
    if paragraph_text.trim().is_empty() || paragraph_text.len() > 32 * 1024 {
        return Err("Choose one nonempty paragraph of up to 32 KiB.".into());
    }
    let claim = state.claim_model_read(super::models::catalog::HY_MT3_MANIFEST.directory_name)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _claim = claim;
        let source = super::source::load_paragraph_preview_source(&app, &document_url)?;
        let plan = super::passage_markup::plan(&source, &paragraph_text, section_ordinal)?
            .with_source_language(&source_language);
        super::models::catalog::verified::verify_local_model(
            &model,
            PREVIEW_MODEL_BYTES,
            PREVIEW_MODEL_SHA256,
        )
        .map_err(|_| {
            "PAPERCUT_HY_MT3_MODEL must point to the verified Hy-MT3-7B Q4_K_M GGUF.".to_string()
        })?;
        let english = super::inference::translate(&model, &source_language, plan.model_input())?;
        plan.finish(&english)
    })
    .await
    .map_err(|error| format!("Paragraph preview task failed: {error}"))?
}

/// Report whether this build can run Hy-MT3 and expose the supported model entry.
#[tauri::command]
pub fn translation_capabilities() -> TranslationCapabilities {
    translation_capabilities_backend()
}

/// Inspect the runtime's preferred accelerator before downloading or loading a model.
#[tauri::command]
pub async fn get_translation_hardware() -> Result<super::types::TranslationHardware, String> {
    tauri::async_runtime::spawn_blocking(super::inference::device::hardware)
        .await
        .map_err(|err| format!("Translation hardware probe failed: {err}"))?
}

/// Return install status for the Hy-MT3 model.
#[tauri::command]
pub async fn translation_model_status<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, TranslationState>,
    request: TranslationModelStatusRequest,
) -> Result<TranslationModelStatus, TranslationCommandError> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        translation_model_status_backend(&app, &state, request)
    })
    .await
    .map_err(|_| TranslationCommandError::new("Translation model status task failed".into()))
}

/// Install the pinned Hy-MT3 weights.
#[tauri::command]
pub async fn translation_install_model<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, TranslationState>,
    model_id: String,
) -> Result<TranslationModelInstallResponse, TranslationCommandError> {
    install_translation_model_backend(app, state, model_id)
        .await
        .map_err(TranslationCommandError::from)
}

/// Remove downloaded model files without deleting translated documents.
#[tauri::command]
pub async fn translation_remove_model<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, TranslationState>,
    model_id: String,
) -> Result<TranslationModelRemoveResponse, TranslationCommandError> {
    remove_translation_model_backend(app, state, model_id)
        .await
        .map_err(TranslationCommandError::from)
}

/// Start a document translation job when the selected backend is available.
#[tauri::command]
pub async fn translation_start<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, TranslationState>,
    request: TranslationStartRequest,
) -> Result<TranslationStartResponse, TranslationCommandError> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || start_translation_backend(&app, &state, request))
        .await
        .map_err(|err| {
            TranslationCommandError::new(format!("Translation start task failed: {err}"))
        })?
        .map_err(TranslationCommandError::from)
}

/// Completed passages remain private until the ordinary document writer publishes the draft.
#[tauri::command]
pub fn list_translation_checkpoints<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<Vec<super::runtime::checkpoint::Summary>, String> {
    super::runtime::checkpoint::list(&app)
}

#[tauri::command]
pub fn discard_translation_checkpoint<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, TranslationState>,
    request: TranslationStartRequest,
) -> Result<(), String> {
    let _claim = state.claim_job(
        &request.settings_id(&request.document_url),
        &request.model_id,
    )?;
    super::runtime::checkpoint::discard(&app, &request)
}

/// Read finalized passages from the active job's in-memory draft.
#[tauri::command]
pub fn translation_live_draft_page<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
    state: tauri::State<'_, TranslationState>,
    job_id: String,
    offset: usize,
    limit: usize,
) -> Result<super::types::LiveDraftPage, TranslationCommandError> {
    if window.label() != "main" {
        return Err(TranslationCommandError::new(
            "Live drafts require the main reader window.".into(),
        ));
    }
    state
        .live_draft_page(&job_id, offset, limit)
        .map_err(TranslationCommandError::from)
}

/// The WebView sends only the choice; the worker owns the validated English DOM.
#[tauri::command]
pub fn translation_review_decide<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
    state: tauri::State<'_, TranslationState>,
    job_id: String,
    review_id: usize,
    use_english: bool,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Passage review requires the main reader window.".into());
    }
    state.decide_review(&job_id, review_id, use_english)
}

/// Request cancellation for a translation job.
#[tauri::command]
pub fn translation_cancel<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: tauri::State<'_, TranslationState>,
    request: TranslationCancelRequest,
) -> Result<(), TranslationCommandError> {
    let id = request.job_id.clone();
    cancel_translation_backend(state.inner(), request).map_err(TranslationCommandError::from)?;
    super::runtime::checkpoint::discard_active(&app, &id).map_err(TranslationCommandError::from)
}

/// List durable translated document variants.
///
/// Translated variants are durable generated documents, so listing them stays
/// separate from the normal upload list while sharing the same reader/search
/// storage underneath.
#[tauri::command]
pub async fn translation_list_documents<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<Vec<TranslatedDocumentInfo>, TranslationCommandError> {
    tauri::async_runtime::spawn_blocking(move || list_translated_documents_storage(&app))
        .await
        .map_err(|err| {
            TranslationCommandError::new(format!("Translation list task failed: {err}"))
        })?
        .map_err(TranslationCommandError::from)
}

/// The supplied ID addresses the derived variant. Its source upload has a separate lifetime.
#[tauri::command]
pub async fn translation_delete_document<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    request: TranslationDeleteRequest,
) -> Result<TranslationDeleteResponse, TranslationCommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        delete_translated_document_storage(&app, &request.id)
    })
    .await
    .map_err(|err| TranslationCommandError::new(format!("Translation delete task failed: {err}")))?
    .map_err(TranslationCommandError::from)
}

#[cfg(test)]
#[path = "tests/commands/mod.rs"]
pub(in crate::translation) mod tests;

/// Export a saved translation and its unchanged import using a native save picker.
#[tauri::command]
pub async fn translation_export_pair<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::WebviewWindow<R>,
    id: String,
) -> Result<bool, String> {
    if window.label() != "main" {
        return Err("Export requires the main reader window.".into());
    }
    tauri::async_runtime::spawn_blocking(move || super::export_pair::export(&app, &id))
        .await
        .map_err(|err| format!("Translation export task failed: {err}"))?
}
