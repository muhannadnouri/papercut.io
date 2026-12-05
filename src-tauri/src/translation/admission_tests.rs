//! Real IPC admission checks: a stale/forged UI cannot bypass the product gate.
use super::*;
use serde_json::{json, Value};
use tauri::{test::MockRuntime, Manager};

#[path = "deletion_tests.rs"]
mod deletion_tests;
#[path = "paragraph_command_tests.rs"]
mod paragraph_command_tests;
pub(in crate::translation) struct Fixture(std::path::PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Keep all app-data/cache paths isolated without starting a browser or loading a model.
pub(in crate::translation) fn fixture() -> (
    Fixture,
    tauri::App<MockRuntime>,
    tauri::WebviewWindow<MockRuntime>,
) {
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).unwrap();
    let dir = Fixture(std::env::temp_dir().join(format!("translation-admission-{nonce:x?}")));
    std::fs::create_dir(&dir.0).unwrap();
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context.config_mut().identifier = dir.0.to_str().unwrap().into();
    let app = tauri::test::mock_builder()
        .plugin(tauri_plugin_fs::init())
        .manage(crate::document_uploads::DocumentUploadState::default())
        .manage(TranslationState::default())
        .invoke_handler(tauri::generate_handler![
            paragraph_translation_preview_enabled,
            preview_translation_paragraph,
            crate::document_uploads::commands::document_uploads_import_paths,
            translation_capabilities,
            get_translation_hardware,
            translation_start,
            translation_install_model,
            translation_model_status,
            translation_remove_model,
            translation_delete_document,
            translation_export_pair,
            translation_list_documents,
            crate::document_uploads::commands::document_uploads_update_title,
            crate::document_uploads::commands::document_uploads_delete,
            crate::document_uploads::commands::document_uploads_delete_batch,
            crate::document_uploads::commands::document_uploads_delete_folder,
        ])
        .build(context)
        .unwrap();
    assert_eq!(app.path().app_data_dir().unwrap(), dir.0);
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .data_directory(dir.0.clone())
        .build()
        .unwrap();
    (dir, app, window)
}

pub(in crate::translation) fn invoke(
    window: &tauri::WebviewWindow<MockRuntime>,
    cmd: &str,
    body: Value,
) -> Result<Value, Value> {
    tauri::test::get_ipc_response(
        window,
        tauri::webview::InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.into(),
        },
    )
    .map(|body| body.deserialize().unwrap())
}

#[test]
fn unknown_models_cannot_install_run_or_remove_files() {
    let (dir, _app, window) = fixture();
    let id = "unknown-model";
    for (command, body) in [
        (
            "translation_start",
            json!({"request":{"documentUrl":"/uploads/missing.html",
            "modelId": id, "sourceLanguage":"fr", "targetLanguage":"en","qualityMode":"balanced"}}),
        ),
        ("translation_install_model", json!({"modelId":id})),
        ("translation_remove_model", json!({"modelId":id})),
    ] {
        assert!(invoke(&window, command, body).is_err(), "{command}");
    }
    assert!(!dir.0.join("translation").exists());
}

#[test]
fn desktop_catalog_only_exposes_the_passage_model() {
    let capabilities = translation_capabilities();
    if cfg!(mobile) {
        assert!(capabilities.models.is_empty());
        assert!(!capabilities.available);
    } else {
        assert_eq!(capabilities.models.len(), 1);
        assert_eq!(
            capabilities.models[0].id,
            crate::translation::model_store::HY_MT3_ID
        );
        assert_eq!(capabilities.available, crate::translation::hy_mt3::COMPILED);
    }
}

#[test]
fn document_hardware_preferences_default_and_decode_per_job() {
    let mut payload = json!({"documentUrl":"reader", "sourceLanguage":"es", "targetLanguage":"en",
        "modelId":"hy", "qualityMode":"balanced"});
    let legacy: TranslationStartRequest = serde_json::from_value(payload.clone()).unwrap();
    assert!(legacy.hardware_acceleration);
    assert!(!legacy.two_passages);
    payload["hardwareAcceleration"] = false.into();
    payload["twoPassages"] = true.into();
    let explicit: TranslationStartRequest = serde_json::from_value(payload).unwrap();
    assert!(!explicit.hardware_acceleration);
    assert!(explicit.two_passages);
    assert_eq!(legacy.settings_id("reader"), explicit.settings_id("reader"));
}

#[test]
fn hardware_probe_uses_the_wire_contract_without_weights() {
    let (_dir, _app, window) = fixture();
    let info = invoke(&window, "get_translation_hardware", json!({})).unwrap();
    assert!(info["supportsTwoPassages"].is_boolean());
    assert!(info.as_object().unwrap().contains_key("gpuName"));
    if !crate::translation::hy_mt3::COMPILED || info["gpuName"].is_null() {
        assert_eq!(info, json!({"gpuName":null, "supportsTwoPassages":false}));
    } else {
        assert!(!info["gpuName"].as_str().unwrap().is_empty());
    }
}
