//! Offline document translation.
//!
//! Document commands admit work through `runtime`, which reads a sanitized
//! document from `source` and opens one Hy-MT3 `inference::Session` per job.
//! `runtime/document.rs` drives the passage loop. `passage_markup` plans and
//! checks translated markup against the original; `passage_markup/recovery.rs`
//! retries eligible refusals. The runtime publishes live pages and retries saved
//! paragraphs in `runtime/document/`.
//!
//! `models/` owns the pinned catalog, verified files, installation and removal.
//! `storage` saves translated variants, `export_pair` pairs a variant with its
//! verified source and `library_transfer` handles portable saved drafts.
//!
//! `tests/` holds command and document regressions and shared reader fixtures.
//! Its `acceptance/` suites exercise the shipping path with real local weights.
//! Historical experiments and results are indexed in the translation documentation.

mod capabilities;
pub(crate) mod commands;
mod export_pair;
mod hash;
mod html;
mod inference;
pub(crate) mod library_transfer;
mod models;
mod passage_markup;
mod runtime;
mod source;
mod state;
mod storage;
mod types;

const DEFAULT_TRANSLATION_QUALITY_MODE: &str = "balanced";

pub use state::TranslationState;

#[cfg(all(target_os = "ios", target_abi = "sim"))]
pub(crate) fn simulator_smoke() {
    std::thread::spawn(|| {
        let dir = std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join("Documents");
        let run = || -> Result<String, String> {
            let model = inference::Session::load(&dir.join("model.gguf"), true)?;
            let mut report = format!("PASS {}", model.device);
            for (lang, text, expected) in [("es", "El gato duerme.", "cat"), ("fr", "Le chien dort.", "dog")] {
                let draft = model.generate(lang, text, || Ok(()))?.map_err(|reason| format!("{reason:?}"))?;
                if !draft.to_lowercase().contains(expected) {
                    return Err(format!("{lang}: {draft}"));
                }
                report.push_str(&format!("\n{lang}: {draft}"));
            }
            Ok(report)
        };
        std::fs::write(dir.join("result.tmp"), run().unwrap_or_else(|e| format!("FAIL {e}"))).unwrap();
        std::fs::rename(dir.join("result.tmp"), dir.join("result.txt")).unwrap();
    });
}
