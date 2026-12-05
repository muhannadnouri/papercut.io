use super::*;
use crate::translation::{models::catalog::HY_MT3_MANIFEST, source::load_reader_snapshot};
use tauri::Listener;

/// Exercise foreground interruption through the same progress events used by the reader.
/// Put TMPDIR on the weights' volume so the test can link the model without a second copy.
#[test]
#[ignore = "uses the verified local 7B model and a temporary Library"]
fn foreground_interruption_resumes_into_one_saved_reader() {
    let (dir, app, window) = fixture();
    let model = HY_MT3_MANIFEST;
    let installed = dir.0.join("translation/models").join(model.directory_name);
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::hard_link(
        std::env::var_os("PAPERCUT_HY_MT3_MODEL").unwrap(),
        installed.join(model.files[0].path),
    )
    .unwrap();
    let file = dir.0.join("control.html");
    std::fs::write(&file, "<html lang='es'><title>Prueba</title><p>El <strong>gato</strong> duerme en la casa.</p><p>La puerta está cerrada.</p></html>").unwrap();
    let imported = invoke(
        &window,
        "document_uploads_import_paths",
        json!({"request":{"paths":[file]}}),
    )
    .unwrap();
    let original = imported["imported"][0]["url"].as_str().unwrap();
    let mut request = json!({"documentUrl":original,"jobId":"first","sourceLanguage":"es","targetLanguage":"en","modelId":model.model_id,"qualityMode":"balanced","hardwareAcceleration":false});
    let state = app.state::<TranslationState>().inner().clone();
    let listener = app.listen("translation-progress", move |event| {
        let progress: Value = serde_json::from_str(event.payload()).unwrap();
        if progress["completedSegments"] == 1 {
            state.set_backgrounded(true);
        }
    });
    assert!(invoke(&window, "translation_start", json!({"request":request})).is_err());
    app.unlisten(listener);
    app.state::<TranslationState>().set_backgrounded(false);
    let checkpoints = invoke(&window, "list_translation_checkpoints", json!({})).unwrap();
    assert_eq!(checkpoints[0]["completed"], 1);
    assert_eq!(checkpoints[0]["total"], 2);
    assert_eq!(
        invoke(&window, "translation_list_documents", json!({})).unwrap(),
        json!([])
    );
    request["resume"] = json!(true);
    request["jobId"] = json!("resumed");
    let result = invoke(&window, "translation_start", json!({"request":request})).unwrap();
    assert_eq!(result["translatedPassages"], 2);
    assert_eq!(result["retainedOriginals"], 0);
    assert_eq!(
        invoke(&window, "list_translation_checkpoints", json!({})).unwrap(),
        json!([])
    );
    assert_eq!(
        invoke(&window, "translation_list_documents", json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let reader =
        load_reader_snapshot(app.handle(), result["documentUrl"].as_str().unwrap()).unwrap();
    let doc = crate::translation::html::parse_html_document(reader.view_html);
    assert_eq!(
        doc.select_first("strong")
            .unwrap()
            .text_contents()
            .trim()
            .to_lowercase(),
        "cat"
    );
    assert!(doc
        .select_first("body")
        .unwrap()
        .text_contents()
        .to_lowercase()
        .contains("door"));
}
