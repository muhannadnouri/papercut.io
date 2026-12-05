//! Offline document translation.
//!
//! Follow a desktop job from `commands::translation_start` through `runner`
//! into `runner/hy_document.rs`. That module loads a sanitized reader snapshot
//! from `source`, opens one `hy_mt3::Session`, and drives the passage loop.
//! `passage_markup` owns link destinations and rebuilds checked English markup.
//! Its `recovery` submodule retries eligible refusals before the final save.
//! `runner/hy_document/live_draft.rs` projects completed passages for the UI.
//! `storage` writes the English variant, and `export_pair` pairs it with the
//! verified original when the reader requests a portable ZIP.
//!
//! Translation is intentionally separate from `document_uploads` and
//! `native_tts`: upload parsers keep producing safe source + section records,
//! while this feature consumes that stable contract and creates translated
//! document variants through a feature-gated native engine.

mod capabilities;
pub(crate) mod commands;
mod config;
mod export_pair;
mod hash;
mod html;
mod hy_mt3;
mod hy_slots;
mod llama_device;
mod model_install;
mod model_store;
mod passage_markup;
mod runner;
mod source;
mod state;
mod storage;
mod types;

pub use state::TranslationState;
