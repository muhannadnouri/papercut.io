//! Select saved passages once for the Retry count, checkpoint ordinals and execution.
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use kuchikiki::NodeRef;

use super::{passage_markup::Footnotes, table_cells};
use crate::document_uploads::reader_block_nodes;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::translation) enum RetryScope {
    All,
    Manual,
    TerminalNote,
    PlainTerminal,
    InteriorNote,
    MultipleNotes,
    EdgeAnchors,
    TableCells,
}

pub(super) fn retryable_reason(reason: &str) -> bool {
    matches!(
        reason,
        "input-limit" | "output-limit" | "invalid-draft" | "reference-label" | "formatting"
    )
}

pub(super) struct Passage {
    pub original: NodeRef,
    pub target: NodeRef,
    pub marked: NodeRef,
    pub ordinal: usize,
    pub body: bool,
}

pub(super) struct RetryPlan {
    pub passages: Vec<Passage>,
    pub cells: Vec<table_cells::Cell>,
    pub unmatched_passages: usize,
}

impl RetryPlan {
    pub(super) fn len(&self) -> usize {
        self.passages.len() + self.cells.len()
    }
}

/// Match retained readers to the original before counting them. Cell work follows
/// paragraph work so older checkpoints keep their passage ordinals.
pub(super) fn plan(
    source: &NodeRef,
    saved: &NodeRef,
    language: &str,
    scope: RetryScope,
) -> Result<RetryPlan, String> {
    let label = match language {
        "es" => "[Original Spanish (untranslated)] ",
        "fr" => "[Original French (untranslated)] ",
        _ => return Err("Unsupported translation source language.".into()),
    };
    let notes = Footnotes::from_reader(saved);
    let candidates: HashSet<_> = retryable_originals(saved, &notes)
        .into_iter()
        .filter(|el| scope == RetryScope::All || review_candidate(&notes, el, language, scope))
        .map(|el| Rc::as_ptr(&el.0))
        .collect();
    let original_blocks: HashMap<_, _> = reader_block_nodes(source)
        .iter()
        .enumerate()
        .map(|(ordinal, node)| (Rc::as_ptr(&node.0), ordinal))
        .collect();
    let mut passages = Vec::new();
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
        if let Some(&ordinal) = original_blocks.get(&Rc::as_ptr(&original.0)) {
            // The sanitizer rebuilds the body, so its retained marker lives on a wrapper.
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
            if let Some(marked) = marked {
                if candidates.contains(&Rc::as_ptr(&marked.0))
                    && same_original(&original, &marked, label, body)
                {
                    passages.push(Passage {
                        original,
                        target,
                        marked,
                        ordinal,
                        body,
                    });
                }
            }
            continue;
        }
        // Changed siblings have no reliable correspondence. Accepted block children
        // can differ freely because the planner never descends into readable blocks.
        let left: Vec<_> = original.children().collect();
        let right: Vec<_> = target.children().collect();
        if left.len() == right.len() {
            pending.extend(left.into_iter().zip(right).rev());
        }
    }
    let cells = table_cells::candidates(source, saved, language);
    let unmatched_passages = candidates.len() - passages.len();
    Ok(RetryPlan {
        passages,
        cells,
        unmatched_passages,
    })
}

/// Check whether a retained passage can enter a narrower manual review mode.
fn review_candidate(
    notes: &super::passage_markup::Footnotes,
    el: &kuchikiki::NodeRef,
    language: &str,
    scope: RetryScope,
) -> bool {
    if scope == RetryScope::TableCells {
        return false;
    }
    match el
        .as_element()
        .unwrap()
        .attributes
        .borrow()
        .get("data-papercut-retention-reason")
    {
        // retryable_originals has already verified that these destinations survive.
        Some("protected-destination") => true,
        Some("unsupported-source") => false,
        _ => {
            scope != RetryScope::EdgeAnchors
                && super::passage_markup::recovery::saved_review_candidate(
                    notes, el, language, scope,
                )
        }
    }
}

/// Use the retention reason as an initial filter. Recheck inline markup when
/// Retry would need to recover a previously unsupported link or destination.
fn retryable_originals(
    document: &NodeRef,
    notes: &super::passage_markup::Footnotes,
) -> Vec<NodeRef> {
    document
        .select("[data-papercut-translation-review='original']")
        .expect("static selector")
        .filter(move |el| {
            el.attributes
                .borrow()
                .get("data-papercut-retention-reason")
                .is_some_and(|reason| {
                    retryable_reason(reason)
                        || (reason == "protected-destination"
                            && el.name.local.as_ref() == "p"
                            && el.as_node().select_first("a[id]:not([href])").is_ok()
                            && super::passage_markup::recovery::supported_saved_inline(
                                el.as_node(),
                                notes,
                            ))
                        || (reason == "unsupported-source"
                            && el
                                .as_node()
                                .select_first("s, u a, a[role=doc-backlink]")
                                .is_ok()
                            && super::passage_markup::recovery::supported_saved_inline(
                                el.as_node(),
                                notes,
                            ))
                })
        })
        .map(|el| el.as_node().clone())
        .collect()
}

/// Compare a retained passage with its source after excluding the review label
/// and reader metadata added when the draft was saved.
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
    if (body && !attributes(saved).is_empty()) || (!body && attributes(source) != attributes(saved))
    {
        return false;
    }

    // Compare opening and closing edges so emphasis boundaries and sibling order
    // must match. Parsed attribute maps ignore the order in which HTML lists them.
    use kuchikiki::iter::NodeEdge::{End, Start};
    let mut left = source.traverse();
    let mut right = saved
        .children()
        .skip(1)
        .flat_map(|n| n.traverse_inclusive());
    loop {
        match (left.next(), right.next()) {
            (Some(Start(a)), Some(Start(b))) if a.data() == b.data() => {}
            (Some(End(_)), Some(End(_))) => {}
            (None, None) => return true,
            _ => return false,
        }
    }
}
