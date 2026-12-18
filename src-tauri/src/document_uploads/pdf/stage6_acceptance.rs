//! Temporary Library for the browser acceptance workflow. Dispatches the same
//! native operations as the Tauri commands without a packaged WebView.
use super::*;
use crate::document_uploads::{batch, search, DocumentUploadState};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;
use tauri_plugin_fs::FilePath;

#[test]
#[ignore = "driven by the offline Stage 6 browser acceptance workflow"]
fn replay_ocr_reader_library() {
    let reference = std::env::var_os("PAPERCUT_OCR_CORPUS").unwrap();
    let library = tempfile::tempdir().unwrap();
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context.config_mut().identifier = library.path().to_str().unwrap().into();
    let app = tauri::test::mock_builder()
        .plugin(tauri_plugin_fs::init())
        .build(context)
        .unwrap();
    let handle = app.handle();
    let corpus = Path::new(&reference);
    let mut output = io::stdout().lock();
    writeln!(output, "PAPERCUT_STAGE6_READY").unwrap();
    output.flush().unwrap();
    for input in io::stdin().lock().lines() {
        let message: Value = serde_json::from_str(&input.unwrap()).unwrap();
        let command = message["command"].as_str().unwrap();
        let request = &message["request"];
        let result = match command {
            "import" => {
                let id = request["id"].as_str().unwrap();
                assert!(
                    !id.is_empty()
                        && id
                            .bytes()
                            .all(|byte| byte.is_ascii_lowercase() || byte == b'-')
                );
                let state = DocumentUploadState::default();
                value(batch::import_paths(
                    handle.clone(),
                    state.begin_batch().unwrap(),
                    vec![FilePath::Path(corpus.join("pdf").join(format!("{id}.pdf")))],
                ))
            }
            "document_uploads_get_pdf_source" => value(get_pdf_source_bytes(handle, url(request))),
            "document_uploads_get_pdf_page_text" => {
                value(get_pdf_page_text_layer(handle, decode(request)))
            }
            "document_uploads_store_pdf_page_text" => {
                value(store_pdf_page_text(handle, decode(request)))
            }
            "document_uploads_finalize_pdf" => value(finalize_pdf_index(handle, decode(request))),
            "document_uploads_pdf_has_ocr_text" => value(pdf_has_ocr_text(handle, url(request))),
            "document_uploads_find_pdf_text" => {
                value(search::find_pdf_text(handle, decode(request)))
            }
            "document_uploads_search" => {
                value(search::search_uploads(handle, decode(request), |_| {}))
            }
            "document_uploads_get_pdf_narration_segments" => {
                value(get_pdf_narration_segments(handle, url(request)))
            }
            _ => Err(format!("Unexpected library operation: {command}")),
        };
        writeln!(output, "PAPERCUT_STAGE6_RESULT {}", json!(result)).unwrap();
        output.flush().unwrap();
    }
}

fn url(request: &Value) -> &str {
    request["documentUrl"].as_str().unwrap()
}

fn decode<T: DeserializeOwned>(request: &Value) -> T {
    serde_json::from_value(request.clone()).unwrap()
}

fn value<T: Serialize>(result: Result<T, String>) -> Result<Value, String> {
    result.and_then(|data| serde_json::to_value(data).map_err(|err| err.to_string()))
}
