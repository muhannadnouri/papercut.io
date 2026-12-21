//! Offline document translation.
//!
//! Commands reserve the job slot before dispatching to `runtime`, which reads a sanitized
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
mod retry_plan;
mod runtime;
mod source;
mod state;
mod storage;
mod table_cells;
mod types;

#[cfg(all(test, not(mobile), feature = "native-translation-llama"))]
#[path = "tests/acceptance/pdf_reading_copy.rs"]
mod pdf_reading_copy_acceptance;

const DEFAULT_TRANSLATION_QUALITY_MODE: &str = "balanced";

pub use state::TranslationState;
