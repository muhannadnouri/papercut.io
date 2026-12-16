//! Real IPC admission checks for model and hardware selection.
use super::*;

#[test]
fn model_status_reports_only_the_requested_models_install_lease() {
    use crate::translation::models::catalog::{HY_MT3_MANIFEST, SMALL_MANIFEST};

    let (_dir, app, window) = fixture();
    let state = app.state::<TranslationState>();
    let installing = |model_id: &str| {
        invoke(
            &window,
            "translation_model_status",
            json!({"request": {"modelId": model_id}}),
        )
        .unwrap()["installing"]
            .as_bool()
            .unwrap()
    };
    let model = HY_MT3_MANIFEST;
    let install = state.claim_model_install(model.directory_name).unwrap();
    assert!(installing(model.model_id));
    assert!(!installing(SMALL_MANIFEST.model_id));
    drop(install);
    assert!(!installing(model.model_id));

    let read = state.claim_model_read(model.directory_name).unwrap();
    assert!(!installing(model.model_id));
    drop(read);
    let _removal = state.claim_model_removal(model.directory_name).unwrap();
    assert!(!installing(model.model_id));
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
#[cfg(feature = "native-translation-llama")]
fn unsupported_language_is_rejected_before_opening_the_source_or_model() {
    let (_dir, _app, window) = fixture();
    let result = invoke(
        &window,
        "translation_start",
        json!({"request": {
            "documentUrl": "/uploads/missing.html",
            "modelId": crate::translation::models::catalog::HY_MT3_ID,
            "sourceLanguage": "de",
            "targetLanguage": "en",
            "qualityMode": "balanced"
        }}),
    );
    assert_eq!(
        result.unwrap_err()["message"],
        "Hy-MT3 does not support the requested language pair or quality mode"
    );
}

#[test]
fn catalog_exposes_verified_models_for_the_platform() {
    let capabilities = translation_capabilities();
    if cfg!(mobile) && !crate::translation::inference::COMPILED {
        assert!(capabilities.models.is_empty());
        assert!(!capabilities.available);
    } else {
        assert_eq!(capabilities.models.len(), if cfg!(mobile) { 2 } else { 3 });
        let q8 = crate::translation::models::catalog::manifest_by_id(
            crate::translation::models::catalog::Q8_ID,
        );
        assert_eq!(
            q8.map(|m| m.total_bytes()),
            (!cfg!(mobile)).then_some(8_725_748_608)
        );
        if !cfg!(mobile) {
            assert_eq!(capabilities.models[2].tier, "experimental");
            assert!(capabilities.models[2].recommended_platforms.is_empty());
        }
        let small = &capabilities.models[1];
        let manifest = crate::translation::models::catalog::manifest_by_id(&small.id).unwrap();
        assert_eq!(manifest.total_bytes(), 1_348_432_160);
        assert_eq!(small.tier, "compact");
        assert!(small.recommended_platforms.is_empty());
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

/// Exercise admission, verified weights, published prompt, provenance and removal against the real store.
#[test]
#[cfg(all(not(mobile), feature = "native-translation-llama"))]
#[ignore = "downloads 1.35 GB of pinned weights and runs CPU inference"]
fn install_save_and_remove_optional_small_model() {
    use crate::translation::models::catalog::SMALL_MANIFEST;
    let (dir, app, window) = fixture();
    let installed = invoke(
        &window,
        "translation_install_model",
        json!({"modelId": SMALL_MANIFEST.model_id}),
    )
    .unwrap();
    assert_eq!(installed["bytes"], SMALL_MANIFEST.total_bytes());
    let path = dir.0.join("note.html");
    std::fs::write(
        &path,
        "<html lang='es'><title>Nota</title><p>La puerta está <strong>cerrada</strong>.</p></html>",
    )
    .unwrap();
    let imported = invoke(
        &window,
        "document_uploads_import_paths",
        json!({"request":{"paths":[path]}}),
    )
    .unwrap();
    let url = imported["imported"][0]["url"].as_str().unwrap();
    let result = invoke(
        &window,
        "translation_start",
        json!({"request": {
            "documentUrl": url, "sourceLanguage": "es", "targetLanguage": "en",
            "modelId": SMALL_MANIFEST.model_id, "qualityMode": "balanced", "hardwareAcceleration": false
        }}),
    ).unwrap();
    assert_eq!(result["status"], "stored");
    assert_eq!(result["retainedOriginals"], 0);
    let removed = invoke(
        &window,
        "translation_remove_model",
        json!({"modelId": SMALL_MANIFEST.model_id}),
    )
    .unwrap();
    assert_eq!(removed["removed"], true);
    let docs = invoke(&window, "translation_list_documents", json!({})).unwrap();
    assert_eq!(docs[0]["modelId"], SMALL_MANIFEST.model_id);
    let (saved, _) = crate::document_uploads::read_uploaded_document_source(
        app.handle(),
        result["documentUrl"].as_str().unwrap(),
    )
    .unwrap();
    let dom = crate::translation::html::parse_html_document(&saved);
    assert!(dom
        .select_first("strong")
        .unwrap()
        .text_contents()
        .to_lowercase()
        .contains("closed"));
}
