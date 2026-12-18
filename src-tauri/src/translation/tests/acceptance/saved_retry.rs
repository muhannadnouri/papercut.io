use super::*;

/// Exercise the saved-reader match, atomic paragraph restoration and coverage
/// decision with real weights. Only built-in controls may print reader text.
#[test]
#[ignore = "requires local weights; optional private reader paragraph on stdin"]
fn replay_one_intact_save() {
    use std::io::Read;
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let lang = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
    let public = input.trim().is_empty();
    if public {
        input = match lang.as_str() {
            "es" => include_str!("../fixtures/intact-es.html"),
            "fr" => include_str!("../fixtures/intact-fr.html"),
            _ => panic!("unsupported language"),
        }
        .into();
    }
    let model = Session::load(
        std::path::Path::new(&std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    if public {
        // Fewer than the word ceiling for a paragraph, but the marked-up
        // prompt exceeds Hy's context. Preflight must skip even the short group.
        let text = format!(
            "<p>Otra flor crece. Una {}hoja verde.</p>",
            format!("{} ", "¿".repeat(100)).repeat(150)
        );
        let doc = parse_html_document(&text);
        let p = doc.select_first("p").unwrap();
        assert!(!model.prompt_fits(&text).unwrap());
        assert!(recovery::retry_paragraph(
            p.as_node(),
            "es",
            &|s| model.prompt_fits(s),
            |_| panic!("over-budget prompt reached inference")
        )
        .unwrap()
        .is_none());
    }
    let doc = parse_html_document(&input);
    for (index, block) in reader_block_nodes(&doc).iter().enumerate() {
        let source = block.to_string();
        mark_original(
            block,
            if lang == "es" {
                "Original Spanish (untranslated)"
            } else {
                "Original French (untranslated)"
            },
            &lang,
            "formatting",
        );
        let before = block.to_string();
        // Only built-in controls go through disk storage. Private reader text
        // uses the same verified replacement path entirely in memory.
        let disk = public.then(|| {
            use crate::document_uploads::{open_document_uploads_db, persist_derived_document};
            use crate::translation::{commands::tests::fixture, source::load_reader_snapshot};

            let (dir, app, _) = fixture();
            let handle = app.handle();
            let url = "/uploads/abc123.html";
            let mut db = open_document_uploads_db(handle).unwrap();
            persist_derived_document(
                handle, &mut db, "abc123", url, "Control", "html", source.clone(), &[], 1, |_| Ok(()),
            )
            .unwrap();
            let reader = load_reader_snapshot(handle, url).unwrap();
            let mut request: TranslationStartRequest = serde_json::from_value(serde_json::json!({
                "documentUrl": url,
                "modelId": "hy-mt3-7b-q4-k-m",
                "sourceLanguage": lang,
                "targetLanguage": "en",
                "qualityMode": "balanced"
            }))
            .unwrap();
            let stored = storage::persist_rendered(
                handle, &request, &reader, "initial", "Control".into(), before.clone(), 0, 1, None,
            )
            .unwrap();
            db.execute(
                "UPDATE translated_documents SET settings_json=json_set(settings_json, '$.retryableOriginals', 1) WHERE id=?1",
                [&stored.id],
            ).unwrap();
            request.retry_variant_id = Some(stored.id);
            let snapshot = storage::load_retry(handle, &request, &reader).unwrap().unwrap();
            (dir, app, reader, request, snapshot, stored.document_url)
        });
        let mut calls = 0;
        let mut result = None;
        let (html, counts) = repair(
            crate::translation::retry_plan::RetryScope::All,
            None,
            disk.as_ref().map_or(&source, |d| &d.2.view_html),
            disk.as_ref().map_or(&before, |d| &d.4.html),
            &lang,
            Coverage {
                pre_kept_fragments: 0,
                translated: 0,
                retained: 1,
            },
            |n, _| {
                let outcome =
                    recovery::retry_paragraph(n, &lang, &|s| model.prompt_fits(s), |s| {
                        calls += 1;
                        let t = std::time::Instant::now();
                        let draft = model.generate(&lang, s, || Ok(()))?;
                        println!(
                            "group={calls} words={} seconds={:.2}",
                            parse_html_document(s)
                                .text_contents()
                                .split_whitespace()
                                .count(),
                            t.elapsed().as_secs_f64()
                        );
                        if public
                            && parse_html_document(s)
                                .text_contents()
                                .split_whitespace()
                                .count()
                                > 140
                        {
                            if let Ok(out) = &draft {
                                println!("control_draft={out}");
                            }
                        }
                        Ok(draft)
                    })?;
                result = outcome;
                Ok(outcome)
            },
            |_, _, _, _| Ok(()),
        )
        .unwrap();
        let saved = parse_html_document(&html);
        let p = saved.select_first("p").unwrap();
        if counts.retained == 1 {
            assert!(p.as_node().to_string() == before);
        } else {
            assert_eq!(counts.translated, 1);
            assert_eq!(p.attributes.borrow().get("lang"), Some("en"));
        }
        println!(
            "block={index} calls={calls} outcome={result:?} translated={} retained={}",
            counts.translated, counts.retained
        );
        if let Some((_dir, app, reader, request, previous, url)) = disk {
            if counts.retained == 1 {
                storage::finish_unchanged(app.handle(), &request, &reader, &previous).unwrap();
            } else {
                storage::persist_rendered(
                    app.handle(),
                    &request,
                    &reader,
                    "retry",
                    "Control".into(),
                    html.clone(),
                    counts.translated,
                    counts.retained,
                    Some(&previous),
                )
                .unwrap();
            }
            let reopened =
                crate::translation::source::load_reader_snapshot(app.handle(), &url).unwrap();
            let reopened = parse_html_document(&reopened.view_html);
            let stored = reopened.select_first("p").unwrap();
            assert_eq!(stored.text_contents(), p.text_contents());
            for selector in ["em", "strong"] {
                let spans = |n: &NodeRef| {
                    n.select(selector)
                        .unwrap()
                        .map(|x| x.text_contents())
                        .collect::<Vec<_>>()
                };
                assert_eq!(spans(stored.as_node()), spans(p.as_node()));
            }
            println!("control_reopened=true");
        }
        if public && counts.translated == 1 {
            println!("control_english={}", p.as_node());
        }
    }
}

// Local-only saved-draft replay. Inputs and reopened output stay in the caller's private directory.
#[test]
#[ignore = "requires local weights and a private saved-reader pair"]
fn reopen_local_recovery_pair() {
    reopen_pair(false);
}

/// Check the intact prompt independently of sentence recovery. Record only reason
/// codes in the log and save accepted drafts privately for passage-level grading.
#[test]
#[ignore = "requires local weights and a private saved-reader pair"]
fn diagnose_retained_formatting() {
    reopen_pair(true);
}

fn reopen_pair(diagnose_intact: bool) {
    use crate::document_uploads::{open_document_uploads_db, persist_derived_document};
    use crate::translation::{commands::tests::fixture, source::load_reader_snapshot};
    let dir = std::path::PathBuf::from(std::env::var_os("PAPERCUT_TEST_PAIR").unwrap());
    let read = |name| std::fs::read_to_string(dir.join(name)).unwrap();
    let language = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
    let model = Session::load(
        std::path::Path::new(&std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    let (_tmp, app, _) = fixture();
    let handle = app.handle();
    let url = "/uploads/abc123.html";
    let mut db = open_document_uploads_db(handle).unwrap();
    persist_derived_document(
        handle,
        &mut db,
        "abc123",
        url,
        "Test",
        "html",
        read("source"),
        &[],
        1,
        |_| Ok(()),
    )
    .unwrap();
    let source = load_reader_snapshot(handle, url).unwrap();
    let mut req: TranslationStartRequest = serde_json::from_value(serde_json::json!({"documentUrl":url,"modelId":"hy-mt3-7b-q4-k-m","sourceLanguage":language,"targetLanguage":"en","qualityMode":"balanced"})).unwrap();
    let draft = read("draft");
    let count = parse_html_document(&draft)
        .select("[data-papercut-retention-reason]")
        .unwrap()
        .count();
    let translated = reader_block_nodes(&parse_html_document(&source.view_html))
        .len()
        .checked_sub(count)
        .unwrap();
    let initial = storage::persist_rendered(
        handle,
        &req,
        &source,
        "old",
        "Test".into(),
        draft,
        translated,
        count,
        None,
    )
    .unwrap();
    db.execute("UPDATE translated_documents SET settings_json=json_remove(settings_json,'$.recoveryRevision') WHERE id=?1",[&initial.id]).unwrap();
    let info = storage::list_translated_documents(handle).unwrap();
    eprintln!("queued {:?} of {count}", info[0].retryable_originals);
    req.retry_variant_id = Some(initial.id);
    let snapshot = storage::load_retry(handle, &req, &source).unwrap().unwrap();
    let mut generate = |input: &str| model.generate(&language, input, || Ok(()));
    let progress = |done, _, c: Coverage, _: Vec<LiveDraftBlock>| {
        eprintln!("processed={done} accepted={}", c.translated);
        Ok(())
    };
    let (html, coverage) = if diagnose_intact {
        let notes = Footnotes::from_reader(&parse_html_document(&source.view_html));
        repair(
            crate::translation::retry_plan::RetryScope::All,
            None,
            &source.view_html,
            &snapshot.html,
            &language,
            Coverage {
                retained: count,
                translated,
                ..Default::default()
            },
            |node, reason| {
                if reason != "formatting" {
                    return Ok(None);
                }
                let result =
                    recovery::first_supported_attempt(&notes, node, &language, &mut generate)?;
                eprintln!("intact_formatting={result:?}");
                Ok(result)
            },
            progress,
        )
    } else {
        super::render(
            None,
            &source.view_html,
            &snapshot,
            &language,
            |s| model.prompt_fits(s),
            generate,
            None,
            progress,
        )
    }
    .unwrap();
    let result = storage::persist_rendered(
        handle,
        &req,
        &source,
        "retry",
        "Test".into(),
        html,
        coverage.translated,
        coverage.retained,
        Some(&snapshot),
    )
    .unwrap();
    let reopened = load_reader_snapshot(handle, &result.document_url).unwrap();
    let filename = if diagnose_intact {
        "reopened-intact"
    } else {
        "reopened"
    };
    std::fs::write(dir.join(filename), reopened.view_html).unwrap();
}
