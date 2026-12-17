//! Verify the pinned model, device selection, cancellation and passage ordering.
use super::*;

#[test]
#[ignore = "requires the pinned local Hy-MT3-7B Q4_K_M vocabulary"]
fn recognizes_native_template_and_both_end_tokens() {
    use super::device::Runtime;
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
    let hardware = super::device::hardware().unwrap();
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
