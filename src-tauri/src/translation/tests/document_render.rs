use super::*;
use crate::translation::inference::GenerationLimit;
fn render(
    html: &str,
    title: &str,
    language: &str,
    mut translate: impl FnMut(&str) -> Result<Option<String>, String>,
    mut progress: impl FnMut(usize, usize, Option<LiveDraftBlock>) -> Result<(), String>,
) -> Result<(String, usize), String> {
    super::render(
        None,
        html,
        title,
        language,
        || false,
        |input| Ok(translate(input)?.ok_or(GenerationLimit::InvalidOutput)),
        |_| unreachable!(),
        |_, _, _, _| Ok(None),
        |done, total, _, passage| {
            progress(
                done,
                total,
                passage.into_iter().find(|p| p.section_ordinal.is_some()),
            )
        },
    )
    .map(|(html, counts)| (html, counts.retained))
}

#[test]
fn markdown_import_translates_reopens_and_exports_both_readers() {
    use crate::document_uploads::{
        get_source, upload_source_path, StoredSourceKind, UploadedDocumentSourceRequest,
    };
    use crate::translation::{
        commands::tests::{fixture, invoke},
        export_pair::exported_zip,
        source::load_reader_snapshot,
        storage::persist_rendered,
    };
    use serde_json::json;
    use std::io::{Cursor, Read};

    let (_fixture, app, window) = fixture();
    let files = tempfile::tempdir().unwrap();
    for (filename, lang, words) in [
        (
            "garden.md",
            "es",
            ["Jardín", "Mira el", "mapa", "Abre la puerta.", "Trae agua."],
        ),
        (
            "garden.markdown",
            "fr",
            [
                "Jardin",
                "Consultez le",
                "plan",
                "Ouvrez la porte.",
                "Apportez de l’eau.",
            ],
        ),
    ] {
        let [title, intro, map, numbered, bullet] = words;
        let path = files.path().join(filename);
        let markdown = format!(
            "# {title}\n\n{intro} **[{map}](https://example.org/garden#map)**.\n\n1. {numbered}\n\n- {bullet}\n\n<p data-papercut-translation-review=\"original\" data-papercut-retention-reason=\"formatting\" data-papercut-formatting-review=\"true\">{bullet}</p>\n"
        );
        std::fs::write(&path, markdown).unwrap();
        let imported = invoke(
            &window,
            "document_uploads_import_paths",
            json!({"request":{"paths":[path]}}),
        )
        .unwrap();
        let url = imported["imported"][0]["url"].as_str().unwrap();
        let source = load_reader_snapshot(app.handle(), url).unwrap();
        assert_eq!(source.format, "markdown");
        let stored_path =
            upload_source_path(app.handle(), &source.document_id, StoredSourceKind::Html).unwrap();
        let stored_html = std::fs::read_to_string(&stored_path).unwrap();
        assert!(!stored_html.contains("data-papercut-translation-review"));
        assert!(!stored_html.contains("data-papercut-retention-reason"));
        assert!(!stored_html.contains("data-papercut-formatting-review"));
        // Recreate an older stored reader to exercise the same protection on reopen.
        let legacy_html =
            stored_html.replacen("<p ", "<p data-papercut-translation-review=\"label\" ", 1);
        assert_ne!(legacy_html, stored_html);
        std::fs::write(stored_path, legacy_html).unwrap();
        let source = load_reader_snapshot(app.handle(), url).unwrap();
        assert!(!source
            .view_html
            .contains("data-papercut-translation-review"));
        let request = serde_json::from_value(json!({
            "documentUrl": url, "sourceLanguage": lang, "targetLanguage": "en",
            "qualityMode": "balanced", "modelId": "test"
        }))
        .unwrap();
        let (english, retained) = render(
            &source.view_html,
            "Garden Draft",
            lang,
            |input| {
                Ok(Some(
                    input
                        .replace(title, "Garden")
                        .replace(intro, "Consult the")
                        .replace(map, "map")
                        .replace(numbered, "Open the door.")
                        .replace(bullet, "Bring water."),
                ))
            },
            |_, _, _| Ok(()),
        )
        .unwrap();
        assert_eq!(retained, 0, "{lang}");
        let saved = persist_rendered(
            app.handle(),
            &request,
            &source,
            "test",
            "Garden Draft".into(),
            english,
            5,
            retained,
            None,
        )
        .unwrap();
        let reopened = get_source(
            app.handle(),
            UploadedDocumentSourceRequest {
                document_url: format!("/uploads/{}.html", saved.id),
            },
            false,
        )
        .unwrap();

        let check_reader = |html: &str, expected: [&str; 6]| {
            let reader = parse_html_document(html);
            let selectors = [
                "h1",
                "p",
                "p strong a[href='https://example.org/garden#map']",
                "ol > li",
                "ul > li",
                "ul + p",
            ];
            for (selector, expected) in selectors.into_iter().zip(expected) {
                assert_eq!(
                    reader.select_first(selector).unwrap().text_contents(),
                    expected,
                    "{lang} {selector}"
                );
            }
        };
        let english_words = [
            "Garden",
            "Consult the map.",
            "map",
            "Open the door.",
            "Bring water.",
            "Bring water.",
        ];
        check_reader(&reopened.html, english_words);

        let archive = exported_zip(app.handle(), &saved.id);
        let mut zip = zip::ZipArchive::new(Cursor::new(archive)).unwrap();
        let mut read = |name| {
            let mut html = String::new();
            zip.by_name(name)
                .unwrap()
                .read_to_string(&mut html)
                .unwrap();
            html
        };
        let exported = read("english.html");
        let export_doc = parse_html_document(&exported);
        let note = export_doc.select_first("aside.translation-note").unwrap();
        assert!(note
            .as_node()
            .select_first("a[href='source-reading-copy.html']")
            .is_ok());
        assert!(note
            .text_contents()
            .contains("Markdown source is included as an HTML reading copy"));
        note.as_node().detach();
        check_reader(&export_doc.to_string(), english_words);
        let original = read("source-reading-copy.html");
        assert!(parse_html_document(&original)
            .select_first("head > meta[charset='utf-8']")
            .is_ok());
        let original_sentence = format!("{intro} {map}.");
        check_reader(
            &original,
            [title, &original_sentence, map, numbered, bullet, bullet],
        );
    }
}

#[test]
fn imports_and_renders_link_labels_with_source_owned_destinations() {
    for (lang, opening, noun, conjunction, report, note) in [
        ("es", "Consulta el", "mapa", "y el", "informe", "Nota."),
        ("fr", "Consultez le", "plan", "et le", "rapport", "Note."),
    ] {
        let raw = format!(
            r##"<p>{opening} <a href="../map"><em>{noun}</em></a> {conjunction} <a href="https://example.org/report?lang=fr#intro">{report}</a><sup><a href="#note">[1]</a></sup>.</p><p id="note">{note}</p>"##
        );
        let imported = crate::document_uploads::prepare_html_document(&raw);
        let (html, retained) = render(
            &imported.view_html,
            "Guide",
            lang,
            |input| {
                assert!(!input.contains("href"));
                Ok(Some(
                    input
                        .replace(opening, "Consult the")
                        .replace(conjunction, "and the")
                        .replace(noun, "map")
                        .replace(report, "report")
                        .replace(note, "Note."),
                ))
            },
            |_, _, _| Ok(()),
        )
        .unwrap();
        assert_eq!(retained, 0);
        let saved = parse_html_document(crate::document_uploads::sanitize_html(&html));
        let p = saved.select_first("p").unwrap();
        assert_eq!(p.text_contents(), "Consult the map and the report[1].");
        assert_eq!(
            p.as_node().select_first("em").unwrap().text_contents(),
            "map"
        );
        assert_eq!(p.as_node().select("a").unwrap().count(), 2);
        assert_eq!(
            p.as_node()
                .select_first("a[href='https://example.org/report?lang=fr#intro']")
                .unwrap()
                .text_contents(),
            "report"
        );
        assert!(p.as_node().select_first("sup > a[href='#note']").is_ok());
        assert_eq!(
            saved.select_first("#note").unwrap().text_contents(),
            "Note."
        );
    }
}

#[test]
fn progress_reports_final_english_or_retained_source_with_emphasis() {
    let mut events = Vec::new();
    let (_, retained) = render(
        "<p>La <strong><em>lune</em></strong>.</p><p>Le <b>soleil</b>.</p>",
        "Sky",
        "fr",
        |input| {
            Ok(Some(if input.contains("lune") {
                input.replace("La ", "The ").replace("lune", "moon")
            } else {
                "unmarked rejected text".into()
            }))
        },
        |done, total, passage| {
            events.push((done, total, passage));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(retained, 1);
    assert_eq!(
        events
            .iter()
            .map(|(done, total, _)| (*done, *total))
            .collect::<Vec<_>>(),
        [(0, 2), (1, 2), (2, 2)]
    );
    assert!(events[0].2.is_none());
    for (event, language, retained, expected) in [
        (
            1,
            "en",
            false,
            [
                ("The ", false, false),
                ("moon", true, true),
                (".", false, false),
            ],
        ),
        (
            2,
            "fr",
            true,
            [
                ("Le ", false, false),
                ("soleil", true, false),
                (".", false, false),
            ],
        ),
    ] {
        let preview = events[event].2.as_ref().unwrap();
        assert_eq!(
            (preview.language.as_str(), preview.retained),
            (language, retained)
        );
        let runs: Vec<_> = preview
            .runs
            .iter()
            .map(|run| (run.text.as_str(), run.bold, run.italic))
            .collect();
        assert_eq!(runs, expected);
    }
}

#[test]
fn paired_and_single_passages_publish_and_save_in_reader_order() {
    let mut events = Vec::new();
    let mut pairs = 0;
    let mut singles = 0;
    let (saved, retained) = super::render(
        None,
        "<p>Un.</p><p>Deux.</p><p>Trois.</p><p><code>IV</code></p><p>Cinq.</p>",
        "Numbers",
        "fr",
        || true,
        |input| {
            singles += 1;
            Ok(Ok(input.replace("Trois", "Three").replace("Cinq", "Five")))
        },
        |[first, second]| {
            pairs += 1;
            assert!(first.contains("Un."));
            assert!(second.contains("Deux."));
            Ok([
                Err(GenerationLimit::OutputTokenLimit),
                Ok(second.replace("Deux", "Two")),
            ])
        },
        |_, _, _, _| Ok(None),
        |done, total, counts, passage| {
            assert_eq!(counts.translated + counts.retained, done);
            assert_eq!(total, 5);
            if let Some(passage) = passage.first() {
                assert_eq!(done, events.len() + 1);
                events.push((passage.retained, passage.runs[0].text.clone()));
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!((pairs, singles, retained.retained), (1, 2, 2));
    let expected = [
        (true, "Un."),
        (false, "Two."),
        (false, "Three."),
        (true, "IV"),
        (false, "Five."),
    ];
    let document = parse_html_document(saved);
    let blocks: Vec<_> = document.select("p").unwrap().collect();
    assert_eq!(blocks.len(), expected.len());
    assert_eq!(events.len(), expected.len());
    for ((block, event), (retained, text)) in blocks.iter().zip(events).zip(expected) {
        assert_eq!((event.0, event.1.as_str()), (retained, text));
        assert_eq!(
            block.attributes.borrow().get("lang"),
            Some(if retained { "fr" } else { "en" })
        );
        assert!(block.text_contents().ends_with(text));
    }
}

#[test]
fn retained_reasons_survive_sanitizing_and_match_live_coverage() {
    let mut reasons = Vec::new();
    let (html, counts) = super::render(
        None,
        "<p>Bonjour</p><p>Texte <b>gras</b></p><p><code>AB</code></p><p><span id='cite'>Lire</span></p>",
        "Example", "fr", || false,
        |input| if input.contains("Bonjour") { Ok(Err(GenerationLimit::OutputTokenLimit)) } else { Ok(Ok("plain draft".into())) },
        |_| unreachable!(),
        |_, _, _, _| Ok(None),
        |done, _, counts, passage| {
            if let Some(p) = passage.into_iter().next() { reasons.push(p.retention_reason.unwrap()); }
            assert_eq!(done, counts.retained);
            Ok(())
        },
    ).unwrap();
    assert_eq!((counts.translated, counts.retained), (0, 4));
    assert_eq!(
        reasons,
        [
            "output-limit",
            "formatting",
            "unsupported-source",
            "protected-destination"
        ]
    );
    let reader = parse_html_document(crate::document_uploads::sanitize_html(&html));
    let stored: Vec<_> = reader
        .select("[data-papercut-translation-review=original]")
        .unwrap()
        .map(|el| {
            el.attributes
                .borrow()
                .get("data-papercut-retention-reason")
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(reasons, stored);
}

#[test]
fn cancellation_during_pair_progress_stops_queued_work() {
    let mut events = Vec::new();
    let result = super::render(
        None,
        "<p>Un.</p><p>Deux.</p><p>Trois.</p>",
        "Numbers",
        "fr",
        || true,
        |_| panic!("queued passage was started"),
        |_| Ok(std::array::from_fn(|_| Err(GenerationLimit::TimedOut))),
        |_, _, _, _| Ok(None),
        |done, _, _, _| {
            events.push(done);
            if done == 1 {
                Err("cancelled".to_owned())
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(result.unwrap_err(), "cancelled");
    assert_eq!(events, [0, 1]);
}

#[test]
fn automatic_recovery_counts_once_and_does_not_retry_protected_or_accepted_blocks() {
    let mut attempts = 0;
    let mut latest = Vec::new();
    let (saved, counts) = super::render(
        None,
        "<p><em>Première phrase.</em> Deuxième phrase.</p><p>Accepté.</p><p><code>IV</code></p>",
        "Test",
        "fr",
        || true,
        |_| unreachable!(),
        |[_, second]| {
            Ok([
                Err(GenerationLimit::OutputTokenLimit),
                Ok(second.replace("Accepté", "Accepted")),
            ])
        },
        |target, done, total, counts| {
            attempts += 1;
            assert_eq!((done, total, counts.translated), (0, 3, 0));
            recovery::recover_paragraph(target, "fr", false, &|_| Ok(true), |input| {
                Ok(Ok(input
                    .replace("Première phrase", "First sentence")
                    .replace("Deuxième phrase", "Second sentence")))
            })
        },
        |_, _, _, event| {
            if let Some(p) = event.first() {
                latest.push(p.retained);
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!((attempts, counts.translated, counts.retained), (1, 2, 1));
    assert_eq!(latest, [false, false, true]);
    assert!(saved.contains("<em>First sentence.</em>"));
}

#[test]
fn cancellation_in_automatic_recovery_returns_no_rendered_document() {
    let result = super::render(
        None,
        "<p>Première phrase. Deuxième phrase.</p>",
        "Test",
        "fr",
        || false,
        |_| Ok(Err(GenerationLimit::InputContextLimit)),
        |_| unreachable!(),
        |target, _, _, _| {
            recovery::recover_paragraph(target, "fr", false, &|_| Ok(true), |_| {
                Err("cancelled".into())
            })
        },
        |done, _, _, _| {
            assert_eq!(done, 0);
            Ok(())
        },
    );
    assert_eq!(result.unwrap_err(), "cancelled");
}

#[test]
fn formatting_review_publishes_only_complete_paragraphs_and_quotes() {
    for tag in ["p", "blockquote"] {
        check_formatting_review(tag);
    }
}

#[test]
fn split_word_review_keeps_other_emphasis_and_can_fall_back_atomically() {
    for disposition in ["preserve", "broader", "cancel", "changed note"] {
        let doc = parse_html_document("<p>Les <em>grandes table</em>s restent au <strong>musée</strong>. Le rapport<a href='#n' role='doc-noteref'><sup>1</sup></a> confirme.</p>");
        let p = doc.select_first("p").unwrap();
        let node = p.as_node();
        let original = node.to_string();
        let mut selective = false;
        let result = recovery::recover_paragraph(node, "fr", false, &|_| Ok(true), |input| {
            if input.contains("tables") && input.contains("<strong") {
                selective = true;
                if disposition == "cancel" {
                    return Err("cancelled".into());
                }
                if disposition == "broader" {
                    return Ok(Err(GenerationLimit::InvalidOutput));
                }
            }
            let output = if disposition == "changed note" {
                input.replace(">1<", ">2<")
            } else {
                input.to_owned()
            };
            Ok(Ok(output))
        });
        assert!(selective);
        if disposition == "cancel" {
            assert_eq!(result.unwrap_err(), "cancelled");
            assert_eq!(node.to_string(), original);
        } else if disposition == "changed note" {
            assert_ne!(result.unwrap(), Some(Ok(())));
            assert_eq!(node.to_string(), original);
        } else {
            assert_eq!(result.unwrap(), Some(Ok(())));
            assert_eq!(
                node.text_contents(),
                "Les grandes tables restent au musée. Le rapport1 confirme."
            );
            assert_eq!(
                p.attributes.borrow().get("data-papercut-formatting-review"),
                Some("true")
            );
            assert_eq!(
                node.select_first("a[href='#n'] > sup")
                    .unwrap()
                    .text_contents(),
                "1"
            );
            if disposition == "preserve" {
                assert_eq!(
                    node.select_first("em").unwrap().text_contents().trim(),
                    "grandes"
                );
                assert_eq!(
                    node.select_first("strong").unwrap().text_contents(),
                    "musée"
                );
            } else {
                assert!(node.select_first("em,strong").is_err());
            }
        }
    }
}

fn check_formatting_review(tag: &str) {
    let source = format!("<{tag} id='station'><em>Une porte reste ouverte. Une note<a id='ref' href='#fn' role='doc-noteref'><sup>1</sup></a> reste.</em></{tag}>");
    for disposition in ["accept", "changed note", "cancel"] {
        let mut calls = 0;
        let result = super::render(
            None,
            &source,
            "Test",
            "fr",
            || false,
            |_| Ok(Err(GenerationLimit::InvalidOutput)),
            |_| unreachable!(),
            |target, _, _, _| {
                recovery::recover_paragraph(target, "fr", false, &|_| Ok(true), |input| {
                    calls += 1;
                    if calls == 1 {
                        return Ok(Ok("A door stays open.".into()));
                    }
                    match disposition {
                        "cancel" => Err("cancelled".into()),
                        "changed note" => Ok(Ok(input.replace(">1<", ">3<"))),
                        _ => Ok(Ok(input
                            .replace("Une note", "A note")
                            .replace(" reste.", " stays."))),
                    }
                })
            },
            |_, _, _, _| Ok(()),
        );
        assert_eq!(calls, 2);
        if disposition == "cancel" {
            assert_eq!(result.unwrap_err(), "cancelled");
            continue;
        }
        let (html, counts) = result.unwrap();
        let doc = parse_html_document(html);
        let p = doc.select_first(&format!("body > {tag}#station")).unwrap();
        assert_eq!(
            p.as_node()
                .select_first("a#ref[href='#fn'][role=doc-noteref] > sup")
                .unwrap()
                .text_contents(),
            "1"
        );
        if disposition == "accept" {
            assert_eq!((counts.translated, counts.retained), (1, 0));
            assert_eq!(
                p.attributes.borrow().get("data-papercut-formatting-review"),
                Some("true")
            );
            assert_eq!(p.text_contents(), "A door stays open. A note1 stays.");
        } else {
            assert_eq!((counts.translated, counts.retained), (0, 1));
            assert!(p
                .attributes
                .borrow()
                .get("data-papercut-formatting-review")
                .is_none());
            assert_eq!(
                p.as_node().select_first("em").unwrap().text_contents(),
                "Une porte reste ouverte. Une note1 reste."
            );
        }
    }
}

#[test]
fn live_pages_keep_fragments_and_complete_blocks_in_reader_order_until_job_ends() {
    let state = TranslationState::default();
    let _job = state.claim_job("model", "one").unwrap();
    let live = state.start_live_draft("one").unwrap();
    let source = "<body>Avant<h2>Titre</h2><table><tr><td><small><a href='#n'><sup><code>Note</code></sup></a></small></td></tr></table><p>Après</p>Fin</body>";
    let mut sizes = Vec::new();
    let (_, counts) = super::render(
        None,
        source,
        "English",
        "fr",
        || false,
        |text| Ok(Ok(text.replace("Titre", "Title").replace("Après", "After"))),
        |_| unreachable!(),
        |_, _, _, _| Ok(None),
        |done, _, counts, batch| {
            assert_eq!(counts.pre_kept_fragments, 3);
            assert_eq!(
                counts.translated + counts.retained - counts.pre_kept_fragments,
                done
            );
            sizes.push(live.append(batch)?);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(sizes, [1, 3, 5]);
    assert_eq!(counts.retained, 3);
    let page = state.live_draft_page("one", 1, 3).unwrap();
    assert_eq!(page.total, 5);
    assert_eq!(
        page.blocks
            .iter()
            .map(|b| b.runs[0].text.as_str())
            .collect::<Vec<_>>(),
        ["Title", "Note", "After"]
    );
    assert_eq!(page.blocks[0].heading_level, Some(2));
    assert_eq!(page.blocks[2].section_ordinal, Some(1));
    let note = &page.blocks[1];
    assert!(note.retained && note.section_ordinal.is_none());
    assert_eq!(note.language, "fr");
    assert_eq!(note.runs[0].href.as_deref(), Some("#n"));
    assert!(note.runs[0].superscript && note.runs[0].small && note.runs[0].code);
    assert!(note.reader_passage_path.ends_with("td:nth-of-type(1) > small:nth-of-type(1) > a:nth-of-type(1) > sup:nth-of-type(1) > code:nth-of-type(1) > span:nth-of-type(1)"));
    assert!(state.live_draft_page("two", 0, 32).is_err());
    assert!(state
        .live_draft_page("one", usize::MAX, usize::MAX)
        .unwrap()
        .blocks
        .is_empty());
    live.append(vec![note.clone(); 50]).unwrap();
    assert_eq!(
        state
            .live_draft_page("one", 0, usize::MAX)
            .unwrap()
            .blocks
            .len(),
        32
    );
    state.cancel("one").unwrap();
    assert!(live.append(vec![note.clone()]).is_err());
    assert!(state.live_draft_page("one", 0, 1).is_err());
    let next = state.start_live_draft("next").unwrap();
    assert_eq!(state.live_draft_page("next", 0, 5).unwrap().total, 0);
    drop(next);
    assert!(state.live_draft_page("next", 0, 5).is_err());
}

#[test]
fn live_draft_keeps_list_markers_without_adding_them_to_saved_text() {
    let source = crate::document_uploads::prepare_html_document(
        r#"<p>La carte.</p><ol start="7"><li>Note courte.</li><li><p>Autre note.</p>
        <p>Suite de la note.</p></li></ol><ul><li>Une remarque.</li></ul>"#,
    );
    let mut markers = Vec::new();
    let (saved, retained) = render(
        &source.view_html,
        "Notes",
        "fr",
        |text| {
            Ok(Some(
                text.replace("La carte.", "The map.")
                    .replace("Note courte.", "Short note.")
                    .replace("Autre note.", "Another note.")
                    .replace("Suite de la note.", "Note continued.")
                    .replace("Une remarque.", "A comment."),
            ))
        },
        |_, _, passage| {
            if let Some(passage) = passage {
                markers.push(passage.list_marker);
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(retained, 0);
    assert_eq!(
        markers.iter().map(Option::as_deref).collect::<Vec<_>>(),
        [None, Some("7."), Some("8."), None, Some("•")]
    );
    let saved = parse_html_document(saved);
    assert_eq!(
        saved
            .select_first("ol")
            .unwrap()
            .attributes
            .borrow()
            .get("start"),
        Some("7")
    );
    assert_eq!(
        saved.select_first("ol li").unwrap().text_contents(),
        "Short note."
    );
    assert_eq!(
        saved.select_first("ul li").unwrap().text_contents(),
        "A comment."
    );
}

#[test]
fn live_reader_includes_the_complete_grapheme_and_long_passage() {
    let prefix = "a".repeat(1023);
    let doc = parse_html_document(format!("<p>{prefix}👩‍🚀</p>"));
    let block = live_draft::finalized(
        doc.select_first("p").unwrap().as_node(),
        Some(0),
        String::new(),
        "fr",
        Some("formatting"),
    );
    assert_eq!(block.runs[0].text, format!("{prefix}👩‍🚀"));
}

#[test]
fn zero_or_all_refusals_survive_the_storage_sanitizer() {
    for (source, draft, expected) in [
        ("<p>La lune.</p>", Some("<p>The moon.</p>"), 0),
        ("<body>La lune.</body>", None, 1),
        ("<p>La <span id='x'>lune</span>.</p>", None, 1),
    ] {
        let (saved, count) = render(
            source,
            "Moon",
            "fr",
            |_| Ok(draft.map(str::to_owned)),
            |_, _, _| Ok(()),
        )
        .unwrap();
        let document = parse_html_document(crate::document_uploads::sanitize_html(&saved));
        assert_eq!(count, expected);
        assert_eq!(
            document
                .select("[data-papercut-translation-review=original]")
                .unwrap()
                .count(),
            count
        );
        if count == 0 {
            assert!(document.text_contents().contains("The moon."));
        } else {
            assert!(document.text_contents().contains("La lune."));
        }
    }
}
#[test]
fn mixed_document_restores_source_links_and_labels_refusals() {
    let html = r##"<p>Lire <a href="#fin"><i>ici</i></a>.</p><p id="fin"><strong>Texte protégé</strong><code>A</code></p><p>Un <b>chat</b>.</p>"##;
    let (saved, count) = render(
        html,
        "Test",
        "fr",
        |s| {
            Ok(Some(if s.contains("Lire") {
                s.replace("Lire", "Read").replace("ici", "here")
            } else {
                "A cat.".into()
            }))
        },
        |_, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!(count, 2);
    let doc = parse_html_document(saved);
    assert_eq!(
        doc.select_first("a[href='#fin'] i")
            .unwrap()
            .text_contents(),
        "here"
    );
    assert_eq!(
        doc.select_first("#fin strong").unwrap().text_contents(),
        "Texte protégé"
    );
    assert_eq!(
        doc.select_first("p[lang=fr] b").unwrap().text_contents(),
        "chat"
    );
    assert_eq!(
        doc.select("[data-papercut-translation-review=label]")
            .unwrap()
            .count(),
        2
    );
    assert!(render(
        html,
        "Test",
        "fr",
        |_| Err("device lost".into()),
        |_, _, _| Ok(())
    )
    .is_err());
}

#[test]
fn checkpoint_round_trip_preserves_block_attributes_and_children() {
    for (selector, html) in [
        ("td", "<table><tr><td data-papercut-formatting-review='true'><em>Moon</em></td></tr></table>"),
        ("blockquote", "<blockquote data-papercut-formatting-review='true'><a href='#note'>Moon</a></blockquote>"),
        ("body", "<body lang='en'><p><a href='#note'>Moon</a></p></body>"),
    ] {
        let doc = parse_html_document(html);
        let source = doc.select_first(selector).unwrap();
        let target_doc = parse_html_document(html.replace("Moon", "Lune"));
        let target = target_doc.select_first(selector).unwrap();
        restore_checkpoint_block(target.as_node(), &source.as_node().to_string()).unwrap();
        assert_eq!(target.as_node().to_string(), source.as_node().to_string());
    }
}

/// Exit the child without unwinding. A second process must recover from the on-disk
/// journal alone, including emphasis, link destinations and a refused passage.
#[test]
fn resumes_after_process_exit_without_regenerating_finished_passages() {
    const CHILD: &str = "PAPERCUT_TEST_INTERRUPTED_TRANSLATION_DB";
    let dir = tempfile::tempdir().unwrap();
    let child_path = std::env::var_os(CHILD);
    let path = child_path
        .clone()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| dir.path().join("library.db"));
    let request: TranslationStartRequest = serde_json::from_value(serde_json::json!({
        "documentUrl":"/uploads/test.html","sourceLanguage":"fr","targetLanguage":"en","qualityMode":"balanced","modelId":"test"
    })).unwrap();
    if child_path.is_none() {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE uploaded_documents(url TEXT PRIMARY KEY); INSERT INTO uploaded_documents VALUES ('/uploads/test.html');").unwrap();
        drop(db);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("resumes_after_process_exit_without_regenerating_finished_passages")
            .env(CHILD, &path)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(72));
    }
    let cp = Checkpoint::open_db(
        rusqlite::Connection::open(path).unwrap(),
        &request,
        "Test",
        "fingerprint",
        child_path.is_none(),
    )
    .unwrap();
    let mut calls = 0;
    let (html, counts) = super::render(Some(&cp),
        "<p>La <a href='#note'><em>lune</em></a>.</p><p><em>Refus.</em></p><p id='note'>Note finale.</p>", "Test", "fr",
        || false, |input| {
            calls += 1;
            if child_path.is_none() {assert!(input.contains("finale"), "previously finalized block reached inference");}
            Ok(Ok(if input.contains("Refus") {"bad draft".into()} else {input.replace("La ", "The ").replace("lune","moon").replace("Note finale","Final note")}))
        }, |_| unreachable!(), |_,_,_,_| Ok(None),
        |done,_,_,_| {if child_path.is_some() && done==2 {std::process::exit(72)} Ok(())},
    ).unwrap();
    assert_eq!(calls, 1);
    assert_eq!((counts.translated, counts.retained), (2, 1));
    let saved = parse_html_document(html);
    assert_eq!(
        saved
            .select_first("a[href='#note'] em")
            .unwrap()
            .text_contents(),
        "moon"
    );
    assert!(saved
        .select_first("[data-papercut-translation-review='original'] em")
        .unwrap()
        .text_contents()
        .contains("Refus"));
    assert_eq!(
        saved.select_first("#note").unwrap().text_contents(),
        "Final note."
    );
}

#[test]
fn fresh_job_keeps_paragraph_destinations_at_their_source_edges() {
    for (lang, source) in [("es", "La casa azul"), ("fr", "La maison bleue")] {
        let raw = format!("<p><a id='front'></a>{source}<a id='end'></a></p>");
        let (html, retained) = render(
            &raw,
            "Guide",
            lang,
            |input| {
                assert!(!input.contains("id="));
                Ok(Some("The blue house".into()))
            },
            |_, _, _| Ok(()),
        )
        .unwrap();
        assert_eq!(retained, 0);
        let doc = parse_html_document(html);
        let p = doc.select_first("p").unwrap();
        assert_eq!(p.text_contents(), "The blue house");
        assert_eq!(
            p.as_node().first_child().unwrap(),
            doc.select_first("#front").unwrap().as_node().clone()
        );
        assert_eq!(
            p.as_node().last_child().unwrap(),
            doc.select_first("#end").unwrap().as_node().clone()
        );
    }
}

#[test]
fn resumed_work_keeps_old_paragraph_ordinals_when_new_cells_are_interleaved() {
    let doc =
        parse_html_document("<p>Intro</p><table><tr><td>A</td><td>B</td></tr></table><p>End</p>");
    let expanded = || {
        doc.select("p,td")
            .unwrap()
            .map(|n| n.as_node().clone())
            .collect()
    };
    let old = resume_blocks(&doc, expanded(), 2).unwrap();
    assert_eq!(old[1].text_contents(), "End");
    for count in [0, 4] {
        let current = resume_blocks(&doc, expanded(), count).unwrap();
        assert_eq!(current.len(), 4);
        assert_eq!(current[1].text_contents(), "A");
    }
    assert!(resume_blocks(&doc, expanded(), 3).is_err());
}
