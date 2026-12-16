//! Build the model input and retain the source markup needed to restore it.
use super::Footnotes;
use super::{
    century, push_run, EdgeBacklink, Marker, ParagraphPlan, PreviewLink, RunStyle, BACKLINK,
    MAX_BYTES,
};
use crate::document_uploads::{is_reader_href, normalize_text};
#[cfg(test)]
use crate::translation::{html::parse_html_document, source::TranslationSourceDocument};
use kuchikiki::{iter::NodeEdge, NodeRef};
use std::fmt::Write;

const MAX_MARKERS: usize = 128;
const UNSUPPORTED: &str = "This paragraph contains protected or unsupported content.";

fn is_empty_destination(node: &NodeRef) -> bool {
    node.as_element().is_some_and(|el| {
        let attrs = el.attributes.borrow();
        el.name.local.as_ref() == "a"
            && attrs.get("id").is_some_and(|id| !id.is_empty())
            && attrs.get("href").is_none()
            && attrs.get("role").is_none()
            && attrs.get("epub:type").is_none()
            && node.first_child().is_none()
    })
}

/// A destination at a paragraph or heading boundary has a known position even if English
/// rearranges every word. Interior destinations still require exact placement.
fn edge_destinations(node: &NodeRef) -> [Option<NodeRef>; 2] {
    if !node.as_element().is_some_and(|el| {
        matches!(
            el.name.local.as_ref(),
            "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        )
    }) {
        return [None, None];
    }
    let visible = |child: &NodeRef| {
        !child
            .as_text()
            .is_some_and(|t| t.borrow().trim().is_empty())
    };
    let first = node.children().find(visible).filter(is_empty_destination);
    let last = node
        .children()
        .rev()
        .find(visible)
        .filter(is_empty_destination);
    [
        first.clone(),
        last.filter(|node| Some(node) != first.as_ref()),
    ]
}

/// Locate a stored paragraph in markup regressions without a separate reader command.
#[cfg(test)]
pub(in crate::translation) fn plan(
    source: &TranslationSourceDocument,
    paragraph_text: &str,
    section_ordinal: Option<usize>,
) -> Result<ParagraphPlan, String> {
    if !crate::translation::source::supports_translation(&source.format) {
        return Err("Stored paragraph lookup requires a TXT, Markdown, HTML, or EPUB document.".into());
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
    plan_block_with_emphasis(
        &node,
        Some(&selected),
        source_emphasis(&node)?,
        &Footnotes::from_reader(&document),
    )
}

/// Mutates only the planning DOM. The saved source remains intact on refusal.
#[cfg(test)]
pub(in crate::translation) fn plan_block(
    node: &NodeRef,
    selected: Option<&str>,
) -> Result<ParagraphPlan, String> {
    plan_block_with_emphasis(
        node,
        selected,
        source_emphasis(node)?,
        &Footnotes::default(),
    )
}

pub(in crate::translation) fn plan_block_with_emphasis(
    node: &NodeRef,
    selected: Option<&str>,
    (bold, italic): (bool, bool),
    notes: &Footnotes,
) -> Result<ParagraphPlan, String> {
    for line_break in node.select("br").expect("valid selector") {
        line_break.as_node().insert_before(NodeRef::new_text(" "));
    }
    let text = normalize_text(&node.text_contents());
    if text.len() > MAX_BYTES || text.is_empty() || selected.is_some_and(|s| s != text) {
        return Err(UNSUPPORTED.into());
    }
    let full = ParagraphPlan::from_node(node, &text, bold, italic, notes)?;
    let labels: Vec<_> = node
        .select("span.linenum")
        .expect("valid selector")
        .collect();
    let mut backlinks = node.select(BACKLINK).expect("valid selector");
    let backlink = backlinks.next();
    if backlinks.next().is_some() {
        return Err(UNSUPPORTED.into());
    }
    if labels.is_empty() && backlink.is_none() {
        return Ok(full);
    }
    let backlink = backlink
        .map(|link| full.take_edge_backlink(node, link.as_node(), &text, notes))
        .transpose()?;
    // Keep numeric editorial labels in the source projection only.
    for label in labels {
        let el = label.as_node();
        let value = el.text_contents();
        if !crate::document_uploads::is_line_label_text(&value)
            || el.children().any(|child| child.as_text().is_none())
            || el
                .ancestors()
                .filter_map(|n| n.into_element_ref())
                .any(|parent| matches!(parent.name.local.as_ref(), "a" | "sup"))
        {
            return Err(UNSUPPORTED.into());
        }
        el.detach();
    }
    let prose = normalize_text(&node.text_contents());
    if prose.is_empty() {
        return Err("This paragraph contains only editorial line labels.".into());
    }
    let mut plan = ParagraphPlan::from_node(&node, &prose, bold, italic, notes)?;
    plan.source = full.source;
    plan.backlink = backlink;
    Ok(plan)
}

// Underlining is admitted only for a complete literal external link. The label and
// destination can differ (for example, a source-owned tracking query on the href).
fn underlined_url(node: &NodeRef) -> bool {
    fn only_child(node: &NodeRef) -> Option<NodeRef> {
        node.first_child()
            .filter(|child| child.next_sibling().is_none())
    }
    fn external_url(value: &str) -> bool {
        value.len() <= 8192
            && (value.starts_with("https://") || value.starts_with("http://"))
            && !value.chars().any(|c| c.is_whitespace() || c.is_control())
            && tauri::Url::parse(value).is_ok_and(|url| url.has_host())
    }
    let Some(anchor) = only_child(node) else {
        return false;
    };
    let Some(el) = anchor.as_element() else {
        return false;
    };
    let attrs = el.attributes.borrow();
    if el.name.local.as_ref() != "a"
        || attrs.get("role").is_some()
        || attrs.get("epub:type").is_some()
        || !attrs.get("href").is_some_and(external_url)
    {
        return false;
    }
    let Some(child) = only_child(&anchor) else {
        return false;
    };
    let label = if child.as_element().is_some_and(|el| {
        matches!(el.name.local.as_ref(), "i" | "em") && el.attributes.borrow().map.is_empty()
    }) {
        only_child(&child)
    } else {
        Some(child)
    };
    label.is_some_and(|n| n.as_text().is_some_and(|text| external_url(&text.borrow())))
}

pub(in crate::translation) fn source_emphasis(node: &NodeRef) -> Result<(bool, bool), String> {
    source_emphasis_with_literals(node, false)
}

fn source_emphasis_with_literals(node: &NodeRef, literals: bool) -> Result<(bool, bool), String> {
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
        let supported = match el.name.local.as_ref() {
            "b" | "strong" | "i" | "em" | "cite" | "span" | "a" | "sup" | "small" | "abbr"
            | "time" | "br" => true,
            "s" => attrs.map.is_empty(),
            "u" => attrs.map.is_empty() && underlined_url(el.as_node()),
            "code" => literals,
            _ => false,
        };
        if index >= MAX_MARKERS
            || !supported
            || (el.name.local.as_ref() == "cite" && !attrs.map.is_empty())
            || attrs.get("data-papercut-translation-review").is_some()
            || attrs.get("role").is_some_and(|v| {
                el.name.local.as_ref() != "a" || !matches!(v, "doc-noteref" | "doc-backlink")
            })
            || attrs
                .get("epub:type")
                .is_some_and(|v| el.name.local.as_ref() != "a" || v != "noteref")
            || attrs
                .get("translate")
                .is_some_and(|v| v.eq_ignore_ascii_case("no"))
        {
            return Err(UNSUPPORTED.into());
        }
    }
    Ok((bold, italic))
}

// A raised French ordinal ending is part of a translated word. Keep its source
// typography while allowing the English ordinal to be written as one word.
fn is_abbreviated_ordinal_suffix(node: &NodeRef) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if !parent
        .as_element()
        .is_some_and(|el| el.name.local.as_ref() == "abbr")
        || node
            .first_child()
            .is_none_or(|child| child.as_text().is_none() || child.next_sibling().is_some())
        || node.next_sibling().is_some()
    {
        return false;
    }
    let suffix = node.text_contents();
    if !matches!(suffix.as_str(), "e" | "er" | "re") {
        return false;
    }
    let abbreviation = parent.text_contents();
    let Some(number) = abbreviation.trim().strip_suffix(&suffix) else {
        return false;
    };
    !number.is_empty()
        && (number.bytes().all(|c| c.is_ascii_digit())
            || number.chars().all(|c| "IVXLCDM".contains(c)))
}

impl ParagraphPlan {
    /// Only a single, source-owned arrow at a known edge can be placed without model help.
    fn take_edge_backlink(
        &self,
        node: &NodeRef,
        anchor: &NodeRef,
        text: &str,
        notes: &Footnotes,
    ) -> Result<EdgeBacklink, String> {
        let label = anchor.text_contents();
        let attrs = anchor.as_element().ok_or(UNSUPPORTED)?.attributes.borrow();
        if anchor.parent().as_ref() != Some(node)
            || !matches!(label.as_str(), "↩" | "↩︎" | "↩️")
            || !attrs.get("href").is_some_and(|href| notes.recognizes(href))
            || attrs.get("epub:type").is_some()
            || anchor
                .descendants()
                .filter_map(|n| n.into_element_ref())
                .any(|el| {
                    !matches!(
                        el.name.local.as_ref(),
                        "sup" | "em" | "i" | "small" | "strong" | "b" | "span"
                    )
                })
        {
            return Err(UNSUPPORTED.into());
        }
        let blank = |n: NodeRef| n.as_text().is_some_and(|s| s.borrow().trim().is_empty());
        let leading = anchor.preceding_siblings().all(blank);
        let trailing = anchor.following_siblings().all(blank);
        if leading == trailing {
            return Err(UNSUPPORTED.into());
        }
        let separated = if leading {
            text.strip_prefix(&label)
                .is_some_and(|s| s.starts_with(' '))
        } else {
            text.strip_suffix(&label).is_some_and(|s| s.ends_with(' '))
        };
        let _id = self
            .markers
            .iter()
            .position(|m| m.element.as_ref() == Some(anchor))
            .ok_or(UNSUPPORTED)?;
        #[cfg(test)]
        let runs: Vec<_> = self
            .source
            .iter()
            .filter_map(|run| {
                run.style.link.as_ref().filter(|link| link.id == _id)?;
                let mut restored = run.clone();
                // Reserve an ID outside the model's marker range for the restored link.
                restored.style.link.as_mut().unwrap().id = MAX_MARKERS;
                Some(restored)
            })
            .collect();
        anchor.detach();
        Ok(EdgeBacklink {
            node: anchor.clone(),
            leading,
            separated,
            #[cfg(test)]
            runs,
        })
    }

    fn from_node(
        node: &NodeRef,
        text: &str,
        bold: bool,
        italic: bool,
        notes: &Footnotes,
    ) -> Result<Self, String> {
        let mut plan = Self {
            source_language: None,
            manual_multiple_notes: false,
            century: None,
            backlink: None,
            edge_destinations: edge_destinations(node),
            input: String::from("<p>"),
            source: Vec::new(),
            model_runs: Vec::new(),
            markers: Vec::new(),
            plain_words: false,
        };
        let mut open = Vec::new();
        if bold {
            plan.open_mark("strong", &mut open, None, notes)?;
        }
        if italic {
            plan.open_mark("em", &mut open, None, notes)?;
        }
        let mut written = 0;
        let mut previous_space = true;
        let mut ordinal_suffix = false;
        let mut century_suffix = false;
        for edge in node.traverse() {
            let (start, child) = match edge {
                NodeEdge::Start(child) => (true, child),
                NodeEdge::End(child) => (false, child),
            };
            if let Some(el) = child.as_element() {
                let tag = match el.name.local.as_ref() {
                    "b" | "strong" => "strong",
                    // Cite uses an italic model marker; the saved DOM restores its source tag.
                    "i" | "em" | "cite" => "em",
                    "a" if is_empty_destination(&child) => continue,
                    // Import strips unresolved hrefs but may leave rel on the label.
                    // Keep its children in the surrounding prose. Named targets and
                    // semantic references still go through the ordinary anchor checks.
                    "a" if el
                        .attributes
                        .borrow()
                        .map
                        .keys()
                        .all(|key| key.local.as_ref() == "rel") =>
                    {
                        continue
                    }
                    "a" => "a",
                    "s" => "s",
                    "u" => "u",
                    "small" if start => {
                        let style = open
                            .last()
                            .map(|&id: &usize| plan.markers[id].style.clone())
                            .unwrap_or_default();
                        if let Some(century) = century::Century::recognize(&child, text, style) {
                            plan.century = Some(century);
                            century_suffix = true;
                            continue;
                        }
                        "small"
                    }
                    "small" if century_suffix => {
                        century_suffix = false;
                        continue;
                    }
                    "sup" if century_suffix || is_abbreviated_ordinal_suffix(&child) => {
                        ordinal_suffix = start;
                        continue;
                    }
                    "sup" => "sup",
                    "small" => "small",
                    _ => continue,
                };
                if start {
                    plan.open_mark(tag, &mut open, Some(&child), notes)?;
                } else {
                    open.pop();
                    write!(plan.input, "</{tag}>").unwrap();
                }
            } else if let Some(value) = child.as_text().filter(|_| start) {
                // Collapse whitespace across text nodes while retaining its actual source parent.
                let mut normalized = String::new();
                let value = value.borrow();
                let mut characters = value.chars().peekable();
                while let Some(c) = characters.next() {
                    let space = c.is_whitespace();
                    if space && (previous_space || written == text.len()) {
                        continue;
                    }
                    let grouped_digits = matches!(c, '\u{a0}' | '\u{202f}')
                        && normalized.ends_with(|c: char| c.is_ascii_digit())
                        && characters.peek().is_some_and(char::is_ascii_digit);
                    normalized.push(if space && !grouped_digits { ' ' } else { c });
                    written += if space { 1 } else { c.len_utf8() };
                    previous_space = space;
                }
                let words = normalized.chars().any(char::is_alphanumeric);
                let style = if let Some(&id) = open.last() {
                    let mark = &mut plan.markers[id];
                    mark.direct_words |= words;
                    &mark.style
                } else {
                    plan.plain_words |= words;
                    &RunStyle::default()
                };
                push_run(&mut plan.model_runs, &normalized, style);
                let mut source_style = style.clone();
                source_style.superscript |= ordinal_suffix;
                source_style.small |= century_suffix;
                push_run(&mut plan.source, &normalized, &source_style);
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
        let source_text: String = plan.source.iter().map(|run| run.text.as_str()).collect();
        if normalize_text(&source_text) != text {
            return Err(UNSUPPORTED.into());
        }
        if plan.input.len() > MAX_BYTES {
            return Err("This paragraph exceeds the preview input limit.".into());
        }
        Ok(plan)
    }

    /// Send the model a local marker ID and keep its link destination, attributes and protected
    /// label here for validation and reconstruction when the English reply comes back.
    fn open_mark(
        &mut self,
        tag: &'static str,
        open: &mut Vec<usize>,
        node: Option<&NodeRef>,
        notes: &Footnotes,
    ) -> Result<(), String> {
        let id = self.markers.len();
        if id >= MAX_MARKERS {
            return Err("This paragraph has too many inline marks to preview.".into());
        }
        let parent = open.last().copied();
        let mut style = parent.map_or_else(RunStyle::default, |p| self.markers[p].style.clone());
        let mut fixed_label = None;
        match tag {
            "strong" => style.bold = true,
            "em" => style.italic = true,
            "small" => style.small = true,
            "s" => style.strikethrough = true,
            "u" => style.underline = true,
            "sup" => {
                style.superscript = true;
                fixed_label = node.map(|n| normalize_text(&n.text_contents()));
            }
            "a" => {
                let node = node.ok_or(UNSUPPORTED)?;
                let attrs = node.as_element().ok_or(UNSUPPORTED)?.attributes.borrow();
                let href = attrs
                    .get("href")
                    .map(str::trim)
                    .filter(|v| v.len() <= 8192 && is_reader_href(v) && *v != "#")
                    .ok_or(UNSUPPORTED)?;
                if style.link.is_some() || node.text_contents().trim().is_empty() {
                    return Err(UNSUPPORTED.into());
                }
                if style.superscript
                    || attrs.get("role").is_some()
                    || attrs.get("epub:type").is_some()
                {
                    fixed_label = Some(normalize_text(&node.text_contents()));
                }
                style.link = Some(PreviewLink {
                    id,
                    href: href.into(),
                });
            }
            _ => unreachable!(),
        }
        if style.underline {
            fixed_label = node.map(NodeRef::text_contents);
        }
        self.markers.push(Marker {
            tag,
            parent,
            element: node.cloned(),
            direct_words: false,
            reciprocal_note: style
                .link
                .as_ref()
                .is_some_and(|l| notes.reciprocal(&l.href)),
            local_note: style
                .link
                .as_ref()
                .is_some_and(|l| notes.recognizes(&l.href)),
            style,
            fixed_label,
        });
        write!(self.input, "<{tag} data-pc=\"{id}\">").unwrap();
        open.push(id);
        Ok(())
    }
}
