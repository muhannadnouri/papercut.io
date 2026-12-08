//! Hy-MT3 inference with independent sequences in a fresh context and one model load per job.

pub(super) mod device;
mod slot_budget;

use std::path::Path;

pub(super) const COMPILED: bool = cfg!(feature = "native-translation-llama");

pub(super) type PassageDraft = Result<String, GenerationLimit>;

// The backend-free build shares the result type, but its session exits before generation.
#[cfg_attr(not(feature = "native-translation-llama"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GenerationLimit {
    InputContextLimit,
    OutputTokenLimit,
    InvalidOutput,
    TimedOut,
}

/// A one-paragraph preview has no saved source fallback, so an unfinished reply becomes an error.
pub(super) fn translate(path: &Path, lang: &str, html: &str) -> Result<String, String> {
    if !matches!(lang, "es" | "fr") {
        return Err("Choose Spanish or French for English translation.".into());
    }
    Session::load(path, true)?
        .generate(lang, html, || Ok(()))?
        .map_err(|reason| {
            match reason {
                GenerationLimit::InputContextLimit => {
                    "This paragraph exceeds the Hy-MT3 input context."
                }
                GenerationLimit::OutputTokenLimit => {
                    "Hy-MT3 reached its output limit for this paragraph."
                }
                GenerationLimit::InvalidOutput => {
                    "Hy-MT3 could not produce valid text for this paragraph."
                }
                GenerationLimit::TimedOut => "Hy-MT3 timed out translating this paragraph.",
            }
            .to_owned()
        })
}

pub(super) struct Session {
    pub(super) small_prompt: bool,
    pub(super) device: String,
    pub(super) supports_two_passages: bool,
    #[cfg(feature = "native-translation-llama")]
    model: llama_cpp_2::model::LlamaModel,
    #[cfg(feature = "native-translation-llama")]
    backend: &'static llama_cpp_2::llama_backend::LlamaBackend,
}
#[cfg(not(feature = "native-translation-llama"))]
impl Session {
    pub(super) fn load(_: &Path, _: bool) -> Result<Self, String> {
        Err("Hy-MT3 is unavailable in this build.".into())
    }
    pub(in crate::translation) fn prompt_fits(&self, _: &str) -> Result<bool, String> {
        Err("Hy-MT3 is unavailable in this build.".into())
    }
    pub(super) fn generate_pair(
        &self,
        _: &str,
        _: [&str; 2],
        _: impl FnMut() -> Result<(), String>,
    ) -> Result<[PassageDraft; 2], String> {
        Err("Hy-MT3 is unavailable in this build.".into())
    }
    pub(super) fn generate(
        &self,
        _: &str,
        _: &str,
        _: impl FnMut() -> Result<(), String>,
    ) -> Result<PassageDraft, String> {
        Err("Hy-MT3 is unavailable in this build.".into())
    }
}

#[cfg(feature = "native-translation-llama")]
impl Session {
    /// Bind the device label to the same offload settings used to load the weights. A
    /// separate capability probe can see a GPU even when this session runs on the CPU.
    pub(super) fn load(model_path: &Path, acceleration: bool) -> Result<Self, String> {
        use device::{gpu_name, supports_two_passages, Runtime, GPU_BACKEND};
        use llama_cpp_2::model::{params::LlamaModelParams, LlamaModel};
        if !model_path.is_file() {
            return Err("The local Hy-MT3 weights are missing.".into());
        }
        let runtime = Runtime::get()?;
        let backend = &runtime.backend;
        let (params, device, supports_two_passages) = if let Some(device) =
            runtime.selected_gpu(acceleration)
        {
            let name = gpu_name(device);
            (
                LlamaModelParams::default()
                    .with_devices(&[device.index])
                    .map_err(|e| format!("Could not select the local {GPU_BACKEND} device: {e}"))?
                    .with_n_gpu_layers(99),
                format!("{name} ({GPU_BACKEND} GPU)"),
                supports_two_passages(device),
            )
        } else {
            let cpu = llama_cpp_2::list_llama_ggml_backend_devices()
                .into_iter()
                .find(|d| d.backend.eq_ignore_ascii_case("CPU") && !d.description.is_empty())
                .map(|d| format!("{} (CPU)", d.description))
                .unwrap_or_else(|| "CPU".into());
            (
                LlamaModelParams::default()
                    .with_devices(&[])
                    .map_err(|e| format!("Could not select CPU translation: {e}"))?
                    .with_n_gpu_layers(0),
                cpu,
                false,
            )
        };
        let model = LlamaModel::load_from_file(backend, model_path, &params)
            .map_err(|e| format!("Could not load the Hy-MT3 model: {e}"))?;
        log::info!("Hy-MT3 using {device}");
        Ok(Self {
            small_prompt: false,
            model,
            backend,
            device,
            supports_two_passages,
        })
    }

    pub(super) fn generate(
        &self,
        lang: &str,
        html: &str,
        mut check_cancelled: impl FnMut() -> Result<(), String>,
    ) -> Result<PassageDraft, String> {
        let [output] = self.generate_slots(lang, [html], &mut check_cancelled)?;
        Ok(output)
    }

    pub(super) fn generate_pair(
        &self,
        lang: &str,
        inputs: [&str; 2],
        mut check_cancelled: impl FnMut() -> Result<(), String>,
    ) -> Result<[PassageDraft; 2], String> {
        self.generate_slots(lang, inputs, &mut || {
            check_cancelled().inspect_err(|_| eprintln!("Hy-MT3 pair cancelled"))
        })
    }

    fn tokenize(
        &self,
        paragraph_html: &str,
    ) -> Result<Vec<llama_cpp_2::token::LlamaToken>, String> {
        use llama_cpp_2::model::{AddBos, LlamaChatMessage};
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

        let model = &self.model;
        // The generic matcher misplaces the user marker for the 1.8B GGUF. Render its signed-off single-turn template.
        if self.small_prompt {
            let prompt = format!("<｜hy_begin▁of▁sentence｜><｜hy_User｜>{INSTRUCTION}{paragraph_html}<｜hy_Assistant｜>");
            return model
                .str_to_token(&prompt, AddBos::Never)
                .map_err(|e| format!("Could not tokenize the Hy-MT3 paragraph: {e}"));
        }
        let message =
            LlamaChatMessage::new("user".into(), format!("{INSTRUCTION}{paragraph_html}"))
                .map_err(|e| format!("Invalid paragraph text: {e}"))?;
        let template = model
            .chat_template(None)
            .map_err(|e| format!("Could not read the Hy-MT3 chat template: {e}"))?;
        let prompt = model
            .apply_chat_template(&template, &[message], true)
            .map_err(|e| format!("Could not apply the Hy-MT3 chat template: {e}"))?;
        model
            .str_to_token(&prompt, AddBos::Never)
            .map_err(|e| format!("Could not tokenize the Hy-MT3 paragraph: {e}"))
    }

    const MAX_OUTPUT: usize = 1024;
    const CONTEXT: usize = 8192;

    pub(in crate::translation) fn prompt_fits(&self, input: &str) -> Result<bool, String> {
        let n = self.tokenize(input)?.len();
        Ok(n > 0 && n <= Self::CONTEXT - Self::MAX_OUTPUT)
    }

    fn paired_context_tokens(longest_prompt: usize) -> u32 {
        (2 * (longest_prompt + Self::MAX_OUTPUT).next_multiple_of(256)) as u32
    }

    fn generate_slots<const N: usize>(
        &self,
        lang: &str,
        inputs: [&str; N],
        check_cancelled: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<[PassageDraft; N], String> {
        use llama_cpp_2::{
            context::params::LlamaContextParams, llama_batch::LlamaBatch, sampling::LlamaSampler,
        };
        use std::{
            num::NonZeroU32,
            time::{Duration, Instant},
        };
        let context_limit = Self::CONTEXT;

        struct Sequence {
            source_index: usize,
            position: i32,
            sampler: LlamaSampler,
            logits_index: Option<i32>,
            bytes: Vec<u8>,
        }

        if !matches!(lang, "es" | "fr") {
            return Err("Choose Spanish or French for English translation.".into());
        }
        let mut outputs = std::array::from_fn(|_| Err(GenerationLimit::TimedOut));
        let mut prompts = Vec::with_capacity(N);
        for (index, input) in inputs.iter().enumerate() {
            let tokens = self.tokenize(input)?;
            if tokens.is_empty() {
                outputs[index] = Err(GenerationLimit::InvalidOutput);
            } else if tokens.len() > context_limit - Self::MAX_OUTPUT {
                outputs[index] = Err(GenerationLimit::InputContextLimit);
            } else {
                prompts.push((index, tokens));
            }
        }
        if prompts.is_empty() {
            return Ok(outputs);
        }
        let count = prompts.len();
        let batch_size = prompts
            .iter()
            .map(|(_, prompt)| prompt.len())
            .sum::<usize>();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(6) as i32);
        let context_tokens = match prompts.as_slice() {
            [(_, first), (_, second)] => Self::paired_context_tokens(first.len().max(second.len())),
            _ => context_limit as u32,
        };
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(context_tokens))
            .with_n_seq_max(count as u32)
            .with_n_batch(batch_size as u32)
            .with_n_threads(threads)
            .with_n_threads_batch(threads);
        check_cancelled()?;
        let allocation = if count == 2 && !slot_budget::admit_pair(context_tokens) {
            Err("memory admission declined".to_string())
        } else {
            self.model
                .new_context(self.backend, params)
                .map_err(|err| err.to_string())
        };
        let mut context = match allocation {
            Ok(context) => context,
            Err(err) if count == 2 => {
                eprintln!("Hy-MT3 pair unavailable ({err}), retrying sequentially");
                for (index, input) in inputs.iter().enumerate() {
                    let [output] = self.generate_slots(lang, [input], check_cancelled)?;
                    outputs[index] = output;
                }
                return Ok(outputs);
            }
            Err(err) => {
                return Err(format!(
                    "Could not allocate the Hy-MT3 paragraph context: {err}"
                ))
            }
        };
        let mut batch = LlamaBatch::new(batch_size, 1);
        let mut sequences = Vec::with_capacity(count);
        for (id, (source_index, tokens)) in prompts.into_iter().enumerate() {
            batch
                .add_sequence(&tokens, id as i32, false)
                .map_err(|e| format!("Could not prepare the Hy-MT3 paragraph: {e}"))?;
            let sampler = LlamaSampler::chain_simple([
                LlamaSampler::penalties(context_limit as i32, 1.05, 0.0, 0.0),
                LlamaSampler::top_k(20),
                LlamaSampler::top_p(0.6, 1),
                LlamaSampler::temp(0.7),
                LlamaSampler::dist(42),
            ])
            .with_tokens(&tokens);
            sequences.push(Sequence {
                source_index,
                position: tokens.len() as i32,
                sampler,
                logits_index: Some(batch.n_tokens() - 1),
                bytes: Vec::new(),
            });
        }
        if count == 2 {
            eprintln!(
                "Hy-MT3 pair active: 2 sequences, 1 context, {} prompt tokens, {context_tokens} context tokens",
                batch.n_tokens()
            );
        }
        let deadline = Instant::now() + Duration::from_secs(240);
        for offset in 0..Self::MAX_OUTPUT {
            check_cancelled()?;
            if Instant::now() >= deadline {
                break;
            }
            context
                .decode(&mut batch)
                .map_err(|e| format!("Could not evaluate the Hy-MT3 paragraph: {e}"))?;
            check_cancelled()?;
            if Instant::now() >= deadline {
                break;
            }
            batch.clear();
            for (id, seq) in sequences.iter_mut().enumerate() {
                let Some(index) = seq.logits_index.take() else {
                    continue;
                };
                let token = seq.sampler.sample(&context, index);
                if self.model.is_eog_token(token) || token == self.model.token_eos() {
                    if count == 2 {
                        eprintln!(
                            "Hy-MT3 pair EOG: source_index={} output_tokens={offset}",
                            seq.source_index
                        );
                    }
                    outputs[seq.source_index] = finish_output(std::mem::take(&mut seq.bytes));
                    continue;
                }
                if offset + 1 == Self::MAX_OUTPUT {
                    outputs[seq.source_index] = Err(GenerationLimit::OutputTokenLimit);
                    continue;
                }
                // Accumulate bytes across BPE pieces before decoding UTF-8 at EOG.
                seq.bytes.extend(
                    self.model
                        .token_to_piece_bytes(token, 256, false, None)
                        .map_err(|e| format!("Could not decode the Hy-MT3 preview text: {e}"))?,
                );
                seq.logits_index = Some(batch.n_tokens());
                batch
                    .add(token, seq.position, &[id as i32], true)
                    .map_err(|e| format!("Could not prepare the next Hy-MT3 token: {e}"))?;
                seq.position += 1;
            }
            if count == 2 && offset == 0 {
                eprintln!("Hy-MT3 pair decoded: 2 sequences");
            }
            if batch.n_tokens() == 0 {
                break;
            }
        }
        if count == 2 {
            eprintln!(
                "Hy-MT3 pair finished: {} of 2 complete",
                outputs.iter().filter(|output| output.is_ok()).count()
            );
        }
        Ok(outputs)
    }
}

#[cfg(any(test, feature = "native-translation-llama"))]
fn finish_output(bytes: Vec<u8>) -> PassageDraft {
    let text = String::from_utf8(bytes).map_err(|_| GenerationLimit::InvalidOutput)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        Err(GenerationLimit::InvalidOutput)
    } else {
        Ok(trimmed.to_owned())
    }
}

#[cfg(test)]
mod output_tests {
    use super::*;

    #[test]
    fn accepts_completed_text_and_rejects_empty_or_invalid_utf8() {
        assert_eq!(finish_output(b"  Hello! ".to_vec()), Ok("Hello!".into()));
        assert_eq!(
            finish_output(b"  ".to_vec()),
            Err(GenerationLimit::InvalidOutput)
        );
        assert_eq!(
            finish_output(vec![0xff]),
            Err(GenerationLimit::InvalidOutput)
        );
    }
}

#[cfg(all(not(mobile), test, feature = "native-translation-llama"))]
mod tests {
    use super::*;

    #[test]
    fn paired_context_rounds_each_sequence_after_reserving_the_full_output() {
        assert_eq!(Session::paired_context_tokens(256), 2 * 1280);
        assert_eq!(Session::paired_context_tokens(257), 2 * 1536);
        assert_eq!(Session::paired_context_tokens(8192 - 1024), 2 * 8192);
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

#[cfg(all(test, not(mobile), feature = "native-translation-llama"))]
#[path = "../tests/acceptance/model_device.rs"]
mod model_device_smoke;
