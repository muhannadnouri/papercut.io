use super::*;
const ORIGINAL: &str = "<p id='r' data-papercut-retention-reason='formatting' data-papercut-translation-review='original' lang='fr'><span data-papercut-translation-review='label'>[Original French (untranslated)] </span>Autre.</p>";

#[test]
fn verifies_the_wrapper_for_a_body_only_reader() {
    let saved = ORIGINAL
        .replace("<p id='r'", "<div")
        .replace("</p>", "</div>");
    let (html, counts) = repair(
        crate::translation::retry_plan::RetryScope::All,
        None,
        "Autre.",
        &saved,
        "fr",
        Coverage {
            pre_kept_fragments: 0,
            translated: 0,
            retained: 1,
        },
        |node, _| {
            node.first_child().unwrap().detach();
            node.append(NodeRef::new_text("Other."));
            Ok(Some(Ok(())))
        },
        |_, _, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!((counts.translated, counts.retained), (1, 0));
    assert!(html.contains("<body lang=\"en\">Other.</body>"));
}

#[test]
fn only_verified_source_is_submitted_and_accepted_english_is_untouched() {
    let saved = format!("<article><p lang='en'><em>Accepted.</em></p>{ORIGINAL}</article>");
    let source =
        "<article><p>Déjà traduit.</p><p id='r' data-papercut-section='1'>Autre.</p></article>";
    let mut calls = Vec::new();
    let (html, counts) = repair(
        crate::translation::retry_plan::RetryScope::All,
        None,
        source,
        &saved,
        "fr",
        Coverage {
            pre_kept_fragments: 0,
            translated: 1,
            retained: 1,
        },
        |node, _| {
            calls.push(node.text_contents());
            for child in node.children() {
                child.detach();
            }
            node.append(NodeRef::new_text("Other."));
            Ok(Some(Ok(())))
        },
        |_, _, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!(calls, ["Autre."]);
    assert!(html.contains("<p lang=\"en\"><em>Accepted.</em></p>"));
    assert!(html.contains("Other."));
    assert!(!html.contains("untranslated"));
    assert_eq!((counts.translated, counts.retained), (2, 0));
    for altered in [
        source.replace("Autre.", "Autre!"),
        source.replace("id='r'", "id='wrong'"),
    ] {
        let (_, counts) = repair(
            crate::translation::retry_plan::RetryScope::All,
            None,
            &altered,
            &saved,
            "fr",
            Coverage {
                pre_kept_fragments: 0,
                translated: 1,
                retained: 1,
            },
            |_, _| panic!("mismatched source must never reach inference"),
            |_, _, _, _| Ok(()),
        )
        .unwrap();
        assert_eq!((counts.translated, counts.retained), (1, 1));
    }
}

#[test]
fn a_resumed_retry_replays_only_verified_candidates_in_retry_order() {
    let request = serde_json::from_value(serde_json::json!({
        "documentUrl":"/uploads/test.html","sourceLanguage":"fr","targetLanguage":"en","qualityMode":"balanced","modelId":"test","retryVariantId":"variant"
    })).unwrap();
    let cp = Checkpoint::memory(&request, "Test", "source-and-draft");
    let source = "<article><p>Déjà traduit.</p><p id='r'>Autre.</p></article>";
    let saved = format!("<article><p lang='en'>Already translated.</p>{ORIGINAL}</article>");
    let coverage = Coverage {
        translated: 1,
        retained: 1,
        ..Coverage::default()
    };
    let first = repair(
        crate::translation::retry_plan::RetryScope::All,
        Some(&cp),
        source,
        &saved,
        "fr",
        coverage,
        |node, _| {
            for child in node.children() {
                child.detach();
            }
            node.append(NodeRef::new_text("Other."));
            Ok(Some(Ok(())))
        },
        |done, _, _, _| {
            if done == 1 {
                Err("interrupted".into())
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(first.unwrap_err(), "interrupted");
    let (result, coverage) = repair(
        crate::translation::retry_plan::RetryScope::All,
        Some(&cp),
        source,
        &saved,
        "fr",
        coverage,
        |_, _| panic!("completed recovery reached inference twice"),
        |_, _, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!((coverage.translated, coverage.retained), (2, 0));
    assert_eq!(
        parse_html_document(result)
            .select_first("#r")
            .unwrap()
            .text_contents(),
        "Other."
    );
}

#[test]
fn retry_accepts_reordered_link_attributes_and_rejects_edited_content() {
    let link = "<a id='r2' role='doc-noteref' href='#n'><sup>2</sup></a>";
    let reordered = "<a href='#n' id='r2' role='doc-noteref'><sup>2</sup></a>";
    let source = format!("<p id='r'><em>Carte</em>{link} ici.</p>");
    let saved = ORIGINAL.replace("Autre.", &format!("<em>Carte</em>{reordered} ici."));
    for (draft, matches) in [
        (saved.clone(), true),
        (saved.replace("#n", "#other"), false),
        (saved.replace("id='r2'", "id='other'"), false),
        (saved.replace("<em>Carte</em>", "Carte"), false),
        (
            saved.replace("</em><a", "<a").replace("</a>", "</a></em>"),
            false,
        ),
        (saved.replace(">2<", ">3<"), false),
        (saved.replace(" ici.", " là."), false),
    ] {
        let mut calls = 0;
        let (_, counts) = repair(
            crate::translation::retry_plan::RetryScope::All,
            None,
            &source,
            &draft,
            "fr",
            Coverage {
                retained: 1,
                ..Default::default()
            },
            |_, _| {
                calls += 1;
                Ok(Some(Ok(())))
            },
            |_, _, _, _| Ok(()),
        )
        .unwrap();
        assert_eq!(calls, usize::from(matches));
        assert_eq!(counts.translated, calls);
    }
}

#[test]
fn single_note_decisions_survive_library_reopen() {
    use crate::document_uploads::{open_document_uploads_db, persist_derived_document};
    use crate::translation::{commands::tests::fixture, source::load_reader_snapshot};

    for (lang, claim, label) in [
        (
            "es",
            "El patio sigue cerrado.",
            "Original Spanish (untranslated)",
        ),
        (
            "fr",
            "La cour reste fermée.",
            "Original French (untranslated)",
        ),
    ] {
        for (revision, accept) in [
            (7, false),
            (7, true),
            (8, false),
            (8, true),
            (9, false),
            (9, true),
        ] {
            let (_dir, app, _) = fixture();
            let app = app.handle();
            let url = "/uploads/abc123.html";
            let tail = match (revision, lang) {
                (9, "es") => " Hasta mañana.",
                (9, _) => " À demain.",
                _ => "",
            };
            let english_tail = if tail.is_empty() {
                ""
            } else {
                " Until tomorrow."
            };
            let html = format!("<p><em>{claim}</em><a id='r' role='doc-noteref' href='https://example.org/guide#n'><sup>17</sup></a>{tail}</p><aside id='n'><p>17. <a role='doc-backlink' href='https://example.org/guide#r'>↩</a></p></aside>");
            let mut db = open_document_uploads_db(app).unwrap();
            persist_derived_document(
                app,
                &mut db,
                "abc123",
                url,
                "Guide",
                "html",
                html,
                &[],
                1,
                |_| Ok(()),
            )
            .unwrap();
            let source = load_reader_snapshot(app, url).unwrap();
            let doc = parse_html_document(&source.view_html);
            mark_original(
                doc.select_first("p").unwrap().as_node(),
                label,
                lang,
                "invalid-draft",
            );
            let mut req: TranslationStartRequest = serde_json::from_value(serde_json::json!({"documentUrl": url, "modelId":"hy-mt3-7b-q4-k-m", "sourceLanguage":lang, "targetLanguage":"en","qualityMode":"balanced"})).unwrap();
            let initial = storage::persist_rendered(
                app,
                &req,
                &source,
                "initial",
                "Guide".into(),
                doc.to_string(),
                1,
                1,
                None,
            )
            .unwrap();
            req.retry_variant_id = Some(initial.id.clone());
            // Previously exhausted drafts should offer just the newly eligible repair.
            db.execute("UPDATE translated_documents SET settings_json=json_set(settings_json,'$.recoveryRevision',?2,'$.retryableOriginals',0) WHERE id=?1", rusqlite::params![initial.id, revision]).unwrap();
            let saved = storage::load_retry(app, &req, &source).unwrap().unwrap();
            let plain = revision == 8;
            assert_eq!(
                saved.scope,
                if revision == 9 {
                    RetryScope::InteriorNote
                } else if plain {
                    RetryScope::PlainTerminal
                } else {
                    RetryScope::TerminalNote
                }
            );
            let mut choices = 0;
            let english = if accept {
                "The courtyard remains closed."
            } else {
                "The courtyard opens."
            };
            let (html, coverage) = render(
                None,
                &source.view_html,
                &saved,
                lang,
                |_| Ok(true),
                |input| {
                    assert_eq!(input.contains("<a "), !plain);
                    let output = input.replace(claim, english);
                    Ok(Ok(if revision == 9 {
                        output.replace(tail, english_tail)
                    } else {
                        output.replace("<a data-pc=\"1\">", "</a>")
                    }))
                },
                Some(&mut |original, candidate| {
                    choices += 1;
                    assert_eq!(original.select_first("em").unwrap().text_contents(), claim);
                    assert_eq!(
                        candidate.text_contents(),
                        format!("{english}17{english_tail}")
                    );
                    assert_eq!(candidate.select_first("em").is_err(), plain);
                    Ok(accept)
                }),
                |_, _, _, _| Ok(()),
            )
            .unwrap();
            assert_eq!(choices, 1);
            assert_eq!(coverage.retained, usize::from(!accept));
            let result = storage::persist_rendered(
                app,
                &req,
                &source,
                "review",
                "Guide".into(),
                html,
                coverage.translated,
                coverage.retained,
                Some(&saved),
            )
            .unwrap();
            let reopened = parse_html_document(
                load_reader_snapshot(app, &result.document_url)
                    .unwrap()
                    .view_html,
            );
            assert!(reopened
                .select_first("p")
                .unwrap()
                .text_contents()
                .ends_with(&format!(
                    "{}17{}",
                    if accept { english } else { claim },
                    if accept { english_tail } else { tail }
                )));
            assert_eq!(
                reopened
                    .select_first("p")
                    .unwrap()
                    .attributes
                    .borrow()
                    .get("lang"),
                Some(if accept { "en" } else { lang })
            );
            assert_eq!(
                reopened
                    .select_first("[data-papercut-formatting-review=simplified]")
                    .is_ok(),
                accept && plain
            );
            let original = parse_html_document(&source.view_html);
            for selector in ["a[role=doc-noteref]", "a[role=doc-backlink]"] {
                let a = original.select_first(selector).unwrap();
                let b = reopened.select_first(selector).unwrap();
                assert_eq!(*a.attributes.borrow(), *b.attributes.borrow());
                assert_eq!(a.text_contents(), b.text_contents());
            }
        }
    }
}

#[test]
fn exhausted_draft_retries_verified_edge_anchors_only() {
    use crate::document_uploads::{open_document_uploads_db, persist_derived_document};
    use crate::translation::{commands::tests::fixture, source::load_reader_snapshot};
    let (_dir, app, _) = fixture();
    let app = app.handle();
    let url = "/uploads/abc123.html";
    let mut db = open_document_uploads_db(app).unwrap();
    let original = "<p><a href='#end'>1</a></p><p><a id='start'></a>La casa azul<a id='end'></a></p><p>La <a id='middle'></a>otra casa</p>";
    persist_derived_document(
        app,
        &mut db,
        "abc123",
        url,
        "Guide",
        "html",
        original.into(),
        &[],
        1,
        |_| Ok(()),
    )
    .unwrap();
    let source = load_reader_snapshot(app, url).unwrap();
    let doc = parse_html_document(&source.view_html);
    for p in doc.select("p").unwrap().skip(1).collect::<Vec<_>>() {
        mark_original(
            p.as_node(),
            "Original Spanish (untranslated)",
            "es",
            "protected-destination",
        );
    }
    let mut req: TranslationStartRequest=serde_json::from_value(serde_json::json!({"documentUrl":url,"modelId":"hy-mt3-7b-q4-k-m","sourceLanguage":"es","targetLanguage":"en","qualityMode":"balanced"})).unwrap();
    let saved = storage::persist_rendered(
        app,
        &req,
        &source,
        "first",
        "Guide".into(),
        doc.to_string(),
        1,
        2,
        None,
    )
    .unwrap();
    db.execute("UPDATE translated_documents SET settings_json=json_set(settings_json,'$.recoveryRevision',11,'$.retryableOriginals',0) WHERE id=?1",[&saved.id]).unwrap();
    req.retry_variant_id = Some(saved.id);
    let snap = storage::load_retry(app, &req, &source).unwrap().unwrap();
    assert_eq!(snap.scope, RetryScope::EdgeAnchors);
    let (html, c) = render(
        None,
        &source.view_html,
        &snap,
        "es",
        |_| Ok(true),
        |s| {
            assert!(s.contains("La casa azul"));
            Ok(Ok("The blue house".into()))
        },
        None,
        |_, total, _, _| {
            assert_eq!(total, 1);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!((c.translated, c.retained), (2, 1));
    let saved = storage::persist_rendered(
        app,
        &req,
        &source,
        "retry",
        "Guide".into(),
        html,
        c.translated,
        c.retained,
        Some(&snap),
    )
    .unwrap();
    let reopened = parse_html_document(
        load_reader_snapshot(app, &saved.document_url)
            .unwrap()
            .view_html,
    );
    let p = reopened
        .select_first("#end")
        .unwrap()
        .as_node()
        .parent()
        .unwrap();
    assert_eq!(p.text_contents(), "The blue house");
    assert_eq!(
        p.first_child().unwrap(),
        reopened.select_first("#start").unwrap().as_node().clone()
    );
    assert_eq!(
        p.last_child().unwrap(),
        reopened.select_first("#end").unwrap().as_node().clone()
    );
    assert!(reopened.select_first("a[href='#end']").is_ok());
    assert!(reopened
        .select_first("p[data-papercut-retention-reason='protected-destination'] #middle")
        .is_ok());
}

#[test]
fn interrupted_cell_retry_counts_cells_and_reopens_each_reading_once() {
    use crate::translation::commands::tests::invoke;
    use crate::translation::{commands::tests::fixture, source::load_reader_snapshot};
    use std::io::{Cursor, Read};
    for (lang, open, door, entry) in [
        ("es", "Abre", "la puerta", "Banco puede significar bench."),
        ("fr", "Ouvrez", "la porte", "Livre peut signifier book."),
    ] {
        let (_dir, app, window) = fixture();
        let app = app.handle();
        let original = format!("<p id='guide'>Guide</p><table><tr><td>{open} <em>{door}</em> <a href='#guide'>1</a>.</td><td>{entry}</td><td><i>Alex Morgan Lee</i></td><td>42</td></tr></table>");
        let input = tempfile::tempdir().unwrap();
        let path = input.path().join("guide.html");
        std::fs::write(&path, &original).unwrap();
        let imported = invoke(
            &window,
            "document_uploads_import_paths",
            serde_json::json!({"request":{"paths":[path]}}),
        )
        .unwrap();
        let url = imported["imported"][0]["url"].as_str().unwrap();
        let source = load_reader_snapshot(app, url).unwrap();
        let (html, initial) = super::super::render(
            None,
            &source.view_html,
            "Guide",
            lang,
            || false,
            |s| Ok(Ok(s.into())),
            |_| unreachable!(),
            |_, _, _, _| Ok(None),
            |_, _, _, _| Ok(()),
        )
        .unwrap();
        let mut req: TranslationStartRequest=serde_json::from_value(serde_json::json!({"documentUrl":url,"modelId":"hy-mt3-7b-q4-k-m","sourceLanguage":lang,"targetLanguage":"en","qualityMode":"balanced"})).unwrap();
        let saved = storage::persist_rendered(
            app,
            &req,
            &source,
            "first",
            "Guide".into(),
            html,
            initial.translated,
            initial.retained,
            None,
        )
        .unwrap();
        assert_eq!(saved.retryable_originals, Some(3));
        // Exercise the same count refresh when opening a draft from the previous release.
        if lang == "fr" {
            crate::document_uploads::open_document_uploads_db(app).unwrap().execute("UPDATE translated_documents SET settings_json=json_set(settings_json,'$.recoveryRevision',12,'$.retryableOriginals',0) WHERE id=?1",[&saved.id]).unwrap();
        }
        assert_eq!(
            storage::list_translated_documents(app).unwrap()[0].retryable_originals,
            Some(3)
        );
        req.retry_variant_id = Some(saved.id);
        let mut calls = Vec::new();
        let mut run = |resume| {
            let snap = storage::load_retry(app, &req, &source).unwrap().unwrap();
            assert_eq!(
                snap.scope,
                if lang == "fr" {
                    RetryScope::TableCells
                } else {
                    RetryScope::Manual
                }
            );
            let cp = Checkpoint::open(app, &req, "Guide", "cell-test", resume).unwrap();
            let (html, c) = render(
                Some(&cp),
                &source.view_html,
                &snap,
                lang,
                |_| Ok(true),
                |s| {
                    calls.push(s.to_owned());
                    Ok(Ok(s
                        .replace(open, "Open")
                        .replace(door, "the door")
                        .replace(entry, "A word can have several meanings.")))
                },
                None,
                |done, total, _, _| {
                    assert_eq!(total, 3);
                    if !resume && done == 1 {
                        Err("test interruption".to_string())
                    } else {
                        Ok(())
                    }
                },
            )?;
            storage::persist_rendered(
                app,
                &req,
                &source,
                "retry",
                "Guide".into(),
                html,
                c.translated,
                c.retained,
                Some(&snap),
            )
        };
        assert_eq!(run(false).unwrap_err(), "test interruption");
        let result = run(true).unwrap();
        assert_eq!(calls.len(), 3);
        assert!(calls[0].contains(open));
        assert!(calls[1].contains(entry));
        assert_eq!(result.retryable_originals, Some(0));
        let reopened = parse_html_document(
            load_reader_snapshot(app, &result.document_url)
                .unwrap()
                .view_html,
        );
        let zip = crate::translation::export_pair::exported_zip(app, &result.id);
        let mut archive = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
        let mut html = String::new();
        archive
            .by_name("english.html")
            .unwrap()
            .read_to_string(&mut html)
            .unwrap();
        let exported = parse_html_document(html);
        for doc in [&reopened, &exported] {
            let cells: Vec<_> = doc.select("td").unwrap().collect();
            for (i, cell) in cells[..2].iter().enumerate() {
                let node = cell.as_node();
                assert_eq!(node.select("p[lang=en]").unwrap().count(), 1);
                assert_eq!(node.select(&format!("p[lang={lang}]")).unwrap().count(), 1);
                assert_eq!(
                    node.select_first("p[lang=en]").unwrap().text_contents(),
                    if i == 0 {
                        "Open the door 1."
                    } else {
                        "A word can have several meanings."
                    }
                );
            }
            assert_eq!(cells[0].as_node().select("em").unwrap().count(), 2);
            assert_eq!(
                cells[0]
                    .as_node()
                    .select("a[href='#guide']")
                    .unwrap()
                    .count(),
                2
            );
            assert_eq!(cells[2].text_contents(), "Alex Morgan Lee");
            assert_eq!(
                cells[2].as_node().select("p[lang=en] > i").unwrap().count(),
                1
            );
            assert_eq!(cells[3].as_node().select("p[lang=en]").unwrap().count(), 0);
        }
        assert!(storage::load_retry(app, &req, &source).is_err());
    }
}

#[test]
fn legacy_retry_overcount_reuses_verified_checkpoint_ordinals() {
    use crate::document_uploads::{open_document_uploads_db, persist_derived_document};
    use crate::translation::{commands::tests::fixture, source::load_reader_snapshot};

    let (_profile, app, _) = fixture();
    let app = app.handle();
    let url = "/uploads/abc123.html";
    let mut db = open_document_uploads_db(app).unwrap();
    let original = "<p id='r'>Autre.</p><p>La porte.</p>";
    persist_derived_document(
        app,
        &mut db,
        "abc123",
        url,
        "Book",
        "html",
        original.into(),
        &[],
        1,
        |_| Ok(()),
    )
    .unwrap();
    let source = load_reader_snapshot(app, url).unwrap();
    let unmatched = ORIGINAL
        .replace(" id='r'", "")
        .replace("Autre.", "Changed.");
    let saved = format!("{ORIGINAL}{unmatched}");
    let mut request = serde_json::from_value(serde_json::json!({
        "documentUrl":url,"modelId":"hy-mt3-7b-q4-k-m","sourceLanguage":"fr","targetLanguage":"en","qualityMode":"balanced"
    })).unwrap();
    let result = storage::persist_rendered(
        app,
        &request,
        &source,
        "test",
        "Draft".into(),
        saved,
        1,
        2,
        None,
    )
    .unwrap();
    request.retry_variant_id = Some(result.id.clone());
    db.execute("UPDATE translated_documents SET settings_json=json_set(settings_json,'$.recoveryRevision',13,'$.retryScope','all','$.retryableOriginals',2) WHERE id=?1", [&result.id]).unwrap();
    let original_checkpoint =
        Checkpoint::open(app, &request, "Draft", "fingerprint", false).unwrap();
    original_checkpoint
        .put(0, "<p id='r'>Other.</p>", None, 2)
        .unwrap();
    drop(original_checkpoint);

    let snapshot = storage::load_retry(app, &request, &source)
        .unwrap()
        .unwrap();
    assert_eq!(
        storage::list_translated_documents(app).unwrap()[0].retryable_originals,
        Some(1)
    );
    let resumed = Checkpoint::open(app, &request, "Draft", "fingerprint", true).unwrap();
    let (html, coverage) = render(
        Some(&resumed),
        &source.view_html,
        &snapshot,
        "fr",
        |_| Ok(true),
        |_| panic!("The verified passage was already cached"),
        None,
        |_, total, _, _| {
            assert_eq!(total, 1);
            Ok(())
        },
    )
    .unwrap();
    assert!(html.contains("Other."));
    assert!(html.contains("Changed."));
    assert_eq!((coverage.translated, coverage.retained), (2, 1));
    assert_eq!(
        crate::translation::runtime::checkpoint::list(app).unwrap()[0].total,
        1
    );
}

/// Generate the portable package for DS-016 with production import and save code.
#[test]
#[ignore = "writes a disposable fixture for the opt-in packaged Linux smoke"]
fn write_packaged_retry_fixture() {
    use crate::translation::{
        commands::tests::{fixture, invoke},
        source::load_reader_snapshot,
    };

    let destination =
        std::env::var_os("PAPERCUT_SMOKE_LIBRARY").expect("set PAPERCUT_SMOKE_LIBRARY");
    let (_profile, app, window) = fixture();
    let app = app.handle();
    let model = crate::translation::models::catalog::SMALL_MANIFEST;
    let scratch = tempfile::tempdir().unwrap();
    let file = scratch.path().join("smoke.html");
    std::fs::write(&file, "<html lang='es'><title>Translation Smoke Source</title><p>Sentinel English paragraph.</p><p><a id='start'></a>La puerta azul está abierta.<a id='end'></a></p><p>See <a href='#end'>the note</a>.</p>").unwrap();
    let original = invoke(
        &window,
        "document_uploads_import_paths",
        serde_json::json!({"request":{"paths":[file]}}),
    )
    .unwrap();
    let url = original["imported"][0]["url"].as_str().unwrap();
    let source = load_reader_snapshot(app, url).unwrap();
    let draft = parse_html_document(&source.view_html);
    let paragraph = draft
        .select_first("#start")
        .unwrap()
        .as_node()
        .parent()
        .unwrap();
    mark_original(
        &paragraph,
        "Original Spanish (untranslated)",
        "es",
        "protected-destination",
    );
    let request = serde_json::from_value(serde_json::json!({
        "documentUrl":url,"modelId":"hy-mt3-1.8b-q4-k-m","sourceLanguage":"es","targetLanguage":"en","qualityMode":"balanced"
    })).unwrap();
    let saved = storage::persist_rendered(
        app,
        &request,
        &source,
        "smoke",
        "Translation Smoke Draft".into(),
        draft.to_string(),
        2,
        1,
        None,
    )
    .unwrap();
    assert_eq!(saved.retryable_originals, Some(1));
    let archive = crate::library_transfer::test_support::encoded_package(
        app,
        &[&source.document_id, &saved.id],
    );
    // Never overwrite a smoke input or a user backup.
    use std::io::Write;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .unwrap()
        .write_all(&archive.into_inner())
        .unwrap();
    // With local weights, verify the same candidate and ZIP on the backend even when
    // the packaged WebDriver prerequisites are missing.
    if let Some(weights) = std::env::var_os("PAPERCUT_TRANSLATION_SMOKE_MODEL") {
        use std::io::{Cursor, Read};
        use tauri::Manager;
        let installed = app
            .path()
            .app_data_dir()
            .unwrap()
            .join("translation/models")
            .join(model.directory_name);
        std::fs::create_dir_all(&installed).unwrap();
        let path = installed.join(model.files[0].path);
        if std::fs::hard_link(&weights, &path).is_err() {
            std::fs::copy(weights, &path).unwrap();
        }
        let result = invoke(&window, "translation_start", serde_json::json!({"request":{
            "documentUrl":url,"modelId":model.model_id,"sourceLanguage":"es","targetLanguage":"en",
            "qualityMode":"balanced","retryVariantId":saved.id,"hardwareAcceleration":false
        }})).unwrap();
        assert_eq!(result["retainedOriginals"], 0);
        let reopened = load_reader_snapshot(app, &saved.document_url).unwrap();
        let doc = parse_html_document(reopened.view_html);
        let anchor = doc.select_first("#end").unwrap();
        let parent = anchor.as_node().parent().unwrap();
        let english = parent.text_contents().to_ascii_lowercase();
        assert!(
            english.contains("door") && english.contains("blue"),
            "{english}"
        );
        let bytes = crate::translation::export_pair::exported_zip(app, &saved.id);
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut draft = String::new();
        archive
            .by_name("english.html")
            .unwrap()
            .read_to_string(&mut draft)
            .unwrap();
        assert!(draft.contains("Sentinel English paragraph."));
        assert!(draft.contains("id=\"end\"") && draft.contains("href=\"#end\""));
        let mut original = String::new();
        archive
            .by_name("original.html")
            .unwrap()
            .read_to_string(&mut original)
            .unwrap();
        assert!(original.contains("La puerta azul está abierta."));
    }
}
