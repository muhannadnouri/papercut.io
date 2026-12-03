//! Translate against a separate planning DOM so a refusal always retains the exact reader markup.
use super::*;
use crate::document_uploads::reader_block_nodes;
use crate::translation::{
    html::parse_html_document,
    model_store::{TranslationModelManifest, HY_MT3_FILE},
    paragraph_engine::Session,
    paragraph_preview::plan_block,
    storage::persist_rendered,
};
use kuchikiki::NodeRef;

pub(super) fn start<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    state: &TranslationState,
    request: TranslationStartRequest,
    manifest: TranslationModelManifest,
) -> Result<TranslationStartResponse, String> {
    let key = build_translation_cache_key(&request);
    let id = request
        .job_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .unwrap_or(&key);
    let job = lifecycle::Job::new(state, &key, id, manifest.directory_name)?;
    let source = crate::translation::source::load_reader_snapshot(app, &request.document_url)?;
    let dir = resolve_translation_model_dir(app, manifest)?;
    let started = Instant::now();
    let report = |status: &str, done: usize, total: usize| {
        job.check_cancelled()?;
        emit_translation_progress(
            app,
            TranslationJobProgress {
                job_id: id.into(),
                status: status.into(),
                message: status.into(),
                model_id: request.model_id.clone(),
                elapsed_ms: started.elapsed().as_millis() as u64,
                current_heading: None,
                completed_segments: done,
                total_segments: total,
                cached_segments: 0,
                translated_segments: done,
                reused_segments_in_batch: 0,
                completed_batches: done,
                total_batches: total,
                percent: (100 * done / total.max(1)) as u8,
                preview: String::new(),
            },
        )
    };
    report("loading-model", 0, 0)?;
    manifest.verify_files(&dir)?;
    job.check_cancelled()?;
    let model = Session::load(&dir.join(HY_MT3_FILE.path))?;
    let title = format!("{} (English translation)", source.title);
    let (html, retained) = render(
        &source.view_html,
        &title,
        &request.source_language,
        |input| model.generate(&request.source_language, input),
        |done, total| report("translating", done, total),
    )?;
    let _save = state.claim_save(id)?;
    let stored = persist_rendered(
        app,
        PersistTranslationRequest {
            formatting: FormattingPolicy::Provider,
            source,
            source_language: request.source_language.clone(),
            target_language: request.target_language.clone(),
            model_id: request.model_id.clone(),
            quality_mode: request.quality_mode.clone(),
            repair_mode: request.repair_mode.clone(),
            job_id: id.into(),
            glossary: Vec::new(),
            translated_sections: Vec::new(),
        },
        title,
        html,
        Some(retained),
        || Ok(()),
    )?;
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

fn render(
    html: &str,
    title: &str,
    language: &str,
    mut translate: impl FnMut(&str) -> Result<Option<String>, String>,
    mut progress: impl FnMut(usize, usize) -> Result<(), String>,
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
    for (i, (block, target)) in blocks.into_iter().zip(targets).enumerate() {
        progress(i, total)?;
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
    }
    progress(total, total)?;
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
                |_, _| Ok(()),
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
            |_, _| Ok(()),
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
            |_, _| Ok(())
        )
        .is_err());
    }
}
