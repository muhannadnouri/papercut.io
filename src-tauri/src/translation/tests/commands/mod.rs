//! Mock desktop IPC harness for translation commands.
use super::*;
use serde_json::{json, Value};
use tauri::{test::MockRuntime, Manager};

mod admission;
mod deletion;
#[cfg(all(
    target_os = "macos",
    target_arch = "aarch64",
    feature = "native-translation-llama"
))]
mod macos_qualification;
#[cfg(all(not(mobile), feature = "native-translation-llama"))]
mod interruption;
mod paragraph_preview;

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
            list_translation_checkpoints,
            discard_translation_checkpoint,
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
            // WebView2 and Android serve the local app through an HTTP origin.
            url: if cfg!(any(windows, target_os = "android")) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.into(),
        },
    )
    .map(|body| body.deserialize().unwrap())
}
