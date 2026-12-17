//! A saved cell is one retry unit even when the original reader labeled each text run.
use kuchikiki::NodeRef;

pub(super) struct Cell {
    pub source: NodeRef,
    pub saved: NodeRef,
    pub fragments: usize,
}

/// Match positions before matching text. Identical vocabulary entries can occur in
/// different rows, and a changed sibling layout makes that correspondence ambiguous.
pub(super) fn candidates(source: &NodeRef, saved: &NodeRef, language: &str) -> Vec<Cell> {
    let label = match language {
        "es" => "[Original Spanish (untranslated)] ",
        "fr" => "[Original French (untranslated)] ",
        _ => return Vec::new(),
    };
    let mut cells = Vec::new();
    let (Ok(left), Ok(right)) = (source.select_first("body"), saved.select_first("body")) else {
        return cells;
    };
    let mut pending = vec![(left.as_node().clone(), right.as_node().clone())];
    while let Some((left, right)) = pending.pop() {
        if let Some(el) = left.as_element() {
            if !right.as_element().is_some_and(|r| r.name == el.name) {
                continue;
            }
            let attrs = el.attributes.borrow();
            if attrs
                .get("translate")
                .is_some_and(|v| v.eq_ignore_ascii_case("no"))
                || attrs.get("data-papercut-translation-review").is_some()
                || matches!(
                    el.name.local.as_ref(),
                    "pre"
                        | "code"
                        | "kbd"
                        | "samp"
                        | "a"
                        | "figure"
                        | "math"
                        | "svg"
                        | "script"
                        | "style"
                )
            {
                continue;
            }
            if el.name.local.as_ref() == "td" {
                if left.text_contents().split_whitespace().take(3).count() == 3
                    && left
                        .select_first("br,p,[id],[name],[role],[translate],[lang],table")
                        .is_err()
                    && left
                        .descendants()
                        .filter_map(|n| n.into_element_ref())
                        .all(|e| matches!(e.name.local.as_ref(), "em" | "strong" | "b" | "i" | "a"))
                {
                    if let Some(fragments) = matching_fragments(&left, &right, label, language) {
                        if fragments > 0 {
                            cells.push(Cell {
                                source: left.clone(),
                                saved: right,
                                fragments,
                            });
                        }
                    }
                }
                continue;
            }
        }
        if left.children().count() == right.children().count() {
            let pairs: Vec<_> = left
                .children()
                .zip(right.children())
                .filter(|(n, _)| n.as_element().is_some())
                .collect();
            pending.extend(pairs.into_iter().rev());
        }
    }
    cells
}

// Every visible text run must still have exactly the wrapper produced by the
// first translation. Already bilingual, edited and partly translated cells fail closed.
fn matching_fragments(
    source: &NodeRef,
    saved: &NodeRef,
    label: &str,
    language: &str,
) -> Option<usize> {
    if let Some(text) = source.as_text() {
        if !text.borrow().trim().is_empty() {
            let el = saved.as_element()?;
            let attrs = el.attributes.borrow();
            let marker = saved.first_child()?;
            let value = marker.next_sibling()?;
            return (el.name.local.as_ref() == "span"
                && attrs.map.len() == 3
                && attrs.get("lang") == Some(language)
                && attrs.get("data-papercut-translation-review") == Some("original")
                && attrs.get("data-papercut-retention-reason") == Some("unsupported-source")
                && marker.as_element()?.name.local.as_ref() == "span"
                && marker
                    .as_element()?
                    .attributes
                    .borrow()
                    .get("data-papercut-translation-review")
                    == Some("label")
                && marker.as_element()?.attributes.borrow().map.len() == 1
                && marker.first_child()?.as_text()?.borrow().as_str() == label
                && marker.children().count() == 1
                && value.data() == source.data()
                && value.next_sibling().is_none())
            .then_some(1);
        }
    }
    if source.data() != saved.data() || source.children().count() != saved.children().count() {
        return None;
    }
    source
        .children()
        .zip(saved.children())
        .map(|(l, r)| matching_fragments(&l, &r, label, language))
        .sum()
}
