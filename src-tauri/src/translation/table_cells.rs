//! A saved cell is one retry unit even when the original reader labeled each text run.
use kuchikiki::NodeRef;

pub(super) struct Cell {
    pub source: NodeRef,
    pub saved: NodeRef,
    pub fragments: usize,
}

// Match positions before matching text. Identical vocabulary entries can occur in
// different rows, and a changed sibling layout makes that correspondence ambiguous.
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

/// Both readings must have identical inline markup, including emphasis and link destinations.
/// Older drafts indexed both paragraphs. Keep the removed paragraph's locator on the cell.
pub(super) fn collapse_identical(cell: &NodeRef, language: &str) -> bool {
    let mut children = cell.children();
    let (Some(original), Some(english), None) = (children.next(), children.next(), children.next())
    else {
        return false;
    };
    let reading = |node: &NodeRef, lang: &str| {
        node.as_element().is_some_and(|el| {
            let attrs = el.attributes.borrow();
            el.name.local.as_ref() == "p"
                && attrs.get("lang") == Some(lang)
                && attrs
                    .map
                    .keys()
                    .all(|k| matches!(k.local.as_ref(), "lang" | "data-papercut-section"))
        })
    };
    if !reading(&original, language)
        || !reading(&english, "en")
        || !original
            .children()
            .map(|n| n.to_string())
            .eq(english.children().map(|n| n.to_string()))
    {
        return false;
    }
    if let Some(locator) = original
        .as_element()
        .unwrap()
        .attributes
        .borrow()
        .get("data-papercut-section")
    {
        let mut attrs = cell.as_element().unwrap().attributes.borrow_mut();
        if attrs.get("data-papercut-section").is_some() {
            return false;
        }
        attrs.insert("data-papercut-section", locator.to_owned());
    }
    original.detach();
    true
}

pub(super) fn collapse_saved_cells(doc: &NodeRef, language: &str) -> bool {
    let mut changed = false;
    // Detaching a paragraph can invalidate the live traversal before the next cell.
    let cells: Vec<_> = doc.select("td").expect("static selector").collect();
    for td in cells {
        changed |= collapse_identical(td.as_node(), language);
    }
    changed
}

/// Apply the legacy presentation only to a registered draft opened by the reader.
/// Stored reader snapshots also identify interrupted jobs and must remain byte-stable.
pub(crate) fn display_saved_cells<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    url: &str,
    html: &mut String,
) -> Result<(), String> {
    if !html.contains("<td") || !html.contains("lang=\"en\"") {
        return Ok(());
    }
    use rusqlite::OptionalExtension;
    let db = crate::document_uploads::open_document_uploads_db(app)?;
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='translated_documents')",
        [], |row| row.get(0),
    ).map_err(|e| e.to_string())?;
    if exists {
        let lang: Option<String> = db.query_row(
            "SELECT source_language FROM translated_documents WHERE source_path=?1 AND status='ready'",
            [url], |row| row.get(0),
        ).optional().map_err(|e| e.to_string())?;
        if let Some(language) = lang {
            let doc = super::html::parse_html_document(html.as_str());
            if collapse_saved_cells(&doc, &language) {
                *html = doc.to_string();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn only_equivalent_readings_share_a_paragraph_and_keep_both_section_targets() {
        let doc = crate::translation::html::parse_html_document(
            r##"<table><tr>
            <td><p lang="fr" data-papercut-section="8"><i>Camille Roy</i></p><p lang="en" data-papercut-section="9"><i>Camille Roy</i></p></td>
            <td><p lang="fr">Alex Roy</p><p lang="en">Alex Roy</p></td>
            <td><p lang="fr"><i>Paris</i></p><p lang="en">Paris</p></td>
            <td><p lang="fr"><a href="#a">Atlas</a></p><p lang="en"><a href="#b">Atlas</a></p></td>
            <td><p lang="fr">Le matin</p><p lang="en">Morning</p></td>
            </tr></table>"##,
        );
        assert!(collapse_saved_cells(&doc, "fr"));
        assert!(!collapse_saved_cells(&doc, "fr"));
        assert_eq!(doc.select("td > p").unwrap().count(), 8);
        assert_eq!(
            doc.select_first(
                "td[data-papercut-section='8'] > p[lang=en][data-papercut-section='9'] > i"
            )
            .unwrap()
            .text_contents(),
            "Camille Roy"
        );
    }
}
