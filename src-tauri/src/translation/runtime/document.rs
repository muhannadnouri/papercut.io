//! Translate against a separate planning DOM so a refusal always retains the exact reader markup.
use super::checkpoint::Checkpoint;
use super::*;
use crate::document_uploads::reader_block_nodes;
use crate::translation::{
    html::parse_html_document,
    inference::{PassageDraft, Session},
    models::catalog::{TranslationModelManifest, SMALL_ID},
    passage_markup::{self, recovery, Footnotes, ParagraphPlan},
    storage,
    types::LiveDraftBlock,
};
use kuchikiki::NodeRef;
use sha2::{Digest, Sha256};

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
    storage::require_original_document(app, &request.document_url)?;
    let id = request
        .job_id
        .as_deref()
        .expect("admitted translation job ID");
    let _model = state.claim_model_read(manifest.directory_name)?;
    let check_cancelled = || {
        if is_cancelled(&state.cancelled_jobs, id)? {
            Err("Translation cancelled".into())
        } else {
            Ok(())
        }
    };
    check_cancelled()?;
    let live = state.start_live_draft(id)?;
    let source = crate::translation::source::load_reader_snapshot(app, &request.document_url)?;
    let retry = storage::load_retry(app, &request, &source)?;
    if retry.is_none() {
        storage::require_new_draft(
            &storage::open_translation_db(app)?,
            &request.settings_id(&source.document_id),
        )?;
    }
    // Source and prior saved draft together define the ordinal space used during replay.
    let mut digest = Sha256::new();
    for input in [
        source.view_html.as_bytes(),
        retry.as_ref().map_or(&[][..], |s| s.html.as_bytes()),
        manifest.files[0].sha256.as_bytes(),
    ] {
        digest.update((input.len() as u64).to_le_bytes());
        digest.update(input);
    }
    // Retry checkpoints number only matched passages. An older matcher may have
    // skipped an earlier passage, shifting every later checkpoint by one.
    if retry.is_some() {
        digest.update(b"saved-retry-dom-v10");
    }
    let fingerprint = format!("v1:{:x}", digest.finalize());
    let checkpoint = Checkpoint::open(app, &request, &source.title, &fingerprint, request.resume)?;
    let run = || {
        let dir = resolve_translation_model_dir(app, manifest)?;
        let started = Instant::now();
        let live_count = std::cell::Cell::new(0);
        let last_progress = std::cell::Cell::new((0, 0, Coverage::default()));
        let report = |status: &str,
                      done: usize,
                      total: usize,
                      device: Option<&str>,
                      coverage: Coverage,
                      batch: Vec<LiveDraftBlock>,
                      review| {
            check_cancelled()?;
            last_progress.set((done, total, coverage));
            if !batch.is_empty() {
                live_count.set(live.append(batch)?);
            }
            emit_translation_progress(
                app,
                TranslationJobProgress {
                    review,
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
        report(
            "loading-model",
            0,
            0,
            None,
            Coverage::default(),
            Vec::new(),
            None,
        )?;
        manifest.verify_files(&dir)?;
        check_cancelled()?;
        let mut model = Session::load(
            &dir.join(manifest.files[0].path),
            request.hardware_acceleration,
        )?;
        model.small_prompt = manifest.model_id == SMALL_ID;
        let title = format!("{} (English draft)", source.title);
        let generate = |input: &str| {
            check_cancelled()?;
            model.generate(&request.source_language, input, || check_cancelled())
        };
        let progress = |done, total, counts, passage| {
            report(
                "translating",
                done,
                total,
                Some(&model.device),
                counts,
                passage,
                None,
            )
        };
        let notes = Footnotes::from_reader(&parse_html_document(&source.view_html));
        let mut decide = |source: &NodeRef, candidate: &NodeRef| {
            let (review_id, reply) = state.request_review(id)?;
            let review = crate::translation::types::PassageReview {
                id: review_id,
                original: live_draft::finalized(
                    source,
                    None,
                    String::new(),
                    &request.source_language,
                    None,
                ),
                english: live_draft::finalized(candidate, None, String::new(), "en", None),
            };
            let (done, total, counts) = last_progress.get();
            loop {
                // Republish while waiting so a remounted listener can recover the pending choice.
                report(
                    "awaiting-review",
                    done,
                    total,
                    Some(&model.device),
                    counts,
                    Vec::new(),
                    Some(review.clone()),
                )?;
                match reply.recv_timeout(std::time::Duration::from_secs(2)) {
                    Ok(answer) => {
                        check_cancelled()?;
                        return Ok(answer);
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(_) => return Err("Translation cancelled".into()),
                }
            }
        };
        let (html, coverage) = match &retry {
            Some(snapshot) => saved_retry::render(
                Some(&checkpoint),
                &source.view_html,
                snapshot,
                &request.source_language,
                |input| model.prompt_fits(input),
                generate,
                if request.model_id == crate::translation::models::catalog::HY_MT3_ID {
                    Some(&mut decide)
                } else {
                    None
                },
                progress,
            )?,
            None => render(
                Some(&checkpoint),
                &source.view_html,
                &title,
                &request.source_language,
                || request.two_passages && model.supports_two_passages,
                generate,
                |inputs| {
                    check_cancelled()?;
                    model.generate_pair(&request.source_language, inputs, || check_cancelled())
                },
                |target, done, total, counts| {
                    let mut announced = false;
                    recovery::recover_with_notes(
                        &notes,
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
                                    None,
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
        check_cancelled()?;
        if retry.is_none() && coverage.translated == 0 {
            checkpoint.finish()?;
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
    };
    let result = run();
    if state.close_cancellation(id) {
        checkpoint.finish()?;
        if result.is_err() {
            return Err("Translation cancelled".into());
        }
    }
    result
}

#[derive(Clone, Copy, Default, Debug)]
struct Coverage {
    pre_kept_fragments: usize,
    translated: usize,
    retained: usize,
}

/// Adding cells interleaves new ordinals with older paragraphs. A started job
/// keeps its original paragraph list, including the passages still to generate.
/// This fallback applies only to additions; reordered plans need a new fingerprint.
fn resume_blocks(
    document: &NodeRef,
    planned: Vec<NodeRef>,
    total: usize,
) -> Result<Vec<NodeRef>, String> {
    if total == 0 || planned.len() == total {
        return Ok(planned);
    }
    let legacy = reader_block_nodes(document);
    if legacy.len() == total && planned.len() > total {
        return Ok(legacy);
    }
    Err("Saved translation progress does not match the document’s passage count.".into())
}

/// Pair blocks by reader order before planning can change their markup. Count each retained
/// block and each visible text node outside those blocks for the saved document summary.
fn render(
    checkpoint: Option<&Checkpoint>,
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
    let notes = Footnotes::from_reader(&planning);
    let total = checkpoint.map_or(0, |cp| cp.resumed_total);
    let blocks = resume_blocks(&planning, reader_block_nodes(&planning), total)?;
    let targets = resume_blocks(&saved, reader_block_nodes(&saved), total)?;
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
            let plan = passage_markup::source_emphasis(&block)
                .and_then(|e| passage_markup::plan_block_with_emphasis(&block, None, e, &notes))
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
        .enumerate()
        .peekable();
    let mut done = 0;
    let mut finish =
        |target: NodeRef, result: Result<(), &'static str>, cached: Option<checkpoint::Record>| {
            let replay = cached.is_some();
            // Publish one result per reader block. Recovery stages groups off the DOM,
            // so a late refusal or cancellation cannot expose a partial paragraph.
            let reason = if let Some(record) = cached {
                if record.reason.is_none() {
                    restore_checkpoint_block(&target, &record.html)?;
                }
                record.reason
            } else {
                let result = match result {
                    Err(reason) if crate::translation::retry_plan::retryable_reason(reason) => {
                        recover(&target, done, total, counts)?.unwrap_or(Err(reason))
                    }
                    other => other,
                };
                result
                    .err()
                    .map(|reason| {
                        if reason.starts_with("format-") {
                            "formatting"
                        } else {
                            reason
                        }
                    })
                    .map(str::to_owned)
            };
            if let Some(reason) = reason.as_deref() {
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
            if !replay {
                if let Some(checkpoint) = checkpoint {
                    let html = if reason.is_none() {
                        target.to_string()
                    } else {
                        String::new()
                    };
                    checkpoint.put(done, &html, reason.as_deref(), total)?;
                }
            }
            let passage = live_draft::finalized(
                &target,
                Some(done),
                paths.next().expect("one path per block"),
                if reason.is_some() { language } else { "en" },
                reason.as_deref(),
            );
            done += 1;
            publish(done, counts, Some(passage))
        };
    while let Some((current, (target, plan))) = passages.next() {
        if let Some(record) = checkpoint.map(|c| c.get(current)).transpose()?.flatten() {
            finish(target, Ok(()), Some(record))?;
            continue;
        }
        let plan = match plan {
            Ok(plan) => plan,
            Err(reason) => {
                finish(target, Err(reason), None)?;
                continue;
            }
        };
        if let Some((_, (next_target, Ok(next_plan)))) =
            passages.next_if(|(_, (_, next_plan))| next_plan.is_ok() && use_pair())
        {
            let [first, second] = translate_pair([plan.model_input(), next_plan.model_input()])?;
            let result = restore(&plan, &target, first);
            finish(target, result, None)?;
            let result = restore(&next_plan, &next_target, second);
            finish(next_target, result, None)?;
        } else {
            let output = translate(plan.model_input())?;
            let result = restore(&plan, &target, output);
            finish(target, result, None)?;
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

/// Parse in the original parent context so table cells and list items survive a restart.
fn restore_checkpoint_block(target: &NodeRef, html: &str) -> Result<(), String> {
    use kuchikiki::traits::TendrilSink;
    let invalid = "Saved translation progress does not match this passage.";
    let el = target.as_element().ok_or(invalid)?;
    let saved = if el.name.local.as_ref() == "body" {
        parse_html_document(html)
            .select_first("body")
            .map_err(|_| invalid)?
            .as_node()
            .clone()
    } else {
        let parent = target.parent().ok_or(invalid)?;
        let name = parent.as_element().ok_or(invalid)?.name.clone();
        let fragment = kuchikiki::parse_fragment(name, vec![])
            .one(html)
            .document_node;
        fragment
            .select_first("html")
            .map_err(|_| invalid)?
            .as_node()
            .first_child()
            .ok_or(invalid)?
    };
    let from = saved.as_element().ok_or(invalid)?;
    if from.name != el.name {
        return Err(invalid.into());
    }
    *el.attributes.borrow_mut() = from.attributes.borrow().clone();
    for child in target.children() {
        child.detach();
    }
    for child in saved.children() {
        target.append(child);
    }
    Ok(())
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
#[path = "../tests/document_render.rs"]
mod tests;

#[cfg(all(test, not(mobile), feature = "native-translation-llama"))]
#[path = "../tests/acceptance/reader_coverage.rs"]
mod reader_coverage;
