//! Read-only representations of committed reader blocks. The UI requests complete passages separately from progress events.
use super::*;
use crate::document_uploads::is_reader_href;
use crate::translation::types::{LiveDraftBlock, LiveDraftRun};
use std::collections::HashMap;

/// Compute body-relative paths once in source order. Saved draft section numbers change
/// when the indexer omits retained originals, while the block containers stay in place.
pub(super) fn reader_paths(document: &NodeRef, blocks: &[NodeRef]) -> Vec<(usize, String)> {
    let positions: HashMap<_, _> = blocks
        .iter()
        .enumerate()
        .map(|(i, n)| (std::rc::Rc::as_ptr(&n.0), i))
        .collect();
    let body = document.select_first("body").expect("reader body");
    let mut paths = vec![(0, String::new()); blocks.len()];
    let mut path = String::from(":scope");
    let mut levels = Vec::<(usize, HashMap<String, usize>)>::new();
    for (order, edge) in body.as_node().traverse_inclusive().enumerate() {
        match edge {
            kuchikiki::iter::NodeEdge::Start(n) if n.as_element().is_some() => {
                let previous = path.len();
                if let Some((_, siblings)) = levels.last_mut() {
                    use std::fmt::Write;
                    let name = n.as_element().unwrap().name.local.as_ref();
                    let count = siblings.entry(name.into()).or_default();
                    *count += 1;
                    write!(path, " > {name}:nth-of-type({count})").unwrap();
                }
                if let Some(index) = positions.get(&std::rc::Rc::as_ptr(&n.0)) {
                    paths[*index] = (order, path.clone());
                }
                levels.push((previous, HashMap::new()));
            }
            kuchikiki::iter::NodeEdge::End(n) if n.as_element().is_some() => {
                path.truncate(levels.pop().unwrap().0);
            }
            _ => {}
        }
    }
    paths
}

/// Snapshot the same DOM block that will be saved. The live reader renders its own
/// review labels, so carrying the saved label as a text run would display it twice.
pub(super) fn finalized(
    block: &NodeRef,
    section_ordinal: Option<usize>,
    reader_passage_path: String,
    language: &str,
    reason: Option<&str>,
) -> LiveDraftBlock {
    let mut runs: Vec<LiveDraftRun> = Vec::new();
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
        let mut run = LiveDraftRun::default();
        for ancestor in node.ancestors().filter_map(|node| node.into_element_ref()) {
            let attrs = ancestor.attributes.borrow();
            if attrs.get("data-papercut-translation-review") == Some("label") {
                continue 'nodes;
            }
            match ancestor.name.local.as_ref() {
                "b" | "strong" => run.bold = true,
                "i" | "em" => run.italic = true,
                "s" => run.strikethrough = true,
                "u" => run.underline = true,
                "sup" => run.superscript = true,
                "code" => run.code = true,
                "small" => run.small = true,
                "a" => {
                    run.href = attrs
                        .get("href")
                        .filter(|h| is_reader_href(h))
                        .map(str::to_owned)
                }
                _ => {}
            }
        }
        if let Some(last) = runs.last_mut().filter(|last| {
            last.bold == run.bold
                && last.italic == run.italic
                && last.small == run.small
                && last.superscript == run.superscript
                && last.strikethrough == run.strikethrough
                && last.underline == run.underline
                && last.code == run.code
                && last.href == run.href
        }) {
            last.text.push_str(content);
        } else {
            run.text = content.to_owned();
            runs.push(run);
        }
    }
    // The review dialog compares detached passages without their reader positions.
    let list_marker = if reader_passage_path.is_empty() {
        None
    } else {
        list_marker(block)
    };
    LiveDraftBlock {
        section_ordinal,
        list_marker,
        heading_level: block
            .as_element()
            .and_then(|el| match el.name.local.as_ref() {
                "h1" => Some(1),
                "h2" => Some(2),
                "h3" => Some(3),
                "h4" => Some(4),
                "h5" => Some(5),
                "h6" => Some(6),
                _ => None,
            }),
        reader_passage_path,
        formatting_review: block.as_element().is_some_and(|el| {
            el.attributes
                .borrow()
                .get("data-papercut-formatting-review")
                == Some("true")
        }),
        simplified_formatting: block.as_element().is_some_and(|el| {
            el.attributes
                .borrow()
                .get("data-papercut-formatting-review")
                == Some("simplified")
        }),
        retained: reason.is_some(),
        language: language.into(),
        retention_reason: reason.map(str::to_owned),
        runs,
    }
}

/// Capture the reader's list marker on the first visible block of each item so
/// it can be rendered even when a live page starts in the middle of the list.
fn list_marker(block: &NodeRef) -> Option<String> {
    let is_item = |node: &NodeRef| {
        node.as_element()
            .is_some_and(|el| el.name.local.as_ref() == "li")
    };
    let mut item = block.clone();
    while !is_item(&item) {
        if item
            .preceding_siblings()
            .any(|sibling| !sibling.text_contents().trim().is_empty())
        {
            return None;
        }
        item = item.parent()?;
    }
    let list = item.parent()?.into_element_ref()?;
    match list.name.local.as_ref() {
        "ol" => {
            let start = list
                .attributes
                .borrow()
                .get("start")
                .and_then(|value| value.trim().parse::<i32>().ok())
                .unwrap_or(1);
            let number =
                i64::from(start) + item.preceding_siblings().filter(is_item).count() as i64;
            Some(format!("{number}."))
        }
        "ul" => Some("•".into()),
        _ => None,
    }
}
