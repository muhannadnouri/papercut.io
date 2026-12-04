//! Recover only labeled originals whose position and markup match the verified source.
use super::*;
use crate::translation::storage::{retryable_originals, RetrySnapshot};

pub(super) fn render(
    source_html: &str,
    snapshot: &RetrySnapshot,
    language: &str,
    mut translate: impl FnMut(&str) -> Result<PassageDraft, String>,
    progress: impl FnMut(usize, usize, Coverage, Option<LatestPassage>) -> Result<(), String>,
) -> Result<(String, Coverage), String> {
    repair(
        source_html,
        &snapshot.html,
        language,
        Coverage {
            translated: snapshot.translated,
            retained: snapshot.retained,
        },
        |source| recovery::retry_sentences(source, language, &mut translate),
        progress,
    )
}

fn repair(
    source_html: &str,
    saved_html: &str,
    language: &str,
    mut coverage: Coverage,
    mut recover: impl FnMut(&NodeRef) -> Result<Option<Result<(), &'static str>>, String>,
    mut progress: impl FnMut(usize, usize, Coverage, Option<LatestPassage>) -> Result<(), String>,
) -> Result<(String, Coverage), String> {
    let source = parse_html_document(source_html);
    let saved = parse_html_document(saved_html);
    let original_blocks: HashSet<_> = reader_block_nodes(&source)
        .iter()
        .map(|n| std::rc::Rc::as_ptr(&n.0))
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
    progress(0, total, coverage, None)?;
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
        if original_blocks.contains(&std::rc::Rc::as_ptr(&original.0)) {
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
                let repaired = matches!(recover(&original)?, Some(Ok(())));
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
                let latest = repaired
                    .then(|| latest_passage(if body { &target } else { &original }, "en", None));
                progress(done, total, coverage, latest)?;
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
        progress(total, total, coverage, None)?;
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
                translated: 0,
                retained: 1,
            },
            |node| {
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
                translated: 1,
                retained: 1,
            },
            |node| {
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
                    translated: 1,
                    retained: 1,
                },
                |_| panic!("mismatched source must never reach inference"),
                |_, _, _, _| Ok(()),
            )
            .unwrap();
            assert_eq!((counts.translated, counts.retained), (1, 1));
        }
    }
}
