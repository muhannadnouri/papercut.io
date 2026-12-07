//! Admit document jobs before reading files or acquiring the model.
use super::models::catalog::{manifest_by_id, resolve_translation_model_dir};
use super::state::TranslationState;
use super::types::{
    TranslationCancelRequest, TranslationJobProgress, TranslationStartRequest,
    TranslationStartResponse,
};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::Emitter;

pub(in crate::translation) mod checkpoint;
mod document;
mod lifecycle;

pub(super) fn start_translation<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    state: &TranslationState,
    request: TranslationStartRequest,
) -> Result<TranslationStartResponse, String> {
    let manifest = manifest_by_id(&request.model_id)
        .ok_or("Translation model is not in the planned catalog")?;
    if !super::inference::COMPILED {
        return Err("Hy-MT3 is not compiled in this build".into());
    }
    if !matches!(request.source_language.as_str(), "fr" | "es")
        || request.target_language != "en"
        || request.quality_mode != super::DEFAULT_TRANSLATION_QUALITY_MODE
    {
        return Err("Hy-MT3 does not support the requested language pair or quality mode".into());
    }
    document::start(app, state, request, manifest)
}

pub(super) fn cancel_translation(
    state: &TranslationState,
    request: TranslationCancelRequest,
) -> Result<(), String> {
    state.cancel(&request.job_id)
}

/// Emit progress through the single event name the React hook listens to.
fn emit_translation_progress<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    progress: TranslationJobProgress,
) -> Result<(), String> {
    if progress.review.is_some() {
        app.emit_to("main", "translation-progress", progress)
    } else {
        app.emit("translation-progress", progress)
    }
    .map_err(|err| format!("Failed to emit translation progress: {err}"))
}

/// Check the cooperative cancellation set without exposing the lock shape.
fn is_cancelled(
    cancelled_jobs: &Arc<Mutex<HashSet<String>>>,
    job_id: &str,
) -> Result<bool, String> {
    let cancelled = cancelled_jobs
        .lock()
        .map_err(|_| "Translation cancellation lock poisoned".to_string())?;
    Ok(cancelled.contains(job_id))
}

/// Remove a completed/cancelled job id so a later retry starts cleanly.
fn clear_cancelled(
    cancelled_jobs: &Arc<Mutex<HashSet<String>>>,
    job_id: &str,
) -> Result<(), String> {
    let mut cancelled = cancelled_jobs
        .lock()
        .map_err(|_| "Translation cancellation lock poisoned".to_string())?;
    cancelled.remove(job_id);
    Ok(())
}
