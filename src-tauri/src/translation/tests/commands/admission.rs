//! Real IPC admission checks for model and hardware selection.
use super::*;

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
            crate::translation::models::catalog::HY_MT3_ID
        );
        assert_eq!(
            capabilities.available,
            crate::translation::inference::COMPILED
        );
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
    if !crate::translation::inference::COMPILED || info["gpuName"].is_null() {
        assert_eq!(info, json!({"gpuName":null, "supportsTwoPassages":false}));
    } else {
        assert!(!info["gpuName"].as_str().unwrap().is_empty());
    }
}
