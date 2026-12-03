//! Hy-MT3 inference with a fresh context per passage and one model load per job.

use std::path::Path;

pub(super) const COMPILED: bool = cfg!(all(not(mobile), feature = "native-translation-llama"));

/// A one-paragraph preview has no saved source fallback, so an unfinished reply becomes an error.
pub(super) fn translate(path: &Path, lang: &str, html: &str) -> Result<String, String> {
    if !matches!(lang, "es" | "fr") {
        return Err("Choose Spanish or French for English translation.".into());
    }
    Session::load(path)?
        .generate(lang, html, || Ok(()))?
        .ok_or_else(|| "Hy-MT3 could not finish this paragraph.".into())
}

pub(super) struct Session {
    pub(super) device: String,
    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    model: llama_cpp_2::model::LlamaModel,
    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    backend: llama_cpp_2::llama_backend::LlamaBackend,
}
#[cfg(any(mobile, not(feature = "native-translation-llama")))]
impl Session {
    pub(super) fn load(_: &Path) -> Result<Self, String> {
        Err("Hy-MT3 is unavailable in this build.".into())
    }
    pub(super) fn generate(
        &self,
        _: &str,
        _: &str,
        _: impl FnMut() -> Result<(), String>,
    ) -> Result<Option<String>, String> {
        Err("Hy-MT3 is unavailable in this build.".into())
    }
}

#[cfg(all(not(mobile), feature = "native-translation-llama"))]
impl Session {
    /// Bind the device label to the same offload settings used to load the weights. A
    /// separate capability probe can see a GPU even when this session runs on the CPU.
    pub(super) fn load(model_path: &Path) -> Result<Self, String> {
        use super::llama_device::preferred_vulkan_device;
        use llama_cpp_2::{
            llama_backend::LlamaBackend,
            model::{params::LlamaModelParams, LlamaModel},
        };
        if !model_path.is_file() {
            return Err("The local Hy-MT3 7B weights are missing.".into());
        }
        // The llama.cpp backend is process-wide and held for the lifetime of the job.
        let mut backend = LlamaBackend::init()
            .map_err(|_| "The local llama.cpp runtime is busy. Try again shortly.".to_string())?;
        backend.void_logs();
        let (params, device) = if let Some(device) = preferred_vulkan_device(&backend) {
            let name = if device.description.is_empty() {
                device.name
            } else {
                device.description
            };
            (
                LlamaModelParams::default()
                    .with_devices(&[device.index])
                    .map_err(|e| format!("Could not select the local Vulkan device: {e}"))?
                    .with_n_gpu_layers(99),
                format!("{name} (Vulkan GPU)"),
            )
        } else {
            let cpu = llama_cpp_2::list_llama_ggml_backend_devices()
                .into_iter()
                .find(|d| d.backend.eq_ignore_ascii_case("CPU") && !d.description.is_empty())
                .map(|d| format!("{} (CPU)", d.description))
                .unwrap_or_else(|| "CPU".into());
            (LlamaModelParams::default().with_n_gpu_layers(0), cpu)
        };
        let model = LlamaModel::load_from_file(&backend, model_path, &params)
            .map_err(|e| format!("Could not load the Hy-MT3 7B model: {e}"))?;
        log::info!("Hy-MT3 using {device}");
        Ok(Self {
            model,
            backend,
            device,
        })
    }

    /// A fresh context isolates each passage. Only a complete UTF-8 reply ending at a stop token
    /// reaches the renderer. Returning `None` lets a document job retain this passage and continue.
    pub(super) fn generate(
        &self,
        source_language: &str,
        paragraph_html: &str,
        mut check_cancelled: impl FnMut() -> Result<(), String>,
    ) -> Result<Option<String>, String> {
        use llama_cpp_2::{
            context::params::LlamaContextParams,
            llama_batch::LlamaBatch,
            model::{AddBos, LlamaChatMessage},
            sampling::LlamaSampler,
        };
        use std::{
            num::NonZeroU32,
            time::{Duration, Instant},
        };
        const CONTEXT: usize = 8192;
        const MAX_OUTPUT: usize = 1024;
        // Match the benchmark's single user message. The GGUF supplies its own chat template.
        const INSTRUCTION: &str = "\
### Task
Translate the user-facing text within the following HTML data into English.
### Strict Rules
1. Structure Preservation: You MUST preserve the original HTML data structure, nesting, hierarchy, and indentation exactly as they are.
2. Selective Translation: Translate ONLY the visible, user-facing text content/values.
3. Strict Non-Translation: NEVER translate or alter code tags, keys, properties, object names, or variable placeholders. Leave them exactly in their original English/code form.
### Source Data
";

        if !matches!(source_language, "es" | "fr") {
            return Err("Choose Spanish or French for English translation.".into());
        }
        let model = &self.model;
        let message =
            LlamaChatMessage::new("user".into(), format!("{INSTRUCTION}{paragraph_html}"))
                .map_err(|e| format!("Invalid paragraph text: {e}"))?;
        let template = model
            .chat_template(None)
            .map_err(|e| format!("Could not read the Hy-MT3 chat template: {e}"))?;
        let prompt = model
            .apply_chat_template(&template, &[message], true)
            .map_err(|e| format!("Could not apply the Hy-MT3 chat template: {e}"))?;
        let tokens = model
            .str_to_token(&prompt, AddBos::Never)
            .map_err(|e| format!("Could not tokenize the Hy-MT3 paragraph: {e}"))?;
        if tokens.is_empty() || tokens.len() + MAX_OUTPUT > CONTEXT {
            return Ok(None);
        }
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(6) as i32);
        let context_params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(CONTEXT as u32))
            .with_n_batch(tokens.len() as u32)
            .with_n_threads(threads)
            .with_n_threads_batch(threads);
        let mut context = model
            .new_context(&self.backend, context_params)
            .map_err(|e| format!("Could not allocate the Hy-MT3 paragraph context: {e}"))?;
        let mut batch = LlamaBatch::new(tokens.len(), 1);
        batch
            .add_sequence(&tokens, 0, false)
            .map_err(|e| format!("Could not prepare the Hy-MT3 paragraph: {e}"))?;
        check_cancelled()?;
        let deadline = Instant::now() + Duration::from_secs(240);
        context
            .decode(&mut batch)
            .map_err(|e| format!("Could not evaluate the Hy-MT3 paragraph: {e}"))?;
        let mut sampler = LlamaSampler::chain_simple([
            LlamaSampler::penalties(CONTEXT as i32, 1.05, 0.0, 0.0),
            LlamaSampler::top_k(20),
            LlamaSampler::top_p(0.6, 1),
            LlamaSampler::temp(0.7),
            LlamaSampler::dist(42),
        ])
        .with_tokens(&tokens);
        // BPE pieces can each contain only part of a UTF-8 character.
        let mut output = Vec::new();
        for offset in 0..MAX_OUTPUT {
            check_cancelled()?;
            if Instant::now() >= deadline {
                return Ok(None);
            }
            // llama_sampler_sample accepts the token into the sampler's history.
            let token = sampler.sample(&context, batch.n_tokens() - 1);
            if model.is_eog_token(token) || token == model.token_eos() {
                let Ok(text) = String::from_utf8(output) else {
                    return Ok(None);
                };
                let output = text.trim();
                if output.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(output.to_owned()));
            }
            output.extend(
                model
                    // The pinned vocabulary has a maximum token length of 256 bytes.
                    .token_to_piece_bytes(token, 256, false, None)
                    .map_err(|e| format!("Could not decode the Hy-MT3 preview text: {e}"))?,
            );
            batch.clear();
            batch
                .add(token, (tokens.len() + offset) as i32, &[0], true)
                .map_err(|e| format!("Could not prepare the next Hy-MT3 token: {e}"))?;
            context
                .decode(&mut batch)
                .map_err(|e| format!("Could not generate the Hy-MT3 paragraph: {e}"))?;
        }
        Ok(None)
    }
}

#[cfg(all(not(mobile), test, feature = "native-translation-llama"))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the pinned local Hy-MT3-7B Q4_K_M vocabulary"]
    fn recognizes_native_template_and_both_end_tokens() {
        use llama_cpp_2::llama_backend::LlamaBackend;
        use llama_cpp_2::model::{params::LlamaModelParams, AddBos, LlamaChatMessage, LlamaModel};

        let path = std::env::var_os("PAPERCUT_HY_MT3_MODEL").expect("set PAPERCUT_HY_MT3_MODEL");
        let mut backend = LlamaBackend::init().unwrap();
        backend.void_logs();
        let model = LlamaModel::load_from_file(
            &backend,
            path,
            &LlamaModelParams::default().with_vocab_only(true),
        )
        .unwrap();
        let message = LlamaChatMessage::new("user".into(), "Bonjour!".into()).unwrap();
        let template = model.chat_template(None).unwrap();
        assert_eq!(
            model
                .apply_chat_template(&template, &[message], true)
                .unwrap(),
            "<|startoftext|>Bonjour!<|extra_0|>"
        );
        for marker in ["<|eos|>", "<|endoftext|>"] {
            let tokens = model.str_to_token(marker, AddBos::Never).unwrap();
            assert_eq!(tokens.len(), 1);
            assert!(model.is_eog_token(tokens[0]), "{marker}");
        }
    }

    #[test]
    #[ignore = "requires the pinned local Hy-MT3-7B Q4_K_M weights"]
    fn translates_a_real_spanish_paragraph() {
        let model = std::env::var_os("PAPERCUT_HY_MT3_MODEL").expect("set PAPERCUT_HY_MT3_MODEL");
        let session = Session::load(Path::new(&model)).unwrap();
        let start = std::time::Instant::now();
        let english = session
            .generate(
                "es",
                "<p>El <em data-pc=\"0\">gato</em> duerme en la casa.</p>",
                || Ok(()),
            )
            .unwrap();
        let english = english.expect("translated passage");
        assert!(!session.device.is_empty());
        println!(
            "device {}, elapsed {:?}, English {english}",
            session.device,
            start.elapsed()
        );
        let lower = english.to_lowercase();
        assert!(lower.contains("cat") && lower.contains("sleep") && lower.contains("house"));
    }

    #[test]
    #[ignore = "requires the pinned local Hy-MT3-7B Q4_K_M weights"]
    fn interrupts_a_passage_during_generation() {
        let model = std::env::var_os("PAPERCUT_HY_MT3_MODEL").expect("set PAPERCUT_HY_MT3_MODEL");
        let session = Session::load(Path::new(&model)).unwrap();
        let mut checks = 0;
        let result = session.generate("es", "<p>El gato duerme en la casa.</p>", || {
            checks += 1;
            // The first check admits the prompt, the second admits the first token.
            if checks == 3 {
                Err("Translation cancelled".into())
            } else {
                Ok(())
            }
        });
        assert_eq!(result, Err("Translation cancelled".into()));
    }

    #[test]
    fn rejects_missing_weights_and_unsupported_language() {
        let path = Path::new("");
        assert!(translate(path, "fr", "Bonjour")
            .unwrap_err()
            .contains("missing"));
        assert!(translate(path, "de", "Hallo")
            .unwrap_err()
            .contains("Spanish or French"));
    }
}
