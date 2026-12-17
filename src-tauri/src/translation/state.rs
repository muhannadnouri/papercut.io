//! Runtime state for offline translation jobs and model installs.
//!
//! Keep this small and feature-local. Translation model installation should not
//! reuse the TTS state lock because the two features can install/download
//! independently and may eventually have different cancellation semantics.

use super::types::{LiveDraftBlock, LiveDraftPage};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModelOperation {
    Install,
    Read,
    Remove,
}

#[derive(Default)]
struct TranslationModelActivity {
    backgrounded: bool,
    live_drafts: HashMap<String, Vec<LiveDraftBlock>>,
    active_job: Option<String>,
    accepts_cancel: bool,
    next_review_id: usize,
    pending_reviews: HashMap<String, (usize, std::sync::mpsc::Sender<bool>)>,
    saving_jobs: HashSet<String>,
    explicit_cancellations: HashSet<String>,
    model_operations: HashMap<String, ModelOperation>,
}

#[derive(Clone)]
pub struct TranslationState {
    model_activity: Arc<Mutex<TranslationModelActivity>>,
    pub(crate) cancelled_jobs: Arc<Mutex<HashSet<String>>>,
}

impl Default for TranslationState {
    fn default() -> Self {
        Self {
            model_activity: Arc::new(Mutex::new(TranslationModelActivity {
                backgrounded: cfg!(mobile),
                ..Default::default()
            })),
            cancelled_jobs: Arc::new(Mutex::new(HashSet::new())),
        }
    }
}

impl TranslationState {
    /// Hold job and model admission closed while reset removes their files.
    pub(crate) fn reserve_idle_for_reset(&self) -> Option<impl Drop + '_> {
        let activity = self.model_activity.try_lock().ok()?;
        (activity.active_job.is_none()
            && activity.saving_jobs.is_empty()
            && activity.model_operations.is_empty())
        .then_some(activity)
    }

    /// Cancel only the current owner. A delayed request must leave a resumable checkpoint alone.
    pub(crate) fn cancel(&self, job_id: &str) -> Result<bool, String> {
        let mut cancelled = self
            .cancelled_jobs
            .lock()
            .map_err(|_| "Translation cancellation lock poisoned")?;
        let mut activity = self
            .model_activity
            .lock()
            .map_err(|_| "Translation activity lock poisoned")?;
        if !activity.accepts_cancel || activity.active_job.as_deref() != Some(job_id) {
            return Ok(false);
        }
        if activity.saving_jobs.contains(job_id) {
            return Err("Translation is already being saved; wait for completion".into());
        }
        activity.explicit_cancellations.insert(job_id.into());
        activity.live_drafts.remove(job_id);
        cancelled.insert(job_id.into());
        Ok(true)
    }

    /// Bind each reply to the exact candidate. A delayed double-click cannot
    /// authorize the next passage, even within the same job.
    pub(super) fn request_review(
        &self,
        job: &str,
    ) -> Result<(usize, std::sync::mpsc::Receiver<bool>), String> {
        let mut activity = self
            .model_activity
            .lock()
            .map_err(|_| "Translation activity lock poisoned")?;
        if !activity.live_drafts.contains_key(job) {
            return Err("Translation cancelled".into());
        }
        let id = activity.next_review_id;
        activity.next_review_id += 1;
        let (tx, rx) = std::sync::mpsc::channel();
        activity.pending_reviews.insert(job.into(), (id, tx));
        Ok((id, rx))
    }

    pub(super) fn decide_review(&self, job: &str, id: usize, english: bool) -> Result<(), String> {
        let mut activity = self
            .model_activity
            .lock()
            .map_err(|_| "Translation activity lock poisoned")?;
        let Some((pending, tx)) = activity.pending_reviews.get(job) else {
            return Err("This passage is no longer awaiting review.".into());
        };
        if *pending != id {
            return Err("This passage is no longer awaiting review.".into());
        }
        tx.send(english)
            .map_err(|_| "This translation has ended.")?;
        activity.pending_reviews.remove(job);
        Ok(())
    }

    /// Close the cancellation window before the worker decides whether to discard its checkpoint.
    pub(super) fn close_cancellation(&self, id: &str) -> bool {
        let mut activity = self
            .model_activity
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        activity.accepts_cancel = false;
        activity.explicit_cancellations.remove(id)
    }

    /// The native visibility callback also covers time when WebView timers are suspended.
    /// A job already past the atomic save boundary is allowed to finish committing.
    #[cfg(any(mobile, test))]
    pub(crate) fn set_backgrounded(&self, backgrounded: bool) {
        let mut cancelled = self
            .cancelled_jobs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut activity = self
            .model_activity
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        activity.backgrounded = backgrounded;
        if backgrounded {
            cancelled.extend(
                activity
                    .live_drafts
                    .keys()
                    .filter(|id| !activity.saving_jobs.contains(*id))
                    .cloned(),
            );
        }
    }

    pub(super) fn start_live_draft(&self, job_id: &str) -> Result<LiveDraft<'_>, String> {
        let cancelled = self
            .cancelled_jobs
            .lock()
            .map_err(|_| "Translation cancellation lock poisoned")?;
        if cancelled.contains(job_id) {
            return Err("Translation cancelled".into());
        }
        let mut activity = self
            .model_activity
            .lock()
            .map_err(|_| "Translation activity lock poisoned")?;
        if activity.backgrounded {
            return Err("Translation cancelled".into());
        }
        if activity.live_drafts.contains_key(job_id) {
            return Err("Translation job id is already active".into());
        }
        activity.live_drafts.insert(job_id.into(), Vec::new());
        Ok(LiveDraft {
            state: self,
            job_id: job_id.into(),
        })
    }

    pub(super) fn live_draft_page(
        &self,
        job_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<LiveDraftPage, String> {
        let activity = self
            .model_activity
            .lock()
            .map_err(|_| "Translation activity lock poisoned")?;
        let blocks = activity
            .live_drafts
            .get(job_id)
            .ok_or("Live draft is no longer active")?;
        let start = offset.min(blocks.len());
        let end = start.saturating_add(limit.min(32)).min(blocks.len());
        Ok(LiveDraftPage {
            total: blocks.len(),
            blocks: blocks[start..end].to_vec(),
        })
    }

    /// Serialize cancellation with the last check before the atomic document writer.
    pub(crate) fn claim_save(&self, job_id: &str) -> Result<TranslationSave, String> {
        let cancelled = self
            .cancelled_jobs
            .lock()
            .map_err(|_| "Translation cancellation lock poisoned")?;
        let mut activity = self
            .model_activity
            .lock()
            .map_err(|_| "Translation activity lock poisoned")?;
        if cancelled.contains(job_id) {
            return Err("Translation cancelled".into());
        }
        if !activity.saving_jobs.insert(job_id.into()) {
            return Err("Translation is already being saved".into());
        }
        Ok(TranslationSave {
            activity: self.model_activity.clone(),
            job_id: job_id.into(),
        })
    }

    /// Hold the single translation slot through cancellation cleanup and the final save.
    pub(crate) fn claim_job(
        &self,
        model_id: &str,
        job_id: &str,
    ) -> Result<ActiveTranslationJob, String> {
        let mut activity = self
            .model_activity
            .lock()
            .map_err(|_| "Translation active-job lock poisoned".to_string())?;
        if activity.active_job.is_some() {
            return Err("A translation job is already in progress".into());
        }
        if activity.model_operations.contains_key(model_id) {
            return Err(format!(
                "An operation on translation model {model_id:?} is already in progress"
            ));
        }
        activity.active_job = Some(job_id.into());
        activity.accepts_cancel = !job_id.is_empty();
        Ok(ActiveTranslationJob {
            state: self.clone(),
        })
    }

    /// Serialize installation for one model without blocking unrelated jobs.
    pub(crate) fn claim_model_install(
        &self,
        model_id: &str,
    ) -> Result<TranslationModelOperation, String> {
        self.claim_model_operation(model_id, ModelOperation::Install)
    }

    /// Hold the exclusive model lease during document or paragraph inference.
    pub(crate) fn claim_model_read(
        &self,
        model_id: &str,
    ) -> Result<TranslationModelOperation, String> {
        self.claim_model_operation(model_id, ModelOperation::Read)
    }

    /// Prevent model deletion while any translation job may still use its files.
    ///
    /// Papercut currently runs one foreground translation job, so a global
    /// active-job check is both safer and simpler than tracking engine file
    /// ownership separately.
    pub(crate) fn claim_model_removal(
        &self,
        model_id: &str,
    ) -> Result<TranslationModelOperation, String> {
        self.claim_model_operation(model_id, ModelOperation::Remove)
    }

    pub(crate) fn model_install_active(&self, model_id: &str) -> bool {
        self.model_activity
            .lock()
            .map(|activity| {
                activity.model_operations.get(model_id) == Some(&ModelOperation::Install)
            })
            .unwrap_or(false)
    }

    /// Readers, installers and removers all take an exclusive lease on a model directory.
    fn claim_model_operation(
        &self,
        model_id: &str,
        operation: ModelOperation,
    ) -> Result<TranslationModelOperation, String> {
        let mut activity = self
            .model_activity
            .lock()
            .map_err(|_| "Translation model-operation lock poisoned".to_string())?;
        if operation == ModelOperation::Remove && activity.active_job.is_some() {
            return Err(
                "A translation operation is already in progress; models cannot be removed".into(),
            );
        }
        // A second reader could load both weight sets into the same phone at once.
        if operation == ModelOperation::Read
            && activity
                .model_operations
                .values()
                .any(|op| *op == ModelOperation::Read)
        {
            return Err("A translation model read is already in progress".into());
        }
        if activity.model_operations.contains_key(model_id) {
            return Err(format!(
                "An operation on translation model {model_id:?} is already in progress"
            ));
        }
        activity.model_operations.insert(model_id.into(), operation);
        Ok(TranslationModelOperation {
            model_activity: Arc::clone(&self.model_activity),
            model_id: model_id.into(),
        })
    }
}

pub(super) struct LiveDraft<'a> {
    state: &'a TranslationState,
    job_id: String,
}

impl LiveDraft<'_> {
    pub(super) fn append(&self, batch: Vec<LiveDraftBlock>) -> Result<usize, String> {
        let mut activity = self
            .state
            .model_activity
            .lock()
            .map_err(|_| "Translation activity lock poisoned")?;
        let blocks = activity
            .live_drafts
            .get_mut(&self.job_id)
            .ok_or("Translation cancelled")?;
        blocks.extend(batch);
        Ok(blocks.len())
    }
}

impl Drop for LiveDraft<'_> {
    fn drop(&mut self) {
        if let Ok(mut activity) = self.state.model_activity.lock() {
            activity.live_drafts.remove(&self.job_id);
            activity.pending_reviews.remove(&self.job_id);
        }
    }
}

pub(crate) struct TranslationSave {
    activity: Arc<Mutex<TranslationModelActivity>>,
    job_id: String,
}
impl Drop for TranslationSave {
    fn drop(&mut self) {
        if let Ok(mut activity) = self.activity.lock() {
            activity.saving_jobs.remove(&self.job_id);
        }
    }
}

pub(crate) struct ActiveTranslationJob {
    state: TranslationState,
}

// Release the slot and remove its cancellation flags together so a successor starts cleanly.
impl Drop for ActiveTranslationJob {
    fn drop(&mut self) {
        let mut cancelled = self
            .state
            .cancelled_jobs
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let mut activity = self
            .state
            .model_activity
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(id) = activity.active_job.take() {
            cancelled.remove(&id);
            activity.explicit_cancellations.remove(&id);
        }
        activity.accepts_cancel = false;
    }
}

pub(crate) struct TranslationModelOperation {
    model_activity: Arc<Mutex<TranslationModelActivity>>,
    model_id: String,
}

impl Drop for TranslationModelOperation {
    fn drop(&mut self) {
        if let Ok(mut activity) = self.model_activity.lock() {
            activity.model_operations.remove(&self.model_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TranslationState;

    #[test]
    fn stale_review_clicks_cannot_accept_the_next_passage() {
        let state = TranslationState::default();
        let live = state.start_live_draft("retry").unwrap();
        let (first, answer) = state.request_review("retry").unwrap();
        state.decide_review("retry", first, false).unwrap();
        assert!(!answer.recv().unwrap());
        let (second, answer) = state.request_review("retry").unwrap();
        assert!(state.decide_review("retry", first, true).is_err());
        assert!(answer.try_recv().is_err());
        drop(live);
        assert!(answer.recv().is_err());
        assert!(state.decide_review("retry", second, true).is_err());
    }

    #[test]
    fn backgrounding_cancels_active_passages_and_respects_the_save_boundary() {
        let state = TranslationState::default();
        state.set_backgrounded(false);
        let _active = state.start_live_draft("active").unwrap();
        let _finished = state.start_live_draft("finished").unwrap();
        let _save = state.claim_save("finished").unwrap();
        state.set_backgrounded(true);
        assert!(!state
            .model_activity
            .lock()
            .unwrap()
            .explicit_cancellations
            .contains("active"));
        assert!(state.claim_save("active").is_err());
        assert!(!state.cancelled_jobs.lock().unwrap().contains("finished"));
        assert!(state.start_live_draft("hidden").is_err());
        state.set_backgrounded(false);
        assert!(state.claim_save("active").is_err());
        assert!(state.start_live_draft("fresh").is_ok());
    }

    #[test]
    fn cancellation_and_save_have_one_atomic_cutoff() {
        let state = TranslationState::default();
        let job = state.claim_job("model", "cancel-first").unwrap();
        state.cancel("cancel-first").unwrap();
        assert!(state.close_cancellation("cancel-first"));
        assert!(state.claim_save("cancel-first").is_err());
        drop(job);
        let job = state.claim_job("model", "save-first").unwrap();
        let saving = state.claim_save("save-first").unwrap();
        assert!(state
            .cancel("save-first")
            .unwrap_err()
            .contains("already being saved"));
        let error = super::super::types::TranslationCommandError::new(
            state.cancel("save-first").unwrap_err(),
        );
        assert_ne!(error.code, "operation-cancelled");
        assert!(!state.cancelled_jobs.lock().unwrap().contains("save-first"));
        drop(saving);
        drop(job);
        assert!(state.cancel("save-first").is_ok());
        assert!(!state.cancelled_jobs.lock().unwrap().contains("save-first"));
    }

    #[test]
    fn reset_reserves_only_idle_translation_storage() {
        let state = TranslationState::default();
        let job = state.claim_job("model", "running").unwrap();
        assert!(state.reserve_idle_for_reset().is_none());
        drop(job);
        let install = state.claim_model_install("model").unwrap();
        assert!(state.reserve_idle_for_reset().is_none());
        drop(install);
        let reset = state.reserve_idle_for_reset().unwrap();
        assert!(state.reserve_idle_for_reset().is_none());
        drop(reset);
        assert!(state.claim_job("model", "running").is_ok());
    }

    #[test]
    fn job_slot_stays_exclusive_across_models_until_cleanup() {
        let state = TranslationState::default();
        let guard = state.claim_job("model", "running").expect("first claim");

        assert!(state.claim_job("model", "running").is_err());
        state.cancel("running").unwrap();
        assert!(state.claim_job("other-model", "other").is_err());

        drop(guard);
        assert!(state.claim_job("model", "running").is_ok());
    }

    #[test]
    fn only_one_model_is_loaded_across_sizes() {
        let state = TranslationState::default();
        let small = state.claim_model_read("small").unwrap();
        assert!(state.claim_model_read("large").is_err());
        assert!(state.claim_model_install("large").is_ok());
        drop(small);
        assert!(state.claim_model_read("large").is_ok());
    }

    #[test]
    fn model_removal_and_jobs_cannot_overlap() {
        let state = TranslationState::default();
        let job = state.claim_job("model", "running").expect("job");

        assert!(state.claim_model_removal("model").is_err());
        drop(job);

        let removal = state.claim_model_removal("model").expect("removal");
        assert!(state.claim_job("model", "running").is_err());
        drop(removal);

        assert!(state.claim_job("model", "running").is_ok());

        let install = state.claim_model_install("other-model").expect("install");
        assert!(state.claim_model_removal("other-model").is_err());
        drop(install);

        assert!(state.claim_model_removal("other-model").is_ok());
    }
}
