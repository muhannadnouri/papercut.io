use super::{fixture, invoke};
use serde_json::json;
#[cfg(all(not(mobile), feature = "native-translation-llama"))]
use {crate::document_uploads::open_document_uploads_db, serde_json::Value, std::fs};

#[test]
fn paragraph_preview_status_matches_native_opt_in() {
    let (_dir, _app, window) = fixture();
    assert_eq!(
        invoke(&window, "paragraph_translation_preview_enabled", json!({})).unwrap(),
        json!(super::paragraph_translation_preview_enabled())
    );
    let err = invoke(
        &window,
        "preview_translation_paragraph",
        json!({
            "documentUrl":"unused", "paragraphText":"Hello", "sourceLanguage":"en"
        }),
    )
    .unwrap_err();
    assert!(err
        .as_str()
        .is_some_and(|s| s.contains("not enabled") || s.contains("Spanish or French")));
}

#[test]
#[cfg(all(not(mobile), feature = "native-translation-llama"))]
#[ignore = "uses real local PAPERCUT_HY_MT3_MODEL weights and the native desktop filesystem"]
fn preview_imported_html_and_epub_with_local_model() {
    let (dir, app, window) = fixture();
    let html = dir.0.join("article.html");
    fs::write(&html, "<html lang='es'><title>Artículo</title><p>El <strong>gato</strong> duerme en la casa.</p></html>").unwrap();
    let epub = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../scripts/fixtures/epub/paragraph-preview-fr.epub");
    let batch = invoke(
        &window,
        "document_uploads_import_paths",
        json!({"request":{"paths":[html, epub]}}),
    )
    .unwrap();
    assert_eq!(batch["failures"], json!([]));
    let docs = batch["imported"].as_array().unwrap();
    assert_eq!(docs.len(), 2);
    for doc in docs {
        let (lang, text, mark, original_mark, translated_mark) =
            match doc["format"].as_str().unwrap() {
                "html" => ("es", "El gato duerme en la casa.", "bold", "gato", "cat"),
                "epub" => (
                    "fr",
                    "Une clé pendait à un fil de laine. Mina la détacha sans couper le fil.",
                    "italic",
                    "sans couper le fil",
                    "cut",
                ),
                other => panic!("unexpected import {other}"),
            };
        let url = doc["url"].as_str().unwrap();
        let stored = dir
            .0
            .join("document_uploads")
            .join(doc["id"].as_str().unwrap())
            .join("source.html");
        let before = fs::read(&stored).unwrap();
        let snapshot =
            crate::translation::source::load_paragraph_preview_source(app.handle(), url).unwrap();
        let dom = crate::translation::html::parse_html_document(&snapshot.view_html);
        let paragraph = dom
            .select("p")
            .unwrap()
            .find(|p| p.text_contents() == text)
            .unwrap();
        let ordinal: usize = paragraph
            .attributes
            .borrow()
            .get("data-papercut-section")
            .unwrap()
            .parse()
            .unwrap();
        let started = std::time::Instant::now();
        let result = invoke(&window, "preview_translation_paragraph", json!({
            "documentUrl":url, "sectionOrdinal":ordinal, "paragraphText":text, "sourceLanguage":lang
        })).unwrap();
        println!("{lang} in {:?}: {result}", started.elapsed());
        assert_eq!(result["formattingPreserved"], true);
        let marked_text = |runs: &Value| {
            runs.as_array()
                .unwrap()
                .iter()
                .filter(|r| r[mark] == true)
                .map(|r| r["text"].as_str().unwrap())
                .collect::<String>()
        };
        assert_eq!(marked_text(&result["source"]), original_mark);
        assert!(marked_text(&result["translation"])
            .to_lowercase()
            .contains(translated_mark));
        assert_eq!(before, fs::read(stored).unwrap());
    }
    let db = open_document_uploads_db(app.handle()).unwrap();
    let count: u32 = db
        .query_row("SELECT COUNT(*) FROM uploaded_documents", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
}
