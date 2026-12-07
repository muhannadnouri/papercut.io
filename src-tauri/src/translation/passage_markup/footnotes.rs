//! Recognize publisher-qualified note URLs from reciprocal, unambiguous reader anchors.
use kuchikiki::NodeRef;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(in crate::translation) struct Footnotes(HashSet<String>);

impl Footnotes {
    pub(in crate::translation) fn from_reader(reader: &NodeRef) -> Self {
        let mut ids = HashMap::new();
        for el in reader.select("[id]").unwrap() {
            let attrs = el.attributes.borrow();
            ids.entry(attrs.get("id").unwrap().to_owned())
                .and_modify(|node| *node = None)
                .or_insert_with(|| Some(el.as_node().clone()));
        }
        // A repeated URL could belong to another note. Copied recovery groups
        // can use the URL as their identity only when it is unique in this reader.
        let mut occurrences = HashMap::new();
        for link in reader.select("a[role][href]").unwrap() {
            let href = link.attributes.borrow().get("href").unwrap().to_owned();
            *occurrences.entry(href).or_insert(0usize) += 1;
        }
        let mut verified = HashSet::new();
        for back in reader.select("a[role=doc-backlink][href]").unwrap() {
            let attrs = back.attributes.borrow();
            let href = attrs.get("href").unwrap();
            let Some((page, id)) = href.rsplit_once('#') else {
                continue;
            };
            if !tauri::Url::parse(page).is_ok_and(|u| {
                matches!(u.scheme(), "http" | "https") && u.has_host() && u.fragment().is_none()
            }) {
                continue;
            }
            let Some(Some(anchor)) = ids.get(id) else {
                continue;
            };
            let reference = anchor.as_element().unwrap();
            let attrs = reference.attributes.borrow();
            if reference.name.local.as_ref() != "a" || attrs.get("role") != Some("doc-noteref") {
                continue;
            }
            let Some(forward) = attrs.get("href") else {
                continue;
            };
            let Some((target_page, note)) = forward.rsplit_once('#') else {
                continue;
            };
            if occurrences.get(href) == Some(&1)
                && occurrences.get(forward) == Some(&1)
                && !note.is_empty()
                && !id.is_empty()
                && page == target_page
                && ids
                    .get(note)
                    .and_then(Option::as_ref)
                    .is_some_and(|target| {
                        back.as_node()
                            .ancestors()
                            .any(|ancestor| ancestor == *target)
                    })
            {
                verified.insert(href.to_owned());
                verified.insert(forward.to_owned());
            }
        }
        Self(verified)
    }

    pub(super) fn recognizes(&self, href: &str) -> bool {
        href.strip_prefix('#')
            .is_some_and(|f| !f.is_empty() && !f.chars().any(char::is_whitespace))
            || self.0.contains(href)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translation::{
        html::parse_html_document,
        passage_markup::planning::{plan_block_with_emphasis, source_emphasis},
    };

    #[test]
    fn reciprocal_publisher_notes_preserve_original_urls() {
        for (word, note, english) in [
            ("Casa", "Una casa.", "House"),
            ("Maison", "Une maison.", "House"),
        ] {
            let page = "https://example.org/article";
            let html = format!("<p>{word}<a role='doc-noteref' id='r' href='{page}#n'><sup>1</sup></a>.</p><aside id='n'><p>{note}<a href='{page}#r' role='doc-backlink'>↩</a></p></aside>");
            let doc = parse_html_document(&html);
            let notes = Footnotes::from_reader(&doc);
            for block in doc.select("p").unwrap() {
                let node = block.as_node();
                let target = parse_html_document(node.to_string());
                let target = target.select_first("p").unwrap();
                let plan =
                    plan_block_with_emphasis(node, None, source_emphasis(node).unwrap(), &notes)
                        .unwrap();
                let output = plan
                    .model_input()
                    .replace(word, english)
                    .replace(note, "A house.");
                plan.replace_block(target.as_node(), &output).unwrap();
                let reference = target.as_node().select_first("a").unwrap();
                let reference_attrs = reference.attributes.borrow();
                if reference_attrs.get("role") == Some("doc-noteref") {
                    assert_eq!(
                        reference_attrs.get("href"),
                        Some("https://example.org/article#n")
                    );
                    assert_eq!(reference_attrs.get("id"), Some("r"));
                    assert_eq!(target.as_node().text_contents(), "House1.");
                    assert_eq!(
                        reference
                            .as_node()
                            .select_first("sup")
                            .unwrap()
                            .text_contents(),
                        "1"
                    );
                } else {
                    assert_eq!(
                        reference_attrs.get("href"),
                        Some("https://example.org/article#r")
                    );
                    assert_eq!(target.as_node().text_contents(), "A house.↩");
                }
            }
            for broken in [
                html.replace("id='n'", "id='absent'"),
                format!("{html}<span id='n'></span>"),
                html.replace("role='doc-noteref'", "class='exponent'"),
                html.replace(
                    "href='https://example.org/article#r'",
                    "href='https://example.org/article#other'",
                ),
                html.replace(&format!("{page}#r"), "https://other.example/article#r"),
            ] {
                assert!(Footnotes::from_reader(&parse_html_document(broken))
                    .0
                    .is_empty());
            }
        }
    }
}
