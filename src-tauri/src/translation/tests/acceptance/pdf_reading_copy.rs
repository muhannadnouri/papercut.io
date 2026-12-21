//! Translate three imported HTML representations of each frozen reading-copy fixture.
use super::{
    commands::tests::{fixture, invoke},
    export_pair::exported_zip,
    models::catalog::HY_MT3_MANIFEST,
    source::load_reader_snapshot,
};
use serde_json::{json, Value};
use std::{fs, path::PathBuf, sync::Mutex};
use tauri::{Listener, Manager};

#[test]
#[ignore = "requires prepared reading-copy fixtures and the pinned local 7B model"]
fn compare_ocr_reading_copy_translations() {
    let panel = PathBuf::from(std::env::var_os("PAPERCUT_PDF_TRANSLATION_PANEL").unwrap());
    let (library, app, window) = fixture();
    let model = HY_MT3_MANIFEST;
    let installed = app
        .path()
        .app_data_dir()
        .unwrap()
        .join("translation/models")
        .join(model.directory_name);
    fs::create_dir_all(&installed).unwrap();
    fs::hard_link(
        std::env::var_os("PAPERCUT_HY_MT3_MODEL").unwrap(),
        installed.join(model.files[0].path),
    )
    .unwrap();
    let progress = std::sync::Arc::new(Mutex::new(Vec::new()));
    let received = progress.clone();
    let listener = app.listen("translation-progress", move |event| {
        let row: Value = serde_json::from_str(event.payload()).unwrap();
        received.lock().unwrap().push(row);
    });

    for language in ["es", "fr"] {
        for arm in ["reference", "extraction", "myna"] {
            let folder = panel.join(language).join(arm);
            let input = folder.join("input.html");
            let batch = invoke(
                &window,
                "document_uploads_import_paths",
                json!({"request":{"paths":[input]}}),
            )
            .unwrap();
            assert_eq!(batch["failures"], json!([]), "{language}/{arm}");
            let original_url = batch["imported"][0]["url"].as_str().unwrap();
            let original = load_reader_snapshot(app.handle(), original_url).unwrap();
            let job_id = format!("{language}-{arm}");
            let saved = invoke(
                &window,
                "translation_start",
                json!({"request":{
                    "documentUrl": original_url, "jobId": job_id, "modelId": model.model_id,
                    "sourceLanguage": language, "targetLanguage":"en", "qualityMode":"balanced",
                    "hardwareAcceleration":false, "twoPassages":false
                }}),
            )
            .unwrap_or_else(|err| panic!("{job_id}: {err}"));
            assert_eq!(saved["status"], "stored", "{job_id}");
            let url = saved["documentUrl"].as_str().unwrap();
            let english = load_reader_snapshot(app.handle(), url).unwrap();
            let documents = invoke(&window, "translation_list_documents", json!({})).unwrap();
            let info = documents
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["documentUrl"] == url)
                .unwrap();
            assert_eq!(info["sourceDocumentUrl"], original_url);
            assert_eq!(info["retainedOriginals"], saved["retainedOriginals"]);
            let events = std::mem::take(&mut *progress.lock().unwrap());
            assert!(
                events.iter().any(|row| row["status"] == "translating"),
                "{job_id}"
            );
            assert!(events.iter().all(|row| row["jobId"] == job_id), "{job_id}");
            fs::write(folder.join("source.html"), original.view_html).unwrap();
            fs::write(folder.join("reopened.html"), english.view_html).unwrap();
            fs::write(
                folder.join("pair.zip"),
                exported_zip(app.handle(), info["id"].as_str().unwrap()),
            )
            .unwrap();
            fs::write(folder.join("receipt.json"), serde_json::to_vec_pretty(&json!({
                "request": {"sourceLanguage": language, "targetLanguage": "en", "modelId": model.model_id,
                    "qualityMode": "balanced", "hardwareAcceleration": false, "twoPassages": false},
                "weightsSha256": model.files[0].sha256,
                "response": saved, "info": info, "events": events
            })).unwrap()).unwrap();
            println!(
                "{job_id}: {} translated, {} retained",
                saved["translatedPassages"], saved["retainedOriginals"]
            );
        }
    }
    app.unlisten(listener);
    drop(library);
}
