//! Offline document translation feature.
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
