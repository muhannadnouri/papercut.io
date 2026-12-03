//! Translate against a separate planning DOM so a refusal always retains the exact reader markup.
use super::*;
use crate::document_uploads::reader_block_nodes;
use crate::translation::{
    html::parse_html_document,
    hy_mt3::Session,
    model_store::{TranslationModelManifest, HY_MT3_FILE},
    passage_markup::plan_block,
    storage::persist_rendered,
    types::{LatestPassage, PassageRun},
};
use kuchikiki::NodeRef;
use unicode_segmentation::UnicodeSegmentation;

/// Hold the model for the whole document, with cancellation allowed until the save
/// claim. A declined passage retains its source markup; an inference error aborts the job.
pub(super) fn start<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    state: &TranslationState,
    request: TranslationStartRequest,
    manifest: TranslationModelManifest,
) -> Result<TranslationStartResponse, String> {
    let key = request.settings_id(&request.document_url);
    let id = request
        .job_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .unwrap_or(&key);
    let job = lifecycle::Job::new(state, &key, id, manifest.directory_name)?;
    let source = crate::translation::source::load_reader_snapshot(app, &request.document_url)?;
    let dir = resolve_translation_model_dir(app, manifest)?;
    let started = Instant::now();
    let report = |status: &str, done: usize, total: usize, device: Option<&str>, latest_passage| {
        job.check_cancelled()?;
        emit_translation_progress(
            app,
            TranslationJobProgress {
                job_id: id.into(),
                latest_passage,
                status: status.into(),
                message: status.into(),
                device: device.map(str::to_owned),
                model_id: request.model_id.clone(),
                elapsed_ms: started.elapsed().as_millis() as u64,
                completed_segments: done,
                total_segments: total,
                percent: (100 * done / total.max(1)) as u8,
            },
        )
    };
    report("loading-model", 0, 0, None, None)?;
    manifest.verify_files(&dir)?;
    job.check_cancelled()?;
    let model = Session::load(&dir.join(HY_MT3_FILE.path))?;
    let title = format!("{} (English translation)", source.title);
    let (html, retained) = render(
        &source.view_html,
        &title,
        &request.source_language,
        |input| model.generate(&request.source_language, input, || job.check_cancelled()),
        |done, total, passage| report("translating", done, total, Some(&model.device), passage),
    )?;
    let _save = state.claim_save(id)?;
    let stored = persist_rendered(app, &request, &source, id, title, html, retained)?;
    Ok(TranslationStartResponse {
        job_id: id.into(),
        status: "stored".into(),
        message: format!(
            "Saved “{}”. Passages kept in the original language: {retained}.",
            stored.title
        ),
        retained_originals: Some(retained),
    })
}

/// Pair blocks by reader order before planning can change their markup. Count each retained
/// block and each visible text node outside those blocks for the saved document summary.
fn render(
    html: &str,
    title: &str,
    language: &str,
    mut translate: impl FnMut(&str) -> Result<Option<String>, String>,
    mut progress: impl FnMut(usize, usize, Option<LatestPassage>) -> Result<(), String>,
) -> Result<(String, usize), String> {
    let planning = parse_html_document(html);
    let saved = parse_html_document(html);
    let blocks = reader_block_nodes(&planning);
    let targets = reader_block_nodes(&saved);
    if blocks.len() != targets.len() || blocks.is_empty() {
        return Err("No matching reader passages to translate".into());
    }
    let total = blocks.len();
    let label = if language == "es" {
        "Original Spanish (untranslated)"
    } else {
        "Original French (untranslated)"
    };
    let mut retained = 0;
    // Reader indexing may omit standalone text in containers, tables or captions.
    // Keep those ranges visible and identified as well.
    let body = saved
        .select_first("body")
        .map_err(|_| "Missing reader body")?;
    let covered: HashSet<_> = targets
        .iter()
        .map(|node| std::rc::Rc::as_ptr(&node.0))
        .collect();
    let residual: Vec<_> = body
        .as_node()
        .descendants()
        .filter(|n| {
            n.as_text()
                .is_some_and(|text| !text.borrow().trim().is_empty())
                && !n
                    .ancestors()
                    .any(|p| covered.contains(&std::rc::Rc::as_ptr(&p.0)))
        })
        .collect();
    for node in residual {
        let span = element("span");
        node.insert_before(span.clone());
        span.append(node);
        mark_original(&span, label, language);
        retained += 1;
    }
    progress(0, total, None)?;
    for (i, (block, target)) in blocks.into_iter().zip(targets).enumerate() {
        let mut accepted = false;
        if let Ok(plan) = plan_block(&block, None) {
            if plan.keeps_destinations(&target) {
                if let Some(output) = translate(plan.model_input())? {
                    accepted = plan.replace_block(&target, &output).is_ok();
                }
            }
        }
        if accepted {
            target
                .as_element()
                .unwrap()
                .attributes
                .borrow_mut()
                .insert("lang", "en".into());
        } else {
            mark_original(&target, label, language);
            retained += 1;
        }
        let passage = latest_passage(&target, if accepted { "en" } else { language }, !accepted);
        progress(i + 1, total, Some(passage))?;
    }
    if let Ok(el) = saved.select_first("html") {
        el.attributes.borrow_mut().insert("lang", "en".into());
    }
    if let Ok(el) = saved.select_first("title") {
        for child in el.as_node().children() {
            child.detach();
        }
        el.as_node().append(NodeRef::new_text(title));
    }
    Ok((saved.to_string(), retained))
}

/// Extract only reader text and emphasis. Retained passages already carry a separate
/// status flag, so omit the review label that was added for the saved document.
fn latest_passage(block: &NodeRef, language: &str, retained: bool) -> LatestPassage {
    const MAX_RUNS: usize = 64;
    let mut remaining_bytes = 1024;
    let mut runs: Vec<PassageRun> = Vec::new();
    'nodes: for node in block.descendants() {
        let text = node.as_text().map(|text| text.borrow());
        let content = match &text {
            Some(text) => text.as_str(),
            None if node
                .as_element()
                .is_some_and(|el| el.name.local.as_ref() == "br") =>
            {
                "\n"
            }
            None => continue,
        };
        let mut bold = false;
        let mut italic = false;
        for ancestor in node.ancestors().filter_map(|node| node.into_element_ref()) {
            if ancestor
                .attributes
                .borrow()
                .get("data-papercut-translation-review")
                == Some("label")
            {
                continue 'nodes;
            }
            match ancestor.name.local.as_ref() {
                "b" | "strong" => bold = true,
                "i" | "em" => italic = true,
                _ => {}
            }
        }
        for grapheme in content.graphemes(true) {
            let new_style = runs
                .last()
                .is_none_or(|run| run.bold != bold || run.italic != italic);
            if remaining_bytes < grapheme.len() || (new_style && runs.len() == MAX_RUNS) {
                if let Some(last) = runs.last_mut() {
                    last.text.push('…');
                } else {
                    runs.push(PassageRun {
                        text: "…".into(),
                        bold,
                        italic,
                    });
                }
                break 'nodes;
            }
            if new_style {
                runs.push(PassageRun {
                    text: String::new(),
                    bold,
                    italic,
                });
            }
            runs.last_mut().unwrap().text.push_str(grapheme);
            remaining_bytes -= grapheme.len();
        }
    }
    LatestPassage {
        language: language.into(),
        retained,
        runs,
    }
}

fn element(name: &str) -> NodeRef {
    parse_html_document(format!("<{name}></{name}>"))
        .select_first(name)
        .expect("static tag")
        .as_node()
        .clone()
}
fn mark_original(node: &NodeRef, label: &str, language: &str) {
    // The sanitizer rebuilds <body>, so mark a child when the importer used
    // the body itself as its only readable block.
    let wrapper;
    let node = if node
        .as_element()
        .is_some_and(|e| e.name.local.as_ref() == "body")
    {
        wrapper = element("div");
        for child in node.children() {
            wrapper.append(child);
        }
        node.append(wrapper.clone());
        &wrapper
    } else {
        node
    };
    let marker = element("span");
    marker
        .as_element()
        .unwrap()
        .attributes
        .borrow_mut()
        .insert("data-papercut-translation-review", "label".into());
    marker.append(NodeRef::new_text(format!("[{label}] ")));
    node.prepend(marker);
    let mut attrs = node.as_element().unwrap().attributes.borrow_mut();
    attrs.insert("lang", language.into());
    attrs.insert("data-papercut-translation-review", "original".into());
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn bounded_preview_keeps_graphemes_whole() {
        let prefix = "a".repeat(1023);
        let doc = parse_html_document(format!("<p>{prefix}👩‍🚀</p>"));
        let preview = latest_passage(doc.select_first("p").unwrap().as_node(), "fr", true);
        assert_eq!(preview.runs[0].text, format!("{prefix}…"));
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
}
