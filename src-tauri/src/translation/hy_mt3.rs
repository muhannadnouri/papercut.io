//! Hy-MT3 inference with independent sequences in a fresh context and one model load per job.

use std::path::Path;

pub(super) const COMPILED: bool = cfg!(all(not(mobile), feature = "native-translation-llama"));

pub(super) type PassageDraft = Result<String, GenerationLimit>;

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
    #[cfg(all(test, not(mobile), feature = "native-translation-llama"))]
    pub(super) trial_grammar: Option<fn(&str) -> String>,
    #[cfg(all(test, not(mobile), feature = "native-translation-llama"))]
    pub(super) trial_instruction: Option<&'static str>,
    pub(super) device: String,
    pub(super) supports_two_passages: bool,
    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    model: llama_cpp_2::model::LlamaModel,
    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    backend: &'static llama_cpp_2::llama_backend::LlamaBackend,
}
#[cfg(any(mobile, not(feature = "native-translation-llama")))]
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

#[cfg(all(not(mobile), feature = "native-translation-llama"))]
impl Session {
    /// Bind the device label to the same offload settings used to load the weights. A
    /// separate capability probe can see a GPU even when this session runs on the CPU.
    pub(super) fn load(model_path: &Path, acceleration: bool) -> Result<Self, String> {
        use super::llama_device::{gpu_name, supports_two_passages, Runtime};
        use llama_cpp_2::model::{params::LlamaModelParams, LlamaModel};
        if !model_path.is_file() {
            return Err("The local Hy-MT3 7B weights are missing.".into());
        }
        let runtime = Runtime::get()?;
        let backend = &runtime.backend;
        let (params, device, supports_two_passages) =
            if let Some(device) = runtime.selected_gpu(acceleration) {
                let name = gpu_name(device);
                (
                    LlamaModelParams::default()
                        .with_devices(&[device.index])
                        .map_err(|e| format!("Could not select the local Vulkan device: {e}"))?
                        .with_n_gpu_layers(99),
                    format!("{name} (Vulkan GPU)"),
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
            .map_err(|e| format!("Could not load the Hy-MT3 7B model: {e}"))?;
        log::info!("Hy-MT3 using {device}");
        Ok(Self {
            #[cfg(test)]
            trial_grammar: None,
            #[cfg(test)]
            trial_instruction: None,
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

    /// Offline benchmark only. Score the two Qwen3 answer tokens in a fresh
    /// non-thinking context; source, draft and logits never leave this process.
    #[cfg(test)]
    pub(super) fn review_choice(&self, question: &str) -> char {
        use llama_cpp_2::{
            context::params::LlamaContextParams, llama_batch::LlamaBatch, model::AddBos,
        };
        let prompt = format!("<|im_start|>user\n{question} /no_think<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n");
        let tokens = self.model.str_to_token(&prompt, AddBos::Never).unwrap();
        assert!(tokens.len() < 8192);
        let mut ctx = self
            .model
            .new_context(
                self.backend,
                LlamaContextParams::default()
                    .with_n_ctx(std::num::NonZeroU32::new(8192))
                    .with_n_batch(tokens.len() as u32),
            )
            .unwrap();
        let mut batch = LlamaBatch::new(tokens.len(), 1);
        batch.add_sequence(&tokens, 0, false).unwrap();
        ctx.decode(&mut batch).unwrap();
        let logits = ctx.get_logits();
        let score = |label| {
            let ids = self.model.str_to_token(label, AddBos::Never).unwrap();
            assert_eq!(ids.len(), 1);
            logits[ids[0].0 as usize]
        };
        if score("A") > score("B") {
            'A'
        } else {
            'B'
        }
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

        let instruction = INSTRUCTION;
        #[cfg(test)]
        let instruction = self.trial_instruction.unwrap_or(instruction);
        let model = &self.model;
        let message =
            LlamaChatMessage::new("user".into(), format!("{instruction}{paragraph_html}"))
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
            #[cfg(test)]
            if std::env::var_os("PAPERCUT_TEST_TOKEN_COUNTS").is_some() {
                eprintln!(
                    "budget_prompt={} context={context_limit} output_reserve={}",
                    tokens.len(),
                    Self::MAX_OUTPUT
                );
            }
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
        let allocation = if count == 2 && !crate::translation::hy_slots::admit_pair(context_tokens)
        {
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
            ]).with_tokens(&tokens);
            // Only generated tokens belong to the output grammar. Seed the normal
            // sampler with the prompt before attaching the research-only constraint.
            #[cfg(test)]
            let sampler = if let Some(grammar_for) = self.trial_grammar {
                let grammar = grammar_for(inputs[source_index]);
                let guard = LlamaSampler::grammar(&self.model, &grammar, "root")
                    .map_err(|_| "Could not initialize the trial output grammar")?;
                LlamaSampler::chain_simple([guard, sampler])
            } else {
                sampler
            };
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
                    #[cfg(test)]
                    if std::env::var_os("PAPERCUT_TEST_TOKEN_COUNTS").is_some() {
                        eprintln!("budget_generated={offset}");
                    }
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

#[cfg(any(test, all(not(mobile), feature = "native-translation-llama")))]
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
    #[ignore = "requires the pinned local Hy-MT3-7B Q4_K_M vocabulary"]
    fn recognizes_native_template_and_both_end_tokens() {
        use super::super::llama_device::Runtime;
        use llama_cpp_2::model::{params::LlamaModelParams, AddBos, LlamaChatMessage, LlamaModel};

        let path = std::env::var_os("PAPERCUT_HY_MT3_MODEL").expect("set PAPERCUT_HY_MT3_MODEL");
        let backend = &Runtime::get().unwrap().backend;
        let model = LlamaModel::load_from_file(
            backend,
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
        let session = Session::load(Path::new(&model), true).unwrap();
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
    fn cpu_only_job_accepts_a_hardware_probe_while_loaded() {
        let path = std::env::var_os("PAPERCUT_HY_MT3_MODEL").expect("set PAPERCUT_HY_MT3_MODEL");
        let session = Session::load(Path::new(&path), false).unwrap();
        assert!(session.device.ends_with("(CPU)") || session.device == "CPU");
        assert!(!session.supports_two_passages);
        let hardware = super::super::llama_device::hardware().unwrap();
        println!(
            "Available hardware: {hardware:?}; selected: {}",
            session.device
        );
    }

    #[test]
    #[ignore = "requires the pinned local Hy-MT3-7B Q4_K_M weights"]
    fn interrupts_a_passage_during_generation() {
        let model = std::env::var_os("PAPERCUT_HY_MT3_MODEL").expect("set PAPERCUT_HY_MT3_MODEL");
        let session = Session::load(Path::new(&model), true).unwrap();
        let mut checks = 0;
        let result = session.generate("es", "<p>El gato duerme en la casa.</p>", || {
            checks += 1;
            // Cancel after prompt evaluation, before any text is returned.
            if checks == 3 {
                Err("Translation cancelled".into())
            } else {
                Ok(())
            }
        });
        assert_eq!(result, Err("Translation cancelled".into()));
    }

    #[test]
    #[ignore = "requires the pinned local Hy-MT3-7B Q4_K_M weights"]
    fn translates_two_distinct_passages_in_source_order() {
        let model = std::env::var_os("PAPERCUT_HY_MT3_MODEL").expect("set PAPERCUT_HY_MT3_MODEL");
        let session = Session::load(Path::new(&model), true).unwrap();
        let [long, short] = session
            .generate_pair(
                "es",
                [
                    "<p>El gato duerme en la casa mientras el perro corre por el jardín.</p>",
                    "<p>Hola.</p>",
                ],
                || Ok(()),
            )
            .unwrap();
        assert!(short.unwrap().to_lowercase().contains("hello"));
        let long = long.unwrap().to_lowercase();
        assert!(long.contains("cat") && long.contains("dog"), "{long}");
    }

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
