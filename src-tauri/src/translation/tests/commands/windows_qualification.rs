use super::{fixture, invoke};
use crate::translation::{
    html::parse_html_document, models::catalog::HY_MT3_MANIFEST, source::load_reader_snapshot,
};
use serde_json::{json, Value};
use std::{fs, sync::mpsc, time::Instant};
use tauri::Listener;

#[test]
#[ignore = "requires the pinned desktop Hy-MT3 GGUF and Windows x64"]
fn windows_qualify_saved_reader() {
    let (dir, app, window) = fixture();
    let acceleration = std::env::var("QUALIFICATION_DEVICE").unwrap() == "accelerated";
    let hardware = invoke(&window, "get_translation_hardware", json!({})).unwrap();
    println!("Hardware {hardware}");
    let manifest = HY_MT3_MANIFEST;
    let installed = dir
        .0
        .join("translation/models")
        .join(manifest.directory_name);
    fs::create_dir_all(&installed).unwrap();
    fs::hard_link(
        std::env::var_os("PAPERCUT_HY_MT3_MODEL").unwrap(),
        installed.join(manifest.files[0].path),
    )
    .unwrap();
    let source = dir.0.join("control.html");
    fs::write(&source, "<html lang='es'><title>Nota</title><p>El <strong>gato</strong> duerme en la casa.</p></html>").unwrap();
    let imported = invoke(
        &window,
        "document_uploads_import_paths",
        json!({"request":{"paths":[source]}}),
    )
    .unwrap();
    let original = imported["imported"][0]["url"].as_str().unwrap();
    let before = load_reader_snapshot(app.handle(), original).unwrap();
    let (tx, rx) = mpsc::channel();
    app.listen("translation-progress", move |e| {
        let progress: Value = serde_json::from_str(e.payload()).unwrap();
        if let Some(device) = progress["device"].as_str() {
            tx.send(device.to_owned()).unwrap();
        }
    });
    let started = Instant::now();
    let result = invoke(&window, "translation_start", json!({"request":{
        "documentUrl":original, "sourceLanguage":"es", "targetLanguage":"en",
        "qualityMode":"balanced", "modelId":manifest.model_id, "hardwareAcceleration":acceleration
    }})).unwrap();
    let elapsed = started.elapsed();
    let device = rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
    println!("QUALIFICATION device={device} acceleration={acceleration} elapsed_seconds={:.3} result={result}", elapsed.as_secs_f64());
    let expect_gpu = acceleration && hardware["gpuName"].is_string();
    if expect_gpu {
        assert!(
            device.ends_with(if cfg!(feature = "native-translation-cuda") {
                "(CUDA GPU)"
            } else {
                "(Vulkan GPU)"
            })
        );
    } else {
        assert!(device.ends_with("(CPU)") || device == "CPU");
    }
    assert_eq!(result["status"], "stored");
    assert_eq!(result["retainedOriginals"], 0);
    assert_eq!(result["translatedPassages"], 1);
    let reopened =
        load_reader_snapshot(app.handle(), result["documentUrl"].as_str().unwrap()).unwrap();
    let dom = parse_html_document(&reopened.view_html);
    let paragraph = dom.select_first("p").unwrap();
    let text = paragraph.text_contents().to_lowercase();
    println!("Reopened paragraph {}", paragraph.as_node());
    assert!(text.contains("cat") && text.contains("sleep") && text.contains("house"));
    assert_eq!(
        paragraph
            .as_node()
            .select_first("strong")
            .unwrap()
            .text_contents()
            .trim()
            .to_lowercase(),
        "cat"
    );
    assert_eq!(
        before.view_html,
        load_reader_snapshot(app.handle(), original)
            .unwrap()
            .view_html
    );
}
