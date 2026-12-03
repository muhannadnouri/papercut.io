//! Source-owned bold/italic preview. Marker geometry can be checked mechanically;
//! whether the English words carry the same meaning still requires bilingual review.
use super::html::parse_html_document;
use super::inline_markup::source_inline_model;
use super::source::TranslationSourceDocument;
use crate::document_uploads::normalize_text;
use kuchikiki::{iter::NodeEdge, NodeRef};
use serde::Serialize;
use std::fmt::Write;
use unicode_segmentation::UnicodeSegmentation;

const MAX_BYTES: usize = 32 * 1024;
const MAX_MARKERS: usize = 128;
const UNSUPPORTED: &str = "This paragraph contains protected or unsupported content.";
const BAD_OUTPUT: &str = "The model did not return a readable single-paragraph draft.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct PreviewRun {
    text: String,
    bold: bool,
    italic: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ParagraphPreview {
    source: Vec<PreviewRun>,
    translation: Vec<PreviewRun>,
    formatting_preserved: bool,
}

struct Marker {
    tag: &'static str,
    parent: Option<usize>,
    direct_words: bool,
    bold: bool,
    italic: bool,
}

pub(super) struct ParagraphPlan {
    input: String,
    source: Vec<PreviewRun>,
    markers: Vec<Marker>,
    plain_words: bool,
}

/// Read the actual reader snapshot, including protected paragraphs when detecting
/// duplicate visible text. Section locators are importer-owned and may be absent on older uploads.
pub(super) fn plan(
    source: &TranslationSourceDocument,
    paragraph_text: &str,
    section_ordinal: Option<usize>,
) -> Result<ParagraphPlan, String> {
    if !matches!(source.format.as_str(), "html" | "epub") {
        return Err("Paragraph preview requires an HTML or EPUB document.".into());
    }
    if paragraph_text.len() > MAX_BYTES || paragraph_text.trim().is_empty() {
        return Err("Choose a nonempty paragraph within the preview limit.".into());
    }
    let selected = normalize_text(paragraph_text);
    let document = parse_html_document(&source.view_html);
    let ordinal = section_ordinal.map(|i| i.to_string());
    let mut found = None;
    for paragraph in document.select("p").expect("valid paragraph selector") {
        if ordinal.as_ref().is_some_and(|id| {
            paragraph.attributes.borrow().get("data-papercut-section") != Some(id.as_str())
        }) {
            continue;
        }
        let node = paragraph.as_node();
        // innerText includes note labels and gives <br> a line boundary.
        let mut visible = String::new();
        for child in node.descendants() {
            if let Some(text) = child.as_text() {
                visible.push_str(&text.borrow());
            } else if child
                .as_element()
                .is_some_and(|e| e.name.local.as_ref() == "br")
            {
                visible.push(' ');
            }
        }
        if normalize_text(&visible) == selected && found.replace(node.clone()).is_some() {
            return Err("This paragraph matches more than one position in the document.".into());
        }
    }
    let node =
        found.ok_or("The selected paragraph could not be matched to the stored document.")?;
    let (bold, italic) = source_emphasis(&node)?;
    let model = source_inline_model(&node);
    if model.text != selected || !model.markers.is_empty() {
        return Err(UNSUPPORTED.into());
    }
    ParagraphPlan::from_node(&node, &model.text, bold, italic)
}

fn source_emphasis(node: &NodeRef) -> Result<(bool, bool), String> {
    let mut bold = false;
    let mut italic = false;
    let mut protected = None;
    for el in node
        .inclusive_ancestors()
        .filter_map(|n| n.into_element_ref())
    {
        let attrs = el.attributes.borrow();
        protected =
            protected.or_else(|| attrs.get("translate").map(|v| v.eq_ignore_ascii_case("no")));
        if attrs.get("data-papercut-translation-review").is_some() {
            return Err(UNSUPPORTED.into());
        }
        match el.name.local.as_ref() {
            "b" | "strong" => bold = true,
            "i" | "em" => italic = true,
            "code" | "pre" | "kbd" | "samp" | "a" | "table" | "figure" | "math" | "svg" => {
                return Err(UNSUPPORTED.into())
            }
            _ => {}
        }
    }
    if protected == Some(true) {
        return Err(UNSUPPORTED.into());
    }
    for (index, el) in node
        .descendants()
        .filter_map(|n| n.into_element_ref())
        .enumerate()
    {
        let attrs = el.attributes.borrow();
        if index >= MAX_MARKERS
            || !matches!(el.name.local.as_ref(), "b" | "strong" | "i" | "em" | "span")
            || ["role", "epub:type", "data-papercut-translation-review"]
                .iter()
                .any(|attr| attrs.get(*attr).is_some())
            || attrs
                .get("translate")
                .is_some_and(|v| v.eq_ignore_ascii_case("no"))
        {
            return Err(UNSUPPORTED.into());
        }
    }
    Ok((bold, italic))
}

fn push_run(runs: &mut Vec<PreviewRun>, text: &str, bold: bool, italic: bool) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = runs
        .last_mut()
        .filter(|last| last.bold == bold && last.italic == italic)
    {
        last.text.push_str(text);
    } else {
        runs.push(PreviewRun {
            text: text.into(),
            bold,
            italic,
        });
    }
}

impl ParagraphPlan {
    fn from_node(node: &NodeRef, text: &str, bold: bool, italic: bool) -> Result<Self, String> {
        let mut plan = Self {
            input: String::from("<p>"),
            source: Vec::new(),
            markers: Vec::new(),
            plain_words: false,
        };
        let mut open = Vec::new();
        if bold {
            plan.open_mark("strong", &mut open)?;
        }
        if italic {
            plan.open_mark("em", &mut open)?;
        }
        let mut written = 0;
        let mut previous_space = true;
        for edge in node.traverse() {
            let (start, child) = match edge {
                NodeEdge::Start(child) => (true, child),
                NodeEdge::End(child) => (false, child),
            };
            if let Some(el) = child.as_element() {
                let tag = match el.name.local.as_ref() {
                    "b" | "strong" => "strong",
                    "i" | "em" => "em",
                    _ => continue,
                };
                if start {
                    plan.open_mark(tag, &mut open)?;
                } else {
                    open.pop();
                    write!(plan.input, "</{tag}>").unwrap();
                }
            } else if let Some(value) = child.as_text().filter(|_| start) {
                // Collapse whitespace across text nodes while retaining its actual source parent.
                let mut normalized = String::new();
                for c in value.borrow().chars() {
                    let space = c.is_whitespace();
                    if space && (previous_space || written == text.len()) {
                        continue;
                    }
                    let c = if space { ' ' } else { c };
                    normalized.push(c);
                    written += c.len_utf8();
                    previous_space = space;
                }
                let words = normalized.chars().any(char::is_alphanumeric);
                let (bold, italic) = if let Some(&id) = open.last() {
                    let mark = &mut plan.markers[id];
                    mark.direct_words |= words;
                    (mark.bold, mark.italic)
                } else {
                    plan.plain_words |= words;
                    (false, false)
                };
                push_run(&mut plan.source, &normalized, bold, italic);
                plan.input.push_str(
                    &normalized
                        .replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;"),
                );
            }
        }
        for id in open.into_iter().rev() {
            write!(plan.input, "</{}>", plan.markers[id].tag).unwrap();
        }
        plan.input.push_str("</p>");
        if plan
            .source
            .iter()
            .map(|r| r.text.as_str())
            .collect::<String>()
            != text
        {
            return Err(UNSUPPORTED.into());
        }
        if plan.input.len() > MAX_BYTES {
            return Err("This paragraph exceeds the preview input limit.".into());
        }
        Ok(plan)
    }

    fn open_mark(&mut self, tag: &'static str, open: &mut Vec<usize>) -> Result<(), String> {
        let id = self.markers.len();
        if id >= MAX_MARKERS {
            return Err("This paragraph has too many emphasis marks to preview.".into());
        }
        let parent = open.last().copied();
        self.markers.push(Marker {
            tag,
            parent,
            direct_words: false,
            bold: tag == "strong" || parent.is_some_and(|p| self.markers[p].bold),
            italic: tag == "em" || parent.is_some_and(|p| self.markers[p].italic),
        });
        write!(self.input, "<{tag} data-pc=\"{id}\">").unwrap();
        open.push(id);
        Ok(())
    }

    pub(super) fn model_input(&self) -> &str {
        &self.input
    }

    pub(super) fn finish(&self, output: &str) -> Result<ParagraphPreview, String> {
        let output = output.trim();
        if output.is_empty()
            || output.len() > MAX_BYTES
            || output.contains("```")
            || output.contains("<!")
            || output.contains("<?")
            || output
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
            || output.lines().any(|line| line.trim().is_empty())
        {
            return Err(BAD_OUTPUT.into());
        }
        // The model sometimes omits <p>. An envelope permits exactly that fragment
        // form while making extra paragraphs and text outside a returned <p> detectable.
        let xml = format!("<envelope>{output}</envelope>");
        let doc = match roxmltree::Document::parse_with_options(
            &xml,
            roxmltree::ParsingOptions {
                nodes_limit: 2048,
                ..Default::default()
            },
        ) {
            Ok(doc) => doc,
            // Bare prose may use a literal ampersand. It cannot introduce a markup node.
            Err(_) if !output.contains(['<', '>']) && output.contains('&') => {
                return self.preview(
                    vec![PreviewRun {
                        text: output.into(),
                        bold: false,
                        italic: false,
                    }],
                    self.markers.is_empty(),
                );
            }
            Err(_) => return Err(BAD_OUTPUT.into()),
        };
        let envelope = doc.root_element();
        let body = if let Some(p) = envelope.children().find(|n| n.has_tag_name("p")) {
            if p.attributes().len() != 0
                || p.namespaces().len() != 0
                || envelope.children().any(|n| n != p && !n.is_text())
                || envelope
                    .children()
                    .filter(|n| n.is_text())
                    .any(|n| !n.text().unwrap_or_default().trim().is_empty())
            {
                return Err(BAD_OUTPUT.into());
            }
            p
        } else {
            envelope
        };
        let mut seen = vec![false; self.markers.len()];
        let mut preserved = direct_words(body) == self.plain_words;
        let mut translation = Vec::new();
        for n in body.descendants().skip(1) {
            if n.is_element() {
                let tag = n.tag_name().name();
                if !matches!(tag, "strong" | "em")
                    || n.namespaces().len() != 0
                    || n.attributes()
                        .any(|a| a.namespace().is_some() || a.name() != "data-pc")
                {
                    return Err(BAD_OUTPUT.into());
                }
                let Some(id) = marker_id(n).filter(|&id| id < self.markers.len()) else {
                    preserved = false;
                    continue;
                };
                let marker = &self.markers[id];
                let parent = n.parent_element().filter(|&p| p != body);
                preserved &= !seen[id]
                    && marker.tag == tag
                    && marker.parent == parent.and_then(marker_id)
                    && parent.is_some() == marker.parent.is_some()
                    && marker.direct_words == direct_words(n)
                    && n.children().any(|c| {
                        c.is_element() || c.text().is_some_and(|text| !text.trim().is_empty())
                    });
                seen[id] = true;
            } else if n.is_text() {
                let owner = n
                    .parent_element()
                    .and_then(marker_id)
                    .and_then(|id| self.markers.get(id));
                push_run(
                    &mut translation,
                    n.text().unwrap_or_default(),
                    owner.is_some_and(|m| m.bold),
                    owner.is_some_and(|m| m.italic),
                );
            } else {
                return Err(BAD_OUTPUT.into());
            }
        }
        self.preview(translation, preserved && seen.into_iter().all(|v| v))
    }

    fn preview(
        &self,
        mut translation: Vec<PreviewRun>,
        mut preserved: bool,
    ) -> Result<ParagraphPreview, String> {
        let plain: String = translation.iter().map(|r| r.text.as_str()).collect();
        if plain.trim().is_empty()
            || ((self.plain_words || self.markers.iter().any(|m| m.direct_words))
                && !plain.chars().any(char::is_alphanumeric))
        {
            return Err(BAD_OUTPUT.into());
        }
        // A marker that cuts an English word or grapheme cannot establish a whole-phrase mapping.
        let original: String = self.source.iter().map(|run| run.text.as_str()).collect();
        preserved &= whole_words(&original, &self.source) && whole_words(&plain, &translation);
        if !preserved {
            translation = vec![PreviewRun {
                text: plain,
                bold: false,
                italic: false,
            }];
        }
        Ok(ParagraphPreview {
            source: self.source.clone(),
            translation,
            formatting_preserved: preserved,
        })
    }
}

fn whole_words(text: &str, runs: &[PreviewRun]) -> bool {
    let mut breaks = text.split_word_bound_indices().map(|(offset, _)| offset);
    let mut offset = 0;
    runs.iter().take(runs.len().saturating_sub(1)).all(|run| {
        offset += run.text.len();
        breaks.any(|boundary| boundary == offset)
    })
}

fn direct_words(n: roxmltree::Node<'_, '_>) -> bool {
    n.children().filter(|c| c.is_text()).any(|c| {
        c.text()
            .unwrap_or_default()
            .chars()
            .any(char::is_alphanumeric)
    })
}

fn marker_id(n: roxmltree::Node<'_, '_>) -> Option<usize> {
    let raw = n.attribute("data-pc")?;
    let id: usize = raw.parse().ok()?;
    (id.to_string() == raw).then_some(id)
}

#[cfg(test)]
mod tests;
