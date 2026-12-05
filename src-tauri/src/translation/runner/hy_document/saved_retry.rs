//! Recover only labeled originals whose position and markup match the verified source.
use super::*;
use crate::translation::storage::{retryable_originals, RetrySnapshot};

pub(super) fn render(
    source_html: &str,
    snapshot: &RetrySnapshot,
    language: &str,
    fits: impl Fn(&str) -> Result<bool, String>,
    mut translate: impl FnMut(&str) -> Result<PassageDraft, String>,
    progress: impl FnMut(usize, usize, Coverage, Vec<LiveDraftBlock>) -> Result<(), String>,
) -> Result<(String, Coverage), String> {
    repair(
        source_html,
        &snapshot.html,
        language,
        Coverage {
            pre_kept_fragments: 0,
            translated: snapshot.translated,
            retained: snapshot.retained,
        },
        |source, invalid_draft| {
            recovery::recover_paragraph(source, language, invalid_draft, &fits, &mut translate)
        },
        progress,
    )
}

fn repair(
    source_html: &str,
    saved_html: &str,
    language: &str,
    mut coverage: Coverage,
    mut recover: impl FnMut(&NodeRef, bool) -> Result<Option<Result<(), &'static str>>, String>,
    mut progress: impl FnMut(usize, usize, Coverage, Vec<LiveDraftBlock>) -> Result<(), String>,
) -> Result<(String, Coverage), String> {
    let source = parse_html_document(source_html);
    let saved = parse_html_document(saved_html);
    let blocks = reader_block_nodes(&source);
    let paths = live_draft::reader_paths(&source, &blocks);
    coverage.pre_kept_fragments = saved.select("span[data-papercut-translation-review='original'][data-papercut-retention-reason='unsupported-source']")
        .expect("static selector").count();
    let original_blocks: std::collections::HashMap<_, _> = blocks
        .iter()
        .enumerate()
        .map(|(i, n)| (std::rc::Rc::as_ptr(&n.0), i))
        .collect();
    let candidates: HashSet<_> = retryable_originals(&saved)
        .map(|n| std::rc::Rc::as_ptr(&n.0))
        .collect();
    let total = candidates.len();
    if total > coverage.retained {
        return Err("Saved original count does not match the translation.".into());
    }
    let label = match language {
        "es" => "[Original Spanish (untranslated)] ",
        "fr" => "[Original French (untranslated)] ",
        _ => return Err("Unsupported translation source language.".into()),
    };
    progress(0, total, coverage, Vec::new())?;
    let mut done = 0;
    let mut pending = vec![(
        source.select_first("body").unwrap().as_node().clone(),
        saved.select_first("body").unwrap().as_node().clone(),
    )];
    while let Some((original, target)) = pending.pop() {
        let (Some(left), Some(right)) = (original.as_element(), target.as_element()) else {
            continue;
        };
        if left.name != right.name {
            continue;
        }
        if let Some(&ordinal) = original_blocks.get(&std::rc::Rc::as_ptr(&original.0)) {
            // A body-only reader stores its review marker on a single wrapper because
            // the sanitizer rebuilds the body. Verify the wrapper contents separately.
            let body = left.name.local.as_ref() == "body";
            let marked = if body {
                target.first_child().filter(|node| {
                    node.next_sibling().is_none()
                        && node
                            .as_element()
                            .is_some_and(|el| el.name.local.as_ref() == "div")
                })
            } else {
                Some(target.clone())
            };
            let Some(marked) = marked else { continue };
            if candidates.contains(&std::rc::Rc::as_ptr(&marked.0))
                && same_original(&original, &marked, label, body)
            {
                // The source DOM is disposable and still has its real ancestors for protection checks.
                // The saved DOM is touched only after complete, validated recovery.
                let invalid_draft = marked
                    .as_element()
                    .unwrap()
                    .attributes
                    .borrow()
                    .get("data-papercut-retention-reason")
                    == Some("invalid-draft");
                let repaired = matches!(recover(&original, invalid_draft)?, Some(Ok(())));
                if repaired {
                    if body {
                        marked.detach();
                        for child in original.children() {
                            target.append(child);
                        }
                        right.attributes.borrow_mut().insert("lang", "en".into());
                    } else {
                        left.attributes.borrow_mut().insert("lang", "en".into());
                        target.insert_before(original.clone());
                        target.detach();
                    }
                    coverage.retained -= 1;
                    coverage.translated += 1;
                }
                done += 1;
                let reason = marked
                    .as_element()
                    .unwrap()
                    .attributes
                    .borrow()
                    .get("data-papercut-retention-reason")
                    .map(str::to_owned);
                let block = if repaired {
                    live_draft::finalized(
                        if body { &target } else { &original },
                        Some(ordinal),
                        paths[ordinal].1.clone(),
                        "en",
                        None,
                    )
                } else {
                    live_draft::finalized(
                        &marked,
                        Some(ordinal),
                        paths[ordinal].1.clone(),
                        language,
                        reason.as_deref(),
                    )
                };
                progress(done, total, coverage, vec![block])?;
            }
            continue;
        }
        // Refuse this branch if the sanitized reader changed its sibling structure.
        // Children of accepted blocks may be entirely different and are never traversed.
        let left: Vec<_> = original.children().collect();
        let right: Vec<_> = target.children().collect();
        if left.len() == right.len() {
            pending.extend(left.into_iter().zip(right).rev());
        }
    }
    if done != total {
        progress(total, total, coverage, Vec::new())?;
    }
    Ok((saved.to_string(), coverage))
}

fn same_original(source: &NodeRef, saved: &NodeRef, label: &str, body: bool) -> bool {
    let Some(marker) = saved.first_child() else {
        return false;
    };
    if !marker.as_element().is_some_and(|el| {
        el.name.local.as_ref() == "span"
            && el
                .attributes
                .borrow()
                .get("data-papercut-translation-review")
                == Some("label")
    }) || marker.text_contents() != label
    {
        return false;
    }
    let attributes = |node: &NodeRef| {
        let mut attrs = node.as_element().unwrap().attributes.borrow().clone();
        for name in [
            "lang",
            "data-papercut-translation-review",
            "data-papercut-retention-reason",
            "data-papercut-section",
        ] {
            attrs.remove(name);
        }
        attrs.map
    };
    (if body {
        attributes(saved).is_empty()
    } else {
        attributes(source) == attributes(saved)
    }) && source
        .children()
        .map(|n| n.to_string())
        .eq(saved.children().skip(1).map(|n| n.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    const ORIGINAL: &str = "<p id='r' data-papercut-retention-reason='formatting' data-papercut-translation-review='original' lang='fr'><span data-papercut-translation-review='label'>[Original French (untranslated)] </span>Autre.</p>";

    /// Exercise the saved-reader match, atomic paragraph restoration and coverage
    /// decision with real weights. Only built-in controls may print reader text.
    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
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
                "es" => include_str!("../../passage_markup/fixtures/intact-es.html"),
                "fr" => include_str!("../../passage_markup/fixtures/intact-fr.html"),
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
                use crate::document_uploads::{open_document_uploads_db,persist_derived_document};
                let (dir,app,_)=crate::translation::commands::tests::fixture();
                let app_handle=app.handle();
                let url="/uploads/abc123.html";
                let mut db=open_document_uploads_db(app_handle).unwrap();
                persist_derived_document(app_handle,&mut db,"abc123",url,"Control","html",source.clone(),&[],1,|_|Ok(())).unwrap();
                let reader=crate::translation::source::load_reader_snapshot(app_handle,url).unwrap();
                let mut request:TranslationStartRequest=serde_json::from_value(serde_json::json!({"documentUrl":url,"modelId":"hy-mt3-7b-q4-k-m","sourceLanguage":lang,"targetLanguage":"en","qualityMode":"balanced"})).unwrap();
                let stored=storage::persist_rendered(app_handle,&request,&reader,"initial","Control".into(),before.clone(),0,1,None).unwrap();
                crate::document_uploads::open_document_uploads_db(app_handle).unwrap().execute(
                    "UPDATE translated_documents SET settings_json=json_set(settings_json, '$.retryableOriginals', 1) WHERE id=?1", [&stored.id],
                ).unwrap();
                request.retry_variant_id=Some(stored.id);
                let snapshot=storage::load_retry(app_handle,&request,&reader).unwrap().unwrap();
                (dir,app,reader,request,snapshot,stored.document_url)
            });
            let mut calls = 0;
            let mut result = None;
            let (html, counts) = repair(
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

    #[test]
    fn verifies_the_wrapper_for_a_body_only_reader() {
        let saved = ORIGINAL
            .replace("<p id='r'", "<div")
            .replace("</p>", "</div>");
        let (html, counts) = repair(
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
}
