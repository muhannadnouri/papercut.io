use super::*;
use crate::{
    document_uploads::{restore_transferred_document, upload_dir},
    library_transfer::test_support::transfer_documents,
    translation::{
        models::catalog::HY_MT3_ID,
        source::{load_reader_html, load_reader_snapshot},
    },
};
use std::{fs, path::Path};
use tauri::test::MockRuntime;

const SOURCE_URL: &str = "/uploads/abcd.html";
const ORIGINAL: &str = "<p>Le musée ouvre tôt.</p><table><tr><td>Lisez la carte.</td></tr></table>";

fn save_fixture(
    app: &tauri::AppHandle<MockRuntime>,
) -> (TranslationStartRequest, TranslatedDocumentInfo) {
    restore_transferred_document(
        app,
        "abcd".into(),
        ORIGINAL.into(),
        "Museum".into(),
        None,
        "html".into(),
        1,
        ORIGINAL.len() as u64,
        Vec::new(),
        None,
        None,
    )
    .unwrap();
    let source = load_reader_snapshot(app, SOURCE_URL).unwrap();
    let request = TranslationStartRequest {
        resume: false,
        job_id: None,
        retry_variant_id: None,
        document_url: SOURCE_URL.into(),
        source_language: "fr".into(),
        target_language: "en".into(),
        model_id: HY_MT3_ID.into(),
        quality_mode: "balanced".into(),
        hardware_acceleration: false,
        two_passages: false,
    };
    let html = source.view_html.replace("Le musée ouvre tôt.", "The museum opens early.").replace(
        "Lisez la carte.",
        "<span lang='fr' data-papercut-translation-review='original' data-papercut-retention-reason='unsupported-source'><span data-papercut-translation-review='label'>[Original French (untranslated)] </span>Lisez la carte.</span>",
    );
    let draft = persist_rendered(
        app,
        &request,
        &source,
        "fixture",
        "Draft".into(),
        html,
        1,
        1,
        None,
    )
    .unwrap();
    assert_eq!(draft.retryable_originals, Some(1));
    (request, draft)
}

#[test]
fn library_export_recovers_committed_generation_before_reading_the_draft() {
    for promoted in [false, true] {
        let (_root, sender, _) = crate::translation::commands::tests::fixture();
        let (_request, draft) = save_fixture(sender.handle());
        let live = upload_dir(sender.handle(), &draft.id).unwrap();
        let previous = live.with_file_name(format!(".{}.replacing", draft.id));
        fs::rename(&live, &previous).unwrap();
        if promoted {
            write_interrupted_generation(&live);
        }

        // Export first, without opening either reader and triggering its recovery.
        let (_root, recipient, _) = crate::translation::commands::tests::fixture();
        transfer_documents(sender.handle(), recipient.handle(), &["abcd", &draft.id]);
        let restored = load_reader_html(recipient.handle(), &draft.document_url).unwrap();
        assert!(restored.view_html.contains("The museum opens early."));
        assert!(!restored.view_html.contains("Uncommitted draft."));
        let committed = list_translated_documents(recipient.handle()).unwrap();
        assert_eq!(
            serde_json::to_value(committed).unwrap(),
            serde_json::json!([draft])
        );
        assert!(!previous.exists());
    }
}

#[test]
fn first_draft_import_can_restart_at_each_uncommitted_filesystem_phase() {
    let (_root, sender, _) = crate::translation::commands::tests::fixture();
    let (_request, draft) = save_fixture(sender.handle());
    for phase in ["directory-created", "marker-started", "staged", "promoted"] {
        let (_root, recipient, _) = crate::translation::commands::tests::fixture();
        let live = upload_dir(recipient.handle(), &draft.id).unwrap();
        let staging = live.with_file_name(format!(".{}.staging", draft.id));
        match phase {
            "directory-created" => fs::create_dir_all(&staging).unwrap(),
            "marker-started" => {
                fs::create_dir_all(&staging).unwrap();
                fs::write(staging.join(".generation"), "9:").unwrap();
            }
            "staged" => write_interrupted_generation(&staging),
            _ => write_interrupted_generation(&live),
        }

        transfer_documents(sender.handle(), recipient.handle(), &[&draft.id]);
        let restored = load_reader_html(recipient.handle(), &draft.document_url).unwrap();
        assert!(
            restored.view_html.contains("The museum opens early."),
            "{phase}"
        );
        assert!(
            !restored.view_html.contains("Uncommitted draft."),
            "{phase}"
        );
        assert!(!staging.exists(), "{phase}");
    }
}

#[test]
fn retry_reconnects_only_after_the_original_reader_matches() {
    let (_root, sender, _) = crate::translation::commands::tests::fixture();
    let (mut request, draft) = save_fixture(sender.handle());
    request.retry_variant_id = Some(draft.id.clone());
    let (_root, recipient, window) = crate::translation::commands::tests::fixture();
    let app = recipient.handle();
    transfer_documents(sender.handle(), app, &[&draft.id]);
    assert_eq!(
        list_translated_documents(app).unwrap()[0].retryable_originals,
        None
    );
    transfer_documents(sender.handle(), app, &["abcd"]);
    let reader_path = upload_dir(app, "abcd").unwrap().join("source.html");
    let original = fs::read_to_string(&reader_path).unwrap();
    fs::write(
        &reader_path,
        original.replace("Lisez la carte.", "Lisez le livre."),
    )
    .unwrap();
    assert_eq!(
        list_translated_documents(app).unwrap()[0].retryable_originals,
        None
    );
    let changed = load_reader_snapshot(app, SOURCE_URL).unwrap();
    assert!(load_retry(app, &request, &changed).is_err());

    fs::write(reader_path, original).unwrap();
    assert_eq!(
        list_translated_documents(app).unwrap()[0].retryable_originals,
        Some(1)
    );
    let source = load_reader_snapshot(app, SOURCE_URL).unwrap();
    assert_eq!(
        load_retry(app, &request, &source)
            .unwrap()
            .unwrap()
            .retained,
        1
    );

    crate::translation::commands::tests::invoke(
        &window,
        "document_uploads_delete",
        serde_json::json!({"request":{"documentUrl":SOURCE_URL}}),
    )
    .unwrap();
    assert_eq!(
        list_translated_documents(app).unwrap()[0].retryable_originals,
        None
    );
    transfer_documents(sender.handle(), app, &["abcd"]);
    let source = load_reader_snapshot(app, SOURCE_URL).unwrap();
    assert!(load_retry(app, &request, &source).unwrap().is_some());
}

/// Reproduce files promoted by the writer without committing their SQLite row.
fn write_interrupted_generation(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(".generation"), "9:25").unwrap();
    fs::write(dir.join("source.html"), "<p>Uncommitted draft.</p>").unwrap();
}
