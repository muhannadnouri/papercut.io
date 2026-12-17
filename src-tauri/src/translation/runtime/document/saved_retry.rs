//! Recover only labeled originals whose position and markup match the verified source.
use super::*;
use crate::translation::{
    retry_plan::{self, RetryScope},
    storage::RetrySnapshot,
};

pub(super) fn render(
    checkpoint: Option<&Checkpoint>,
    source_html: &str,
    snapshot: &RetrySnapshot,
    language: &str,
    fits: impl Fn(&str) -> Result<bool, String>,
    mut translate: impl FnMut(&str) -> Result<PassageDraft, String>,
    mut review: Option<&mut dyn FnMut(&NodeRef, &NodeRef) -> Result<bool, String>>,
    progress: impl FnMut(usize, usize, Coverage, Vec<LiveDraftBlock>) -> Result<(), String>,
) -> Result<(String, Coverage), String> {
    let notes = Footnotes::from_reader(&parse_html_document(source_html));
    repair(
        snapshot.scope,
        checkpoint,
        source_html,
        &snapshot.html,
        language,
        Coverage {
            pre_kept_fragments: 0,
            translated: snapshot.translated,
            retained: snapshot.retained,
        },
        |source, reason| {
            if reason == "table-cell" {
                let english = element("p");
                for child in source.children() {
                    english.append(recovery::copy_tree(&child));
                }
                let result =
                    recovery::first_supported_attempt(&notes, &english, language, &mut translate)?;
                if matches!(result, Some(Ok(()))) {
                    let original = element("p");
                    original
                        .as_element()
                        .unwrap()
                        .attributes
                        .borrow_mut()
                        .insert("lang", language.into());
                    english
                        .as_element()
                        .unwrap()
                        .attributes
                        .borrow_mut()
                        .insert("lang", "en".into());
                    for child in source.children() {
                        original.append(child);
                    }
                    // Compare inline markup too: identical words may carry different emphasis or links.
                    if !original
                        .children()
                        .map(|n| n.to_string())
                        .eq(english.children().map(|n| n.to_string()))
                    {
                        source.append(original);
                    }
                    source.append(english);
                }
                return Ok(result);
            }
            if reason == "protected-destination" {
                return recovery::first_supported_attempt(&notes, source, language, &mut translate);
            }
            if reason != "unsupported-source" {
                if let Some(decide) = review.as_deref_mut() {
                    let result = recovery::review_original(
                        &notes,
                        source,
                        language,
                        snapshot.scope,
                        &fits,
                        &mut translate,
                        decide,
                    )?;
                    if result.is_some() {
                        return Ok(result);
                    }
                }
            }
            if snapshot.scope != RetryScope::All {
                return Ok(None);
            }
            if reason == "unsupported-source" {
                let result =
                    recovery::first_supported_attempt(&notes, source, language, &mut translate)?;
                match result {
                    Some(Err(reason))
                        if crate::translation::retry_plan::retryable_reason(reason)
                            || reason.starts_with("format-") => {}
                    other => return Ok(other),
                }
            }
            let invalid_draft = reason == "invalid-draft";
            recovery::recover_with_notes(
                &notes,
                source,
                language,
                invalid_draft,
                &fits,
                &mut translate,
            )
        },
        progress,
    )
}

fn repair(
    scope: RetryScope,
    checkpoint: Option<&Checkpoint>,
    source_html: &str,
    saved_html: &str,
    language: &str,
    mut coverage: Coverage,
    mut recover: impl FnMut(&NodeRef, &str) -> Result<Option<Result<(), &'static str>>, String>,
    mut progress: impl FnMut(usize, usize, Coverage, Vec<LiveDraftBlock>) -> Result<(), String>,
) -> Result<(String, Coverage), String> {
    let source = parse_html_document(source_html);
    let saved = parse_html_document(saved_html);
    let blocks = reader_block_nodes(&source);
    let paths = live_draft::reader_paths(&source, &blocks);
    coverage.pre_kept_fragments = saved.select("span[data-papercut-translation-review='original'][data-papercut-retention-reason='unsupported-source']")
        .expect("static selector").count();
    let retry_plan::RetryPlan {
        passages,
        cells,
        unmatched_passages,
    } = retry_plan::plan(&source, &saved, language, scope)?;
    let total = passages.len() + cells.len();
    if passages.len() + cells.iter().map(|c| c.fragments).sum::<usize>() > coverage.retained {
        return Err("Saved original count does not match the translation.".into());
    }
    if let Some(cp) = checkpoint {
        // Old totals included unmatched markers or excluded cells. The old runner already
        // skipped unmatched markers, and cell ordinals start after all verified paragraphs.
        if cp.resumed_total != 0
            && cp.resumed_total != total
            && (cp.resumed_total == total + unmatched_passages
                || cp.resumed_total == passages.len())
        {
            cp.reconcile_retry_total(total)?;
        }
    }
    let cell_paths = if cells.is_empty() {
        Vec::new()
    } else {
        live_draft::reader_paths(
            &source,
            &cells.iter().map(|c| c.source.clone()).collect::<Vec<_>>(),
        )
    };
    progress(0, total, coverage, Vec::new())?;
    let mut done = 0;
    for retry_plan::Passage {
        original,
        target,
        marked,
        ordinal,
        body,
    } in passages
    {
        let left = original.as_element().unwrap();
        let right = target.as_element().unwrap();
        // The source DOM is disposable and still has its real ancestors for protection checks.
        // The saved DOM is touched only after complete, validated recovery.
        let saved_reason = marked
            .as_element()
            .unwrap()
            .attributes
            .borrow()
            .get("data-papercut-retention-reason")
            .unwrap_or_default()
            .to_owned();
        let cached = checkpoint.map(|c| c.get(done)).transpose()?.flatten();
        let replay = cached.is_some();
        let repaired = if let Some(record) = cached {
            if record.reason.is_none() {
                restore_checkpoint_block(&original, &record.html)?;
                true
            } else {
                false
            }
        } else {
            matches!(recover(&original, &saved_reason)?, Some(Ok(())))
        };
        if !replay {
            if let Some(checkpoint) = checkpoint {
                if repaired {
                    checkpoint.put(done, &original.to_string(), None, total)?;
                } else {
                    checkpoint.put(done, "", Some("original"), total)?;
                }
            }
        }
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
                Some(&saved_reason),
            )
        };
        progress(done, total, coverage, vec![block])?;
    }
    for (cell, (_, path)) in cells.into_iter().zip(cell_paths) {
        let cached = checkpoint.map(|cp| cp.get(done)).transpose()?.flatten();
        let repaired = if let Some(record) = cached {
            if record.reason.is_none() {
                restore_checkpoint_block(&cell.source, &record.html)?;
                true
            } else {
                false
            }
        } else {
            let ok = matches!(recover(&cell.source, "table-cell")?, Some(Ok(())));
            if let Some(cp) = checkpoint {
                if ok {
                    cp.put(done, &cell.source.to_string(), None, total)?;
                } else {
                    cp.put(done, "", Some("original"), total)?;
                }
            }
            ok
        };
        let live = if repaired {
            let english = cell
                .source
                .last_child()
                .ok_or("Missing saved English cell.")?;
            cell.saved.insert_before(cell.source.clone());
            cell.saved.detach();
            coverage.translated += 1;
            coverage.retained -= cell.fragments;
            coverage.pre_kept_fragments -= cell.fragments;
            live_draft::finalized(&english, None, path, "en", None)
        } else {
            live_draft::finalized(
                &cell.saved,
                None,
                path,
                language,
                Some("unsupported-source"),
            )
        };
        done += 1;
        progress(done, total, coverage, vec![live])?;
    }
    Ok((saved.to_string(), coverage))
}

#[cfg(test)]
#[path = "../../tests/saved_retry.rs"]
mod tests;

#[cfg(all(test, not(mobile), feature = "native-translation-llama"))]
#[path = "../../tests/acceptance/saved_retry.rs"]
mod saved_retry_acceptance;
