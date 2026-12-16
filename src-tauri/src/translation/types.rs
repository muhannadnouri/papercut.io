//! Serde DTOs crossing the offline-translation Tauri boundary.
//!
//! Keep this module as the leaf of the translation tree. Commands, stubs, and
//! future native engines should share these structs instead of inventing
//! frontend-specific shapes in each layer.

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
/// Stable command error code plus the original diagnostic detail.
pub(crate) struct TranslationCommandError {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl TranslationCommandError {
    pub(crate) fn new(message: String) -> Self {
        Self {
            code: translation_error_code(&message),
            message,
        }
    }
}

impl From<String> for TranslationCommandError {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

pub(super) const DRAFT_EXISTS: &str =
    "An English draft already exists for these settings. Open the saved draft to review it.";

/// Classify expected user-actionable failures without changing internal error types.
fn translation_error_code(message: &str) -> &'static str {
    if message == DRAFT_EXISTS {
        return "draft-exists";
    }
    let message = message.to_ascii_lowercase();
    if message.contains("cancelled") {
        return "operation-cancelled";
    }
    if message.contains("not compiled") || message.contains("only available in") {
        return "translation-unavailable";
    }
    if message.contains("must be installed before translation")
        || message.contains("offline translation model") && message.contains("is not installed")
    {
        return "model-not-installed";
    }
    if message.contains("not in the planned catalog") || message.contains("does not support") {
        return "unsupported-translation-option";
    }
    if message.contains("already in progress")
        || message.contains("already being translated")
        || message.contains("already being installed or removed")
    {
        return "operation-in-progress";
    }
    if message.contains("source document was not found") {
        return "source-not-found";
    }
    if message.starts_with("no passages could be translated") {
        return "no-accepted-passages";
    }
    if message.contains("no matching reader passages") {
        return "no-translatable-text";
    }
    if message.contains("translated document variant was not found") {
        return "translated-document-not-found";
    }
    "translation-failed"
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationCapabilities {
    pub(crate) available: bool,
    pub(crate) backend: String,
    pub(crate) reason: String,
    pub(crate) platform: String,
    pub(crate) default_quality_mode: String,
    pub(crate) models: Vec<TranslationModelInfo>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationModelInfo {
    pub(crate) id: String,
    pub(crate) available: bool,
    pub(crate) name: String,
    pub(crate) engine: String,
    pub(crate) tier: String,
    pub(crate) manifest_state: String,
    pub(crate) source_languages: Vec<String>,
    pub(crate) target_languages: Vec<String>,
    pub(crate) default_quality_mode: String,
    pub(crate) recommended_platforms: Vec<String>,
    pub(crate) license_notes: String,
    pub(crate) download_bytes: u64,
    pub(crate) size_notes: String,
    pub(crate) notes: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationModelStatus {
    pub(crate) model_id: String,
    pub(crate) installed: bool,
    /// Owned files may be removable even when model verification fails.
    pub(crate) has_stored_files: bool,
    pub(crate) installing: bool,
    pub(crate) model_dir: Option<String>,
    pub(crate) source_url: String,
    pub(crate) source_label: String,
    pub(crate) archive_bytes: u64,
    pub(crate) installed_bytes: u64,
    pub(crate) sha256: String,
    pub(crate) message: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationModelStatusRequest {
    pub(crate) model_id: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationModelInstallProgress {
    pub(crate) model_id: String,
    pub(crate) status: String,
    pub(crate) message: String,
    pub(crate) downloaded_bytes: u64,
    pub(crate) total_bytes: u64,
    pub(crate) percent: u8,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationModelInstallResponse {
    pub(crate) model_id: String,
    pub(crate) model_dir: String,
    pub(crate) bytes: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationModelRemoveResponse {
    pub(crate) model_id: String,
    pub(crate) removed: bool,
    pub(crate) bytes_freed: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationStartRequest {
    #[serde(default)]
    pub(crate) resume: bool,
    #[serde(default)]
    pub(crate) job_id: Option<String>,
    #[serde(default)]
    pub(crate) retry_variant_id: Option<String>,
    pub(crate) document_url: String,
    pub(crate) source_language: String,
    pub(crate) target_language: String,
    pub(crate) model_id: String,
    pub(crate) quality_mode: String,
    #[serde(default = "default_hardware_acceleration")]
    pub(crate) hardware_acceleration: bool,
    #[serde(default)]
    pub(crate) two_passages: bool,
}

fn default_hardware_acceleration() -> bool {
    true
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationHardware {
    pub(crate) gpu_name: Option<String>,
    pub(crate) supports_two_passages: bool,
}

impl TranslationStartRequest {
    /// The original Hy-MT3 variant key included the fixed repair setting. Keeping its bytes
    /// keeps retries and saved reader links tied to the same Library entry.
    pub(super) fn settings_id(&self, source: &str) -> String {
        let mut hash = super::hash::StableHasher::new();
        for part in [
            source,
            &self.source_language,
            &self.target_language,
            &self.model_id,
            &self.quality_mode,
            "off",
        ] {
            hash.write_str(part);
        }
        hash.finish_hex()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationStartResponse {
    pub(crate) pre_kept_fragments: usize,
    pub(crate) document_url: String,
    pub(crate) translated_passages: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) retained_originals: Option<usize>,
    pub(crate) job_id: String,
    pub(crate) status: String,
    pub(crate) message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PassageReview {
    pub(super) id: usize,
    pub(super) original: LiveDraftBlock,
    pub(super) english: LiveDraftBlock,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationJobProgress {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) review: Option<PassageReview>,
    pub(crate) live_draft_blocks: usize,
    pub(crate) pre_kept_fragments: usize,
    pub(crate) translated_passages: usize,
    pub(crate) retained_originals: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) device: Option<String>,
    pub(crate) job_id: String,
    pub(crate) status: String,
    pub(crate) message: String,
    pub(crate) model_id: String,
    pub(crate) elapsed_ms: u64,
    pub(crate) completed_segments: usize,
    pub(crate) total_segments: usize,
    pub(crate) percent: u8,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LiveDraftBlock {
    pub(super) section_ordinal: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) list_marker: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) heading_level: Option<u8>,
    pub(super) reader_passage_path: String,
    pub(super) formatting_review: bool,
    pub(super) simplified_formatting: bool,
    pub(super) language: String,
    pub(super) retained: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) retention_reason: Option<String>,
    pub(super) runs: Vec<LiveDraftRun>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub(super) struct LiveDraftRun {
    pub(super) text: String,
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) small: bool,
    pub(super) superscript: bool,
    pub(super) strikethrough: bool,
    pub(super) underline: bool,
    pub(super) code: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) href: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct LiveDraftPage {
    pub(super) blocks: Vec<LiveDraftBlock>,
    pub(super) total: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationCancelRequest {
    pub(crate) job_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslatedDocumentInfo {
    pub(crate) id: String,
    pub(crate) document_url: String,
    pub(crate) source_document_url: String,
    pub(crate) quality_mode: String,
    pub(crate) translated_passages: Option<usize>,
    pub(crate) retained_originals: usize,
    pub(crate) retryable_originals: Option<usize>,
    pub(crate) title: String,
    pub(crate) source_language: String,
    pub(crate) target_language: String,
    pub(crate) model_id: String,
    pub(crate) status: String,
    pub(crate) created_at_ms: u128,
    pub(crate) updated_at_ms: u128,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationDeleteRequest {
    pub(crate) id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationDeleteResponse {
    pub(crate) id: String,
    pub(crate) deleted: bool,
    pub(crate) bytes_freed: u64,
    pub(crate) message: String,
}
