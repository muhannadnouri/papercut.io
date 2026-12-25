//! Round-trip the document payload through the ZIP path used by file and nearby transfer.
use super::test_support::library;
use super::*;
use crate::document_uploads::commands;
use kuchikiki::{parse_html, traits::TendrilSink};
use std::io::Cursor;

/// Image-free HTML stays on v1; an EPUB publisher outline selects v5.
/// Reopen the written ZIP so restore sees exactly what a recipient would receive.
fn export_book(
    sender: &tauri::AppHandle<tauri::test::MockRuntime>,
    book: &UploadedDocument,
    damaged_outline: Option<&str>,
) -> (ZipArchive<Cursor<Vec<u8>>>, TransferDocument) {
    let mut payloads = HashMap::new();
    let mut document = prepare_document(
        book,
        &mut payloads,
        None,
        false,
        open_transfer_reader(sender, book, false, false).unwrap(),
        &|| Ok(()),
    )
    .unwrap();
    assert!(document.assets.is_empty());
    // Model damaged incoming packages independently of the sender's preflight.
    if let Some(json) = damaged_outline {
        let (sha256, bytes) = sha256_reader(&mut json.as_bytes(), &|| Ok(())).unwrap();
        document.outline = Some(TransferOutline { sha256, bytes });
    }
    let documents = vec![document];
    let manifest = TransferManifest {
        kind: PACKAGE_KIND.into(),
        schema_version: export_version(&documents, true),
        created_at_ms: 1,
        documents,
        organization: TransferOrganization::default(),
        audiobooks: vec![],
    };
    assert_eq!(
        manifest.schema_version,
        if book.format == "html" { 1 } else { 5 }
    );
    let mut zip = Cursor::new(Vec::new());
    write_package(&mut zip, &manifest, &|| Ok(()), |path| {
        if path == document_outline_path(&book.id) {
            if let Some(json) = damaged_outline {
                return Ok(Box::new(Cursor::new(json.as_bytes().to_vec())));
            }
        }
        Ok(Box::new(File::open(&payloads[path]).unwrap()))
    })
    .unwrap();
    zip.rewind().unwrap();
    let mut archive = open_archive(zip).unwrap();
    let decoded = read_manifest(&mut archive).unwrap();
    (archive, decoded.documents.into_iter().next().unwrap())
}

/// Both links target the same chapter. Checking the reopened headings catches a restore
/// that preserves the labels but silently sends every entry to the chapter opening.
#[test]
fn image_free_epub_restores_publisher_targets_into_a_fresh_library() {
    let root = std::env::temp_dir().join(format!(
        "papercut-transfer-outline-{}-{}",
        std::process::id(),
        now_ms().unwrap()
    ));
    let sender = library(&root.join("sender"));
    let recipient = library(&root.join("recipient"));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../scripts/fixtures/epub/publisher-outline-3.epub");
    let imported = tauri::async_runtime::block_on(commands::document_uploads_import_paths(
        sender.handle().clone(),
        sender.state(),
        serde_json::from_value(serde_json::json!({"paths":[fixture]})).unwrap(),
    ))
    .unwrap();
    let [book] = imported.imported.as_slice() else {
        panic!("fixture import failed: {:?}", imported.failures)
    };
    let (mut archive, mut document) = export_book(sender.handle(), book, None);
    let existing = |app| {
        list_uploads(app)
            .unwrap()
            .into_iter()
            .map(|d| d.id)
            .collect::<HashSet<_>>()
    };
    let ids = existing(recipient.handle());
    assert!(ids.is_empty());
    let sidecar_dir = upload_dir(recipient.handle(), &book.id).unwrap();
    let digest = std::mem::replace(
        &mut document.outline.as_mut().unwrap().sha256,
        "0".repeat(64),
    );
    assert!(
        restore_document(recipient.handle(), &mut archive, &document, &ids)
            .unwrap_err()
            .contains("checksum")
    );
    document.outline.as_mut().unwrap().sha256 = digest;
    let sender_outline = upload_dir(sender.handle(), &book.id)
        .unwrap()
        .join(crate::document_uploads::OUTLINE_FILE_NAME);
    let original = fs::read(&sender_outline).unwrap();
    for (json, error) in [
        ("oops", "expected value"),
        (
            r#"[{"label":"Section","target":"ch0-absent","children":[]}]"#,
            "destination",
        ),
    ] {
        fs::write(&sender_outline, json).unwrap();
        let export_error = prepare_document(
            book,
            &mut HashMap::new(),
            None,
            false,
            open_transfer_reader(sender.handle(), book, false, false).unwrap(),
            &|| Ok(()),
        )
        .unwrap_err();
        assert!(
            export_error.contains(&book.title) && export_error.contains(error),
            "{export_error}"
        );
        fs::write(&sender_outline, &original).unwrap();
        let (mut damaged, bad_document) = export_book(sender.handle(), book, Some(json));
        assert!(
            restore_document(recipient.handle(), &mut damaged, &bad_document, &ids)
                .unwrap_err()
                .contains(error)
        );
        assert!(existing(recipient.handle()).is_empty());
        assert!(!sidecar_dir.exists());
    }
    assert!(restore_document(recipient.handle(), &mut archive, &document, &ids).unwrap());
    let reopened = tauri::async_runtime::block_on(commands::document_uploads_get_source(
        recipient.handle().clone(),
        serde_json::from_value(serde_json::json!({"documentUrl":book.url})).unwrap(),
        Some(true),
    ))
    .unwrap();
    // Chromium opens this same reader response. Keep the browser fixture tied to what restore delivers.
    let browser_fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../scripts/fixtures/epub/publisher-outline-3.reader.json"
    ))
    .unwrap();
    assert_eq!(serde_json::to_value(&reopened).unwrap(), browser_fixture);

    // A match on body text proves that a label miss is meaningful on the rebuilt recipient index.
    for (query, expected) in [("valley", 1), ("trail", 0), ("routes", 0)] {
        let response = tauri::async_runtime::block_on(commands::document_uploads_search(
            recipient.handle().clone(),
            serde_json::from_value(serde_json::json!({"query":query})).unwrap(),
            tauri::ipc::Channel::new(|_| Ok(())),
        ))
        .unwrap();
        assert_eq!(
            response.results.len(),
            expected,
            "restored search for {query}"
        );
    }
    let [group] = reopened.outline.as_slice() else {
        panic!("expected restored publisher group")
    };
    assert_eq!(group.label, "Walking routes");
    assert_eq!(group.target, None);
    assert_eq!(group.children.len(), 2);
    let dom = parse_html().one(reopened.html).document_node;
    for (entry, (label, id, heading)) in group.children.iter().zip([
        ("High trail", "ch0-ridge", "Morning on the ridge"),
        ("Low trail", "ch0-valley", "Evening in the valley"),
    ]) {
        assert_eq!(entry.label, label);
        assert_eq!(entry.target.as_deref(), Some(id));
        assert_eq!(
            dom.select_first(&format!("h2#{id}"))
                .unwrap()
                .as_node()
                .text_contents(),
            heading
        );
    }
    let sidecar = upload_dir(recipient.handle(), &book.id)
        .unwrap()
        .join(crate::document_uploads::OUTLINE_FILE_NAME);
    fs::remove_file(&sidecar).unwrap();
    assert!(!restore_document(
        recipient.handle(),
        &mut archive,
        &document,
        &existing(recipient.handle())
    )
    .unwrap());
    assert!(!sidecar.exists());
    fs::remove_dir_all(root).unwrap();
}

/// Check the same destinations before and after the receiver sanitizes the generated chapter again.
#[test]
fn publisher_body_unicode_and_named_anchors_survive_transfer() {
    let root = std::env::temp_dir().join(format!(
        "papercut-transfer-anchors-{}-{}",
        std::process::id(),
        now_ms().unwrap()
    ));
    let sender = library(&root.join("sender"));
    let recipient = library(&root.join("recipient"));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../scripts/fixtures/epub/publisher-anchors.epub");
    let imported = tauri::async_runtime::block_on(commands::document_uploads_import_paths(
        sender.handle().clone(),
        sender.state(),
        serde_json::from_value(serde_json::json!({"paths":[fixture]})).unwrap(),
    ))
    .unwrap();
    let book = &imported.imported[0];
    let (mut archive, document) = export_book(sender.handle(), book, None);
    assert!(
        restore_document(recipient.handle(), &mut archive, &document, &HashSet::new()).unwrap()
    );
    for app in [&sender, &recipient] {
        let source = tauri::async_runtime::block_on(commands::document_uploads_get_source(
            app.handle().clone(),
            serde_json::from_value(serde_json::json!({"documentUrl":book.url})).unwrap(),
            Some(true),
        ))
        .unwrap();
        let [opening, first, last, legacy] = source.outline.as_slice() else {
            panic!("missing anchor destination")
        };
        assert_eq!(opening.target.as_deref(), Some("chapter-0"));
        let dom = parse_html().one(source.html).document_node;
        assert!(dom.select_first("section#chapter-0").is_ok());
        for (entry, heading) in [(first, "Prologue"), (last, "Epilogue")] {
            let id = entry.target.as_deref().unwrap();
            assert_eq!(
                dom.select_first(&format!("h2[id='{id}']"))
                    .unwrap()
                    .as_node()
                    .text_contents(),
                heading
            );
        }
        let last_id = last.target.as_deref().unwrap();
        assert!(dom.select_first(&format!("a[href='#{last_id}']")).is_ok());
        assert!(dom.select_first("a[href='#chapter-0']").is_ok());
        assert_eq!(legacy.target.as_deref(), Some("ch0-legacy"));
        assert!(dom.select_first("a[name='ch0-legacy']").is_ok());
    }
    fs::remove_dir_all(root).unwrap();
}

/// HTML rebuilds Contents from reader DOM locators. Exercise both libraries so
/// losing a heading, its nesting rank, or its destination during restore fails here.
#[test]
fn html_heading_locators_survive_file_transfer_without_a_sidecar() {
    let root = std::env::temp_dir().join(format!(
        "papercut-html-outline-{}-{}",
        std::process::id(),
        now_ms().unwrap()
    ));
    let sender = library(&root.join("sender"));
    let recipient = library(&root.join("recipient"));
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/fixtures/reader/html-outline.html");
    let imported = tauri::async_runtime::block_on(commands::document_uploads_import_paths(
        sender.handle().clone(),
        sender.state(),
        serde_json::from_value(serde_json::json!({"paths":[fixture]})).unwrap(),
    ))
    .unwrap();
    let [book] = imported.imported.as_slice() else {
        panic!("import failed: {:?}", imported.failures)
    };
    assert_eq!(book.format, "html");
    let (mut archive, document) = export_book(sender.handle(), book, None);
    assert!(document.outline.is_none());
    assert!(
        restore_document(recipient.handle(), &mut archive, &document, &HashSet::new()).unwrap()
    );

    for app in [&sender, &recipient] {
        let source = tauri::async_runtime::block_on(commands::document_uploads_get_source(
            app.handle().clone(),
            serde_json::from_value(serde_json::json!({"documentUrl":book.url})).unwrap(),
            Some(true),
        ))
        .unwrap();
        assert!(source.outline.is_empty());
        assert!(!upload_dir(app.handle(), &book.id)
            .unwrap()
            .join(crate::document_uploads::OUTLINE_FILE_NAME)
            .exists());
        // The browser test opens this exact response, including the recipient's section ordinals.
        let expected: serde_json::Value = serde_json::from_str(include_str!(
            "../../../scripts/fixtures/reader/html-outline.reader.json"
        ))
        .unwrap();
        assert_eq!(serde_json::to_value(source).unwrap(), expected);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn transferred_recording_only_adds_missing_navigation_to_matching_html_after_commit() {
    use crate::document_uploads::{sanitize_html, OUTLINE_FILE_NAME};
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("live");
    let staged = root.path().join("source");
    let audio = root.path().join("recording");
    let incoming = root.path().join("audio");
    let html = sanitize_html(r#"<p id="chapter-0">Intro</p>"#);
    let outline = r#"[{"label":"Opening","target":"chapter-0","children":[]}]"#;
    let target = live.join(OUTLINE_FILE_NAME);
    let install = || install_transferred_audiobook(&incoming, &audio, &staged, Some(&live));
    let stage = || {
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join("source.html"), &html).unwrap();
        fs::write(staged.join(OUTLINE_FILE_NAME), outline).unwrap();
    };

    // Missing staged audio forces the final rename to fail.
    stage();
    assert!(install().is_err());
    assert!(!live.exists());
    stage();
    fs::create_dir(&live).unwrap();
    fs::write(live.join("source.html"), &html).unwrap();
    assert!(install().is_err());
    assert!(!target.exists());
    assert_eq!(fs::read_to_string(live.join("source.html")).unwrap(), html);

    fs::create_dir(&incoming).unwrap();
    install().unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), outline);
    assert_eq!(fs::read_to_string(live.join("source.html")).unwrap(), html);

    stage();
    fs::write(
        staged.join(OUTLINE_FILE_NAME),
        outline.replace("Opening", "Alternate"),
    )
    .unwrap();
    fs::create_dir(&incoming).unwrap();
    install_transferred_audiobook(&incoming, &root.path().join("second"), &staged, Some(&live))
        .unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), outline);

    let different = root.path().join("different");
    fs::create_dir(&different).unwrap();
    fs::write(
        different.join("source.html"),
        r#"<p id="chapter-0">Other</p>"#,
    )
    .unwrap();
    stage();
    fs::create_dir(&incoming).unwrap();
    install_transferred_audiobook(
        &incoming,
        &root.path().join("third"),
        &staged,
        Some(&different),
    )
    .unwrap();
    assert!(!different.join(OUTLINE_FILE_NAME).exists());
}
