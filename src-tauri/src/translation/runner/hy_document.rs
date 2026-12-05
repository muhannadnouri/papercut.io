//! Translate against a separate planning DOM so a refusal always retains the exact reader markup.
use super::*;
use crate::document_uploads::reader_block_nodes;
use crate::translation::{
    html::parse_html_document,
    hy_mt3::{PassageDraft, Session},
    model_store::{TranslationModelManifest, HY_MT3_FILE},
    passage_markup::{plan_block, recovery, ParagraphPlan},
    storage,
    types::LiveDraftBlock,
};
use kuchikiki::NodeRef;

mod live_draft;
mod saved_retry;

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
    let live = state.start_live_draft(id)?;
    let source = crate::translation::source::load_reader_snapshot(app, &request.document_url)?;
    let retry = storage::load_retry(app, &request, &source)?;
    let dir = resolve_translation_model_dir(app, manifest)?;
    let started = Instant::now();
    let live_count = std::cell::Cell::new(0);
    let report = |status: &str,
                  done: usize,
                  total: usize,
                  device: Option<&str>,
                  coverage: Coverage,
                  batch: Vec<LiveDraftBlock>| {
        job.check_cancelled()?;
        if !batch.is_empty() {
            live_count.set(live.append(batch)?);
        }
        emit_translation_progress(
            app,
            TranslationJobProgress {
                job_id: id.into(),
                live_draft_blocks: live_count.get(),
                pre_kept_fragments: coverage.pre_kept_fragments,
                translated_passages: coverage.translated,
                retained_originals: coverage.retained,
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
    report("loading-model", 0, 0, None, Coverage::default(), Vec::new())?;
    manifest.verify_files(&dir)?;
    job.check_cancelled()?;
    let model = Session::load(&dir.join(HY_MT3_FILE.path), request.hardware_acceleration)?;
    let title = format!("{} (English draft)", source.title);
    let generate = |input: &str| {
        job.check_cancelled()?;
        model.generate(&request.source_language, input, || job.check_cancelled())
    };
    let progress = |done, total, counts, passage| {
        report(
            "translating",
            done,
            total,
            Some(&model.device),
            counts,
            passage,
        )
    };
    let (html, coverage) = match &retry {
        Some(snapshot) => saved_retry::render(
            &source.view_html,
            snapshot,
            &request.source_language,
            |input| model.prompt_fits(input),
            generate,
            progress,
        )?,
        None => render(
            &source.view_html,
            &title,
            &request.source_language,
            || request.two_passages && model.supports_two_passages,
            generate,
            |inputs| {
                job.check_cancelled()?;
                model.generate_pair(&request.source_language, inputs, || job.check_cancelled())
            },
            |target, done, total, counts| {
                let mut announced = false;
                recovery::recover_paragraph(
                    target,
                    &request.source_language,
                    false,
                    &|s| model.prompt_fits(s),
                    |input| {
                        if !announced {
                            report(
                                "recovering",
                                done,
                                total,
                                Some(&model.device),
                                counts,
                                Vec::new(),
                            )?;
                            announced = true;
                        }
                        generate(input)
                    },
                )
            },
            progress,
        )?,
    };
    let retained = coverage.retained;
    job.check_cancelled()?;
    if retry.is_none() && coverage.translated == 0 {
        return Err(
            "No passages could be translated. The original document is available in your library."
                .into(),
        );
    }
    let _save = state.claim_save(id)?;
    let (status, message, document_url) = if let Some(previous) = retry
        .as_ref()
        .filter(|previous| retained == previous.retained)
    {
        storage::finish_unchanged(app, &request, &source, previous)?;
        (
            "unchanged",
            "No additional passages could be translated.".to_owned(),
            format!("/uploads/{}.html", request.settings_id(&source.document_id)),
        )
    } else {
        let stored = storage::persist_rendered(
            app,
            &request,
            &source,
            id,
            title,
            html,
            coverage.translated,
            retained,
            retry.as_ref(),
        )?;
        (
            "stored",
            format!(
                "Saved “{}”. Passages kept in the original language: {retained}.",
                stored.title
            ),
            stored.document_url,
        )
    };
    Ok(TranslationStartResponse {
        pre_kept_fragments: coverage.pre_kept_fragments,
        document_url,
        job_id: id.into(),
        status: status.into(),
        message,
        retained_originals: Some(retained),
        translated_passages: coverage.translated,
    })
}

#[derive(Clone, Copy, Default, Debug)]
struct Coverage {
    pre_kept_fragments: usize,
    translated: usize,
    retained: usize,
}

/// Pair blocks by reader order before planning can change their markup. Count each retained
/// block and each visible text node outside those blocks for the saved document summary.
fn render(
    html: &str,
    title: &str,
    language: &str,
    mut use_pair: impl FnMut() -> bool,
    mut translate: impl FnMut(&str) -> Result<PassageDraft, String>,
    mut translate_pair: impl FnMut([&str; 2]) -> Result<[PassageDraft; 2], String>,
    mut recover: impl FnMut(
        &NodeRef,
        usize,
        usize,
        Coverage,
    ) -> Result<Option<Result<(), &'static str>>, String>,
    mut progress: impl FnMut(usize, usize, Coverage, Vec<LiveDraftBlock>) -> Result<(), String>,
) -> Result<(String, Coverage), String> {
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
    let mut counts = Coverage::default();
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
    let mut fragment_nodes = Vec::with_capacity(residual.len());
    for node in residual {
        let span = element("span");
        node.insert_before(span.clone());
        span.append(node);
        mark_original(&span, label, language, "unsupported-source");
        counts.retained += 1;
        fragment_nodes.push(span);
    }
    counts.pre_kept_fragments = counts.retained;
    let all_nodes: Vec<_> = targets.iter().chain(&fragment_nodes).cloned().collect();
    let mut paths = live_draft::reader_paths(&saved, &all_nodes);
    let fragment_paths = paths.split_off(total);
    let mut fragments = fragment_nodes
        .into_iter()
        .zip(fragment_paths)
        .map(|(node, (order, path))| {
            let after = paths.partition_point(|(pos, _)| *pos < order);
            (
                after,
                live_draft::finalized(&node, None, path, language, Some("unsupported-source")),
            )
        })
        .collect::<Vec<_>>()
        .into_iter()
        .peekable();
    let mut paths = paths.into_iter().map(|(_, path)| path);
    // Release residual text only when all earlier numbered blocks are finalized.
    let mut publish = |done, counts, block: Option<LiveDraftBlock>| {
        let mut batch: Vec<_> = block.into_iter().collect();
        while let Some((_, fragment)) = fragments.next_if(|(after, _)| *after == done) {
            batch.push(fragment);
        }
        progress(done, total, counts, batch)
    };
    publish(0, counts, None)?;
    let mut passages = blocks
        .into_iter()
        .zip(targets)
        .map(|(block, target)| {
            let plan = plan_block(&block, None)
                .map_err(|_| "unsupported-source")
                .and_then(|plan| {
                    if plan.keeps_destinations(&target) {
                        Ok(plan.with_source_language(language))
                    } else {
                        Err("protected-destination")
                    }
                });
            (target, plan)
        })
        .peekable();
    let mut done = 0;
    let mut finish = |target: NodeRef, result: Result<(), &'static str>| {
        // Publish one result per reader block. Recovery stages groups off the DOM,
        // so a late refusal or cancellation cannot expose a partial paragraph.
        let result = match result {
            Err(reason) if storage::retryable_reason(reason) => {
                recover(&target, done, total, counts)?.unwrap_or(Err(reason))
            }
            other => other,
        };
        let reason = result.err().map(|reason| {
            if reason.starts_with("format-") {
                "formatting"
            } else {
                reason
            }
        });
        if let Some(reason) = reason {
            mark_original(&target, label, language, reason);
            counts.retained += 1;
        } else {
            target
                .as_element()
                .unwrap()
                .attributes
                .borrow_mut()
                .insert("lang", "en".into());
            counts.translated += 1;
        }
        let passage = live_draft::finalized(
            &target,
            Some(done),
            paths.next().expect("one path per block"),
            if reason.is_some() { language } else { "en" },
            reason,
        );
        done += 1;
        publish(done, counts, Some(passage))
    };
    while let Some((target, plan)) = passages.next() {
        let plan = match plan {
            Ok(plan) => plan,
            Err(reason) => {
                finish(target, Err(reason))?;
                continue;
            }
        };
        if let Some((next_target, Ok(next_plan))) =
            passages.next_if(|(_, next_plan)| next_plan.is_ok() && use_pair())
        {
            let [first, second] = translate_pair([plan.model_input(), next_plan.model_input()])?;
            let result = restore(&plan, &target, first);
            finish(target, result)?;
            let result = restore(&next_plan, &next_target, second);
            finish(next_target, result)?;
        } else {
            let output = translate(plan.model_input())?;
            let result = restore(&plan, &target, output);
            finish(target, result)?;
        }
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
    Ok((saved.to_string(), counts))
}

fn restore(
    plan: &ParagraphPlan,
    target: &NodeRef,
    draft: PassageDraft,
) -> Result<(), &'static str> {
    let output = draft.map_err(recovery::limit_reason)?;
    // The saved reason is also a retry eligibility key for existing libraries.
    // Keep the detailed cause inside the validator and diagnostic replay.
    plan.replace_block(target, &output).map_err(|reason| {
        if reason.starts_with("format-") {
            "formatting"
        } else {
            reason
        }
    })
}

fn element(name: &str) -> NodeRef {
    parse_html_document(format!("<{name}></{name}>"))
        .select_first(name)
        .expect("static tag")
        .as_node()
        .clone()
}
fn mark_original(node: &NodeRef, label: &str, language: &str, reason: &str) {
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
    attrs.insert("data-papercut-retention-reason", reason.into());
    attrs.insert("data-papercut-translation-review", "original".into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translation::hy_mt3::GenerationLimit;
    fn render(
        html: &str,
        title: &str,
        language: &str,
        mut translate: impl FnMut(&str) -> Result<Option<String>, String>,
        mut progress: impl FnMut(usize, usize, Option<LiveDraftBlock>) -> Result<(), String>,
    ) -> Result<(String, usize), String> {
        super::render(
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

    /// Read a sanitized reader snapshot from stdin. Only counts and reason codes leave
    /// the process, so local coverage checks need no fixture, library import, or saved draft.
    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    #[test]
    #[ignore = "requires a local model and reader HTML on stdin"]
    fn replay_reader_coverage() {
        use std::{collections::BTreeMap, io::Read, path::PathBuf};
        let mut source = String::new();
        std::io::stdin().read_to_string(&mut source).unwrap();
        let path = PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap());
        let language = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
        assert!(matches!(language.as_str(), "fr" | "es"));
        let model = Session::load(&path, true).unwrap();
        let mut reasons = BTreeMap::new();
        let (html, counts) = super::render(
            &source,
            "Coverage",
            &language,
            || false,
            |input| model.generate(&language, input, || Ok(())),
            |_| unreachable!(),
            |_, _, _, _| Ok(None),
            |done, total, _, passage| {
                if let Some(reason) = passage.into_iter().next().and_then(|p| p.retention_reason) {
                    *reasons.entry(reason.clone()).or_insert(0_usize) += 1;
                    println!("passage {done}/{total}: {reason}");
                }
                Ok(())
            },
        )
        .unwrap();
        let result = parse_html_document(crate::document_uploads::sanitize_html(&html));
        let original = parse_html_document(&source);
        assert_eq!(
            result
                .select("[data-papercut-retention-reason]")
                .unwrap()
                .count(),
            counts.retained
        );
        fn backlinks(doc: &NodeRef) -> Vec<(String, String, bool)> {
            let ids: HashSet<_> = doc
                .select("[id]")
                .unwrap()
                .filter_map(|n| n.attributes.borrow().get("id").map(str::to_owned))
                .collect();
            doc.select("a[role=doc-backlink]")
                .unwrap()
                .map(|a| {
                    let href = a.attributes.borrow().get("href").unwrap_or("").to_owned();
                    let resolves = href.strip_prefix('#').is_some_and(|id| ids.contains(id));
                    (href, a.text_contents(), resolves)
                })
                .collect()
        }
        let links = backlinks(&result);
        assert!(
            links == backlinks(&original),
            "backlink target, label or destination changed"
        );
        println!(
            "device={} translated={} retained={} backlinks={} resolving={} reasons={reasons:?}",
            model.device,
            counts.translated,
            counts.retained,
            links.len(),
            links.iter().filter(|l| l.2).count()
        );
    }

    /// Measure both routes on the same source and loaded model. If a whole draft
    /// fails, its time plus the split time estimates today's automatic recovery.
    /// Input stays on stdin. Diagnostics expose only timing, counts and verdicts.
    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    #[test]
    #[ignore = "requires local Hy weights and reader HTML on stdin"]
    fn compare_early_split() {
        use std::io::Read;
        let mut input = String::new();
        std::io::stdin().read_to_string(&mut input).unwrap();
        let language = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
        let public = input.trim().is_empty();
        if public {
            input = match language.as_str() {
                "es" => "<p>El lunes Marta dejó una caja junto a la puerta. Su hermana había pedido <strong>tres</strong> mapas para la escuela. Marta entregó <em>solo dos</em> porque el tercero seguía en el archivo.</p>",
                "fr" => "<p>Lundi, Camille a laissé une caisse devant la porte. Sa sœur avait demandé <strong>trois</strong> cartes pour l’école. Camille en a livré <em>deux seulement</em> car la troisième était encore aux archives.</p>",
                _ => panic!("unsupported test language"),
            }.into();
        }
        let model = Session::load(
            std::path::Path::new(&std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
            true,
        )
        .unwrap();
        let doc = parse_html_document(input);
        let blocks = reader_block_nodes(&doc);
        assert!(!blocks.is_empty());
        for (i, block) in blocks.iter().enumerate() {
            let source = block.to_string();
            let target = parse_html_document(&source);
            let target = target.select_first("p").unwrap();
            let plan = plan_block(block, None).unwrap();
            let start = Instant::now();
            let whole = restore(
                &plan,
                target.as_node(),
                model
                    .generate(&language, plan.model_input(), || Ok(()))
                    .unwrap(),
            );
            println!(
                "whole={} words={} result={whole:?} ms={}",
                i + 1,
                block.text_contents().split_whitespace().count(),
                start.elapsed().as_millis()
            );
            if public && whole.is_ok() {
                println!("public_whole={}", target.as_node().to_string());
            }
            // Reparse the source: planning may have normalized the first DOM.
            let fresh = parse_html_document(&source);
            let target = fresh.select_first("p").unwrap();
            let start = Instant::now();
            let mut calls = 0;
            let split = recovery::retry_paragraph(
                target.as_node(),
                &language,
                &|s| model.prompt_fits(s),
                |s| {
                    calls += 1;
                    model.generate(&language, s, || Ok(()))
                },
            )
            .unwrap();
            println!(
                "split={} calls={calls} result={split:?} ms={}",
                i + 1,
                start.elapsed().as_millis()
            );
            if public && split == Some(Ok(())) {
                println!("public_split={}", target.as_node().to_string());
            }
        }
    }

    /// Run only the changed-input strategy against source blocks supplied through stdin.
    /// This isolates recovery coverage without storing reader text or dumping model output.
    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    #[test]
    #[ignore = "requires a local model and reader HTML on stdin"]
    fn replay_sentence_recovery() {
        replay_recovery(false)
    }

    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    #[test]
    #[ignore = "requires a local model and reader HTML on stdin"]
    fn replay_failed_marker_groups() {
        replay_recovery(true)
    }

    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    fn replay_recovery(trial: bool) {
        use std::{io::Read, path::PathBuf};
        let mut html = String::new();
        std::io::stdin().read_to_string(&mut html).unwrap();
        let doc = parse_html_document(html);
        let path = PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap());
        let lang = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
        assert!(matches!(lang.as_str(), "fr" | "es"));
        let model = Session::load(&path, true).unwrap();
        let mut recovered_words = 0;
        let mut total_words = 0;
        let blocks = reader_block_nodes(&doc);
        assert!(!blocks.is_empty());
        for (index, block) in blocks.iter().enumerate() {
            let words = block.text_contents().split_whitespace().count();
            total_words += words;
            let before = block.to_string();
            let mut groups = 0;
            let mut extra_calls = 0;
            let mut extra_time = std::time::Duration::ZERO;
            let mut generate = |input: &str, extra: bool| {
                let started = std::time::Instant::now();
                groups += 1;
                let result = model.generate(&lang, input, || Ok(()));
                if extra {
                    extra_calls += 1;
                    extra_time += started.elapsed();
                }
                result
            };
            let outcome = if trial {
                recovery::trial_marker_recovery(block, &lang, &mut generate)
            } else {
                recovery::retry_sentences(block, &lang, |input| generate(input, false))
            }
            .unwrap();
            if outcome == Some(Ok(())) {
                recovered_words += words;
            } else {
                assert!(before == block.to_string(), "a refused block changed");
            }
            println!("block={} calls={groups} sentence_calls={extra_calls} sentence_time={extra_time:.2?} result={outcome:?}", index + 1);
        }
        println!(
            "device={} recovered_source_words={recovered_words}/{total_words}",
            model.device
        );
    }

    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    mod review_trial;

    /// Force a missing marker in one group so this control measures which English
    /// words Hy emphasizes when translating its two sentences independently.
    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    #[test]
    #[ignore = "requires local model weights"]
    fn check_model_sentence_emphasis() {
        let path = std::path::PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap());
        let model = Session::load(&path, true).unwrap();
        let doc = parse_html_document("<p>Le jardin est ouvert. La porte est fermée. Les <em>pommes</em> sont rouges. Les <strong>oranges</strong> sont sucrées.</p>");
        let p = doc.select_first("p").unwrap();
        let mut extra = 0;
        let result = recovery::trial_marker_recovery(p.as_node(), "fr", |input, sentence| {
            if !sentence && input.contains("pommes") {
                return Ok(Ok("The apples are red. The oranges are sweet.".into()));
            }
            extra += usize::from(sentence);
            model.generate("fr", input, || Ok(()))
        })
        .unwrap();
        assert_eq!(result, Some(Ok(())));
        assert_eq!(extra, 2);
        for (tag, expected) in [("em", "apples"), ("strong", "oranges")] {
            let el = p.as_node().select_first(tag).unwrap();
            assert_eq!(el.text_contents().to_lowercase(), expected);
        }
        println!("Synthetic reader: {}", p.as_node());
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
            "<p><em>Première phrase.</em> Deuxième phrase.</p><p>Accepté.</p><p><code>IV</code></p>",
            "Test", "fr", || true,
            |_| unreachable!(),
            |[_, second]| Ok([Err(GenerationLimit::OutputTokenLimit), Ok(second.replace("Accepté", "Accepted"))]),
            |target, done, total, counts| {
                attempts += 1;
                assert_eq!((done, total, counts.translated), (0, 3, 0));
                recovery::recover_paragraph(target, "fr", false, &|_| Ok(true), |input| {
                    Ok(Ok(input.replace("Première phrase", "First sentence").replace("Deuxième phrase", "Second sentence")))
                })
            },
            |_, _, _, event| { if let Some(p) = event.first() {latest.push(p.retained);} Ok(()) },
        ).unwrap();
        assert_eq!((attempts, counts.translated, counts.retained), (1, 2, 1));
        assert_eq!(latest, [false, false, true]);
        assert!(saved.contains("<em>First sentence.</em>"));
    }

    #[test]
    fn cancellation_in_automatic_recovery_returns_no_rendered_document() {
        let result = super::render(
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
    fn formatting_review_publishes_only_complete_paragraphs() {
        let source = "<p id='station'><em>Une porte reste ouverte. Une note<a id='ref' href='#fn' role='doc-noteref'><sup>1</sup></a> reste.</em></p>";
        for disposition in ["accept", "changed note", "cancel"] {
            let mut calls = 0;
            let result = super::render(
                source,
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
            let p = doc.select_first("body > p#station").unwrap();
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
        let live = state.start_live_draft("one").unwrap();
        let source = "<body>Avant<h2>Titre</h2><table><tr><td><small><a href='#n'><sup><code>Note</code></sup></a></small></td></tr></table><p>Après</p>Fin</body>";
        let mut sizes = Vec::new();
        let (_, counts) = super::render(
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
}
