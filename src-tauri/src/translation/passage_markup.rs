//! Source-owned inline formatting and links. Marker geometry can be checked mechanically;
//! whether the English words carry the same meaning still requires bilingual review.
use super::html::parse_html_document;
use super::source::TranslationSourceDocument;
use crate::document_uploads::{is_reader_href, normalize_text};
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
    #[serde(flatten)]
    style: RunStyle,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
struct RunStyle {
    bold: bool,
    italic: bool,
    small: bool,
    superscript: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<PreviewLink>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct PreviewLink {
    id: usize,
    href: String,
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
    element: Option<NodeRef>,
    direct_words: bool,
    style: RunStyle,
    fixed_label: Option<String>,
}

const BACKLINK: &str = "a[role='doc-backlink']";
const REFERENCE_LABEL: &str = "The draft changed a protected reference label.";
const REFERENCE_MARKERS: &str = "The draft could not preserve the paragraph’s reference markers.";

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

/// A destination at a heading boundary has a known position even if English
/// rearranges every word. Interior destinations still require exact placement.
fn heading_destinations(node: &NodeRef) -> [Option<NodeRef>; 2] {
    if !node.as_element().is_some_and(|el| {
        matches!(
            el.name.local.as_ref(),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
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

struct EdgeBacklink {
    node: NodeRef,
    leading: bool,
    separated: bool,
    runs: Vec<PreviewRun>,
}

pub(super) struct ParagraphPlan {
    french_source: bool,
    century: Option<century::Century>,
    backlink: Option<EdgeBacklink>,
    heading_destinations: [Option<NodeRef>; 2],
    input: String,
    source: Vec<PreviewRun>,
    model_runs: Vec<PreviewRun>,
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
    plan_block(&node, Some(&selected))
}

/// Mutates only the planning DOM. The saved source remains intact on refusal.
pub(super) fn plan_block(node: &NodeRef, selected: Option<&str>) -> Result<ParagraphPlan, String> {
    plan_block_with_emphasis(node, selected, source_emphasis(node)?)
}

fn plan_block_with_emphasis(
    node: &NodeRef,
    selected: Option<&str>,
    (bold, italic): (bool, bool),
) -> Result<ParagraphPlan, String> {
    for line_break in node.select("br").expect("valid selector") {
        line_break.as_node().insert_before(NodeRef::new_text(" "));
    }
    let text = normalize_text(&node.text_contents());
    if text.len() > MAX_BYTES || text.is_empty() || selected.is_some_and(|s| s != text) {
        return Err(UNSUPPORTED.into());
    }
    let full = ParagraphPlan::from_node(node, &text, bold, italic)?;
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
        .map(|link| full.take_edge_backlink(node, link.as_node(), &text))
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
    let mut plan = ParagraphPlan::from_node(&node, &prose, bold, italic)?;
    plan.source = full.source;
    plan.backlink = backlink;
    Ok(plan)
}

/// A leading small-print label gives an interior break a source-owned anchor.
/// Ordinary prose wraps and trailing breaks have no such boundary in English.
fn label_separator(label: &NodeRef) -> Option<NodeRef> {
    let blank = |n: &NodeRef| n.as_text().is_some_and(|s| s.borrow().trim().is_empty());
    if label.as_element()?.name.local.as_ref() != "small"
        || !label.preceding_siblings().all(|n| blank(&n))
        || label.parent()?.as_element()?.name.local.as_ref() != "p"
    {
        return None;
    }
    let separator = label.following_siblings().find(|n| !blank(n))?;
    let el = separator.as_element()?;
    (el.name.local.as_ref() == "br"
        && el.attributes.borrow().map.is_empty()
        && separator
            .following_siblings()
            .any(|n| !n.text_contents().trim().is_empty()))
    .then(|| NodeRef::new_element(el.name.clone(), el.attributes.borrow().map.clone()))
}

fn source_emphasis(node: &NodeRef) -> Result<(bool, bool), String> {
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

fn push_run(runs: &mut Vec<PreviewRun>, text: &str, style: &RunStyle) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = runs.last_mut().filter(|last| last.style == *style) {
        last.text.push_str(text);
    } else {
        runs.push(PreviewRun {
            text: text.into(),
            style: style.clone(),
        });
    }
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
    pub(super) fn with_source_language(mut self, language: &str) -> Self {
        self.french_source = language == "fr";
        self
    }

    /// Only a single, source-owned arrow at a known edge can be placed without model help.
    fn take_edge_backlink(
        &self,
        node: &NodeRef,
        anchor: &NodeRef,
        text: &str,
    ) -> Result<EdgeBacklink, String> {
        let label = anchor.text_contents();
        let attrs = anchor.as_element().ok_or(UNSUPPORTED)?.attributes.borrow();
        if anchor.parent().as_ref() != Some(node)
            || !matches!(label.as_str(), "↩" | "↩︎" | "↩️")
            || !attrs.get("href").is_some_and(|href| {
                href.strip_prefix('#').is_some_and(|fragment| {
                    !fragment.is_empty() && !fragment.chars().any(char::is_whitespace)
                })
            })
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
        let id = self
            .markers
            .iter()
            .position(|m| m.element.as_ref() == Some(anchor))
            .ok_or(UNSUPPORTED)?;
        let mut runs: Vec<_> = self
            .source
            .iter()
            .filter(|run| run.style.link.as_ref().is_some_and(|link| link.id == id))
            .cloned()
            .collect();
        for run in &mut runs {
            // Reserve an ID outside the model's marker range for the restored link.
            run.style.link.as_mut().unwrap().id = MAX_MARKERS;
        }
        anchor.detach();
        Ok(EdgeBacklink {
            node: anchor.clone(),
            leading,
            separated,
            runs,
        })
    }

    fn from_node(node: &NodeRef, text: &str, bold: bool, italic: bool) -> Result<Self, String> {
        let mut plan = Self {
            french_source: false,
            century: None,
            backlink: None,
            heading_destinations: heading_destinations(node),
            input: String::from("<p>"),
            source: Vec::new(),
            model_runs: Vec::new(),
            markers: Vec::new(),
            plain_words: false,
        };
        let mut open = Vec::new();
        if bold {
            plan.open_mark("strong", &mut open, None)?;
        }
        if italic {
            plan.open_mark("em", &mut open, None)?;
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
                    #[cfg(test)]
                    "code" => "code",
                    "sup" => "sup",
                    "small" => "small",
                    _ => continue,
                };
                if start {
                    plan.open_mark(tag, &mut open, Some(&child))?;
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

    /// Send the model a local marker ID and keep its link destination, attributes and protected
    /// label here for validation and reconstruction when the English reply comes back.
    fn open_mark(
        &mut self,
        tag: &'static str,
        open: &mut Vec<usize>,
        node: Option<&NodeRef>,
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
            #[cfg(test)]
            "code" => fixed_label = node.map(|n| n.text_contents()),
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
        self.markers.push(Marker {
            tag,
            parent,
            element: node.cloned(),
            direct_words: false,
            style,
            fixed_label,
        });
        write!(self.input, "<{tag} data-pc=\"{id}\">").unwrap();
        open.push(id);
        Ok(())
    }

    pub(super) fn model_input(&self) -> &str {
        &self.input
    }

    /// A preview may show plain text if ordinary emphasis was lost. A changed protected label
    /// invalidates the draft, and saving a block requires all its markers to survive.
    pub(super) fn finish(&self, output: &str) -> Result<ParagraphPreview, String> {
        let (mut preview, issue) = self.finish_prose(output).map_err(|check| {
            if check == "reference-label" {
                REFERENCE_LABEL
            } else {
                BAD_OUTPUT
            }
        })?;
        if issue.is_some() && self.markers.iter().any(|m| m.fixed_label.is_some()) {
            return Err(REFERENCE_MARKERS.into());
        }
        if let Some(link) = &self.backlink {
            let mut edge = link.runs.clone();
            if link.leading {
                if link.separated {
                    edge.push(PreviewRun {
                        text: " ".into(),
                        style: RunStyle::default(),
                    });
                }
                edge.append(&mut preview.translation);
                preview.translation = edge;
            } else {
                if link.separated {
                    push_run(&mut preview.translation, " ", &RunStyle::default());
                }
                preview.translation.append(&mut edge);
            }
        }
        Ok(preview)
    }

    fn finish_prose(
        &self,
        output: &str,
    ) -> Result<(ParagraphPreview, Option<&'static str>), &'static str> {
        let output = output.trim();
        if output.is_empty() {
            return Err("empty-output");
        }
        if output.len() > MAX_BYTES {
            return Err("byte-limit");
        }
        if output.contains("```") {
            return Err("code-fence");
        }
        if output.contains("<!") || output.contains("<?") {
            return Err("xml-declaration-or-directive");
        }
        if output
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
        {
            return Err("control-character");
        }
        if output.lines().any(|line| line.trim().is_empty()) {
            return Err("blank-line");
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
                        style: RunStyle::default(),
                    }],
                    (!self.markers.is_empty()).then_some("format-missing-marker"),
                );
            }
            // Parser messages may quote draft text. Only fixed categories are safe to log.
            Err(error) => {
                return Err(match error {
                    roxmltree::Error::UnexpectedCloseTag(_, _, _) => "xml-mismatched-tags",
                    roxmltree::Error::MalformedEntityReference(_) => "xml-malformed-entity",
                    roxmltree::Error::UnknownEntityReference(_, _) => "xml-unknown-entity",
                    roxmltree::Error::DuplicatedAttribute(_, _) => "xml-duplicate-attribute",
                    roxmltree::Error::InvalidChar2("a quote", _, _) => "xml-unquoted-attribute",
                    roxmltree::Error::InvalidChar(b'=', _, _) => "xml-missing-equals",
                    roxmltree::Error::InvalidChar(b'>', _, _) => "xml-unclosed-tag",
                    roxmltree::Error::InvalidChar2("a whitespace", _, _) => {
                        "xml-missing-tag-whitespace"
                    }
                    roxmltree::Error::InvalidChar(b'\'' | b'"', _, _) => {
                        "xml-unclosed-attribute-value"
                    }
                    roxmltree::Error::InvalidChar(_, _, _)
                    | roxmltree::Error::InvalidChar2(_, _, _) => "xml-unexpected-character",
                    roxmltree::Error::InvalidAttributeValue(_) => "xml-invalid-attribute",
                    roxmltree::Error::InvalidName(_) => "xml-invalid-name",
                    roxmltree::Error::UnknownToken(_) => "xml-unknown-token",
                    roxmltree::Error::UnexpectedEndOfStream
                    | roxmltree::Error::UnclosedRootNode => "xml-incomplete",
                    roxmltree::Error::UnknownNamespace(_, _) => "xml-unknown-namespace",
                    roxmltree::Error::NodesLimitReached => "xml-node-limit",
                    _ => "xml-parse",
                })
            }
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
                return Err("paragraph-envelope");
            }
            p
        } else {
            envelope
        };
        let mut seen = vec![false; self.markers.len()];
        let mut issue = None;
        let mut translation = Vec::new();
        for n in body.descendants().skip(1) {
            if n.is_element() {
                let tag = n.tag_name().name();
                let supported = match tag {
                    "strong" | "em" | "a" | "sup" | "small" => true,
                    #[cfg(test)]
                    "code" => self.markers.iter().any(|m| m.tag == "code"),
                    _ => false,
                };
                if !supported
                    || n.namespaces().len() != 0
                    || n.attributes()
                        .any(|a| a.namespace().is_some() || a.name() != "data-pc")
                {
                    return Err("unexpected-element-or-attribute");
                }
                let Some(id) = marker_id(n).filter(|&id| id < self.markers.len()) else {
                    issue.get_or_insert("format-unknown-marker");
                    continue;
                };
                let marker = &self.markers[id];
                let parent = n.parent_element().filter(|&p| p != body);
                // Report one structural cause per rejected draft. More specific marker errors
                // take priority over their downstream effects on surrounding text.
                let problem = if seen[id] {
                    Some("format-duplicate-marker")
                } else if marker.tag != tag {
                    Some("format-marker-tag")
                } else if marker.parent != parent.and_then(marker_id)
                    || parent.is_some() != marker.parent.is_some()
                {
                    Some("format-marker-parent")
                } else if !n
                    .children()
                    .any(|c| c.is_element() || c.text().is_some_and(|text| !text.trim().is_empty()))
                {
                    Some("format-empty-marker")
                } else if marker.direct_words != direct_words(n) {
                    Some("format-marker-text")
                } else {
                    None
                };
                issue = issue.or(problem);
                if let Some(label) = &marker.fixed_label {
                    let returned: String = n
                        .descendants()
                        .filter(|c| c.is_text())
                        .filter_map(|c| c.text())
                        .collect();
                    if normalize_text(&returned) != *label {
                        return Err("reference-label");
                    }
                }
                seen[id] = true;
            } else if n.is_text() {
                let owner = n
                    .parent_element()
                    .and_then(marker_id)
                    .and_then(|id| self.markers.get(id));
                push_run(
                    &mut translation,
                    n.text().unwrap_or_default(),
                    owner.map_or(&RunStyle::default(), |m| &m.style),
                );
            } else {
                return Err("non-text-node");
            }
        }
        let issue = issue
            .or_else(|| seen.contains(&false).then_some("format-missing-marker"))
            .or_else(|| (direct_words(body) != self.plain_words).then_some("format-plain-text"));
        self.preview(translation, issue)
    }

    /// IDs on flattened spans, page anchors or French ordinal suffixes can
    /// be cross-reference destinations. Keep the original if any would vanish.
    pub(super) fn keeps_destinations(&self, target: &NodeRef) -> bool {
        let mut restored = std::collections::BTreeMap::new();
        for el in self
            .markers
            .iter()
            .filter_map(|m| m.element.as_ref())
            .cloned()
            .chain(self.heading_destinations.iter().flatten().cloned())
            .chain(
                self.backlink
                    .iter()
                    .flat_map(|b| b.node.inclusive_descendants()),
            )
            .filter_map(|n| n.into_element_ref())
        {
            for key in ["id", "name"] {
                if let Some(value) = el.attributes.borrow().get(key) {
                    *restored.entry((key, value.to_owned())).or_insert(0usize) += 1;
                }
            }
        }
        for el in target.descendants().filter_map(|n| n.into_element_ref()) {
            for key in ["id", "name"] {
                if let Some(value) = el.attributes.borrow().get(key) {
                    match restored.get_mut(&(key, value.to_owned())) {
                        Some(count) if *count > 0 => *count -= 1,
                        _ => return false,
                    }
                }
            }
        }
        true
    }

    /// Only validated text enters the saved reader. Restore element names and
    /// attributes from the source so model output cannot invent a URL or ID.
    pub(super) fn replace_block(&self, target: &NodeRef, output: &str) -> Result<(), &'static str> {
        let strict = self.finish_prose(output);
        // Hy can put prose immediately after "<p ". Only replace that one ASCII
        // space, then run the entire strict parser and marker validation again.
        let repaired;
        let prose_opener = || {
            let body = output.strip_prefix("<p ")?.strip_suffix("</p>")?;
            let (word, _) = body.split_once(' ')?;
            (word.starts_with(|c: char| c.is_ascii_uppercase())
                && word.bytes().all(|b| b.is_ascii_alphabetic())
                && !body.split('<').next()?.contains(['=', '>']))
            .then_some(())
        };
        let (output, checked) =
            if matches!(strict, Err("xml-missing-equals")) && prose_opener().is_some() {
                repaired = output.replacen("<p ", "<p>", 1);
                (repaired.as_str(), self.finish_prose(&repaired))
            } else {
                (output, strict)
            };
        let (preview, issue) = checked.map_err(|reason| {
            if reason == "reference-label" {
                "reference-label"
            } else {
                // The replay can identify the failed check without logging any model text.
                #[cfg(test)]
                eprintln!("draft_check={reason}");
                "invalid-draft"
            }
        })?;
        if let Some(issue) = issue {
            return Err(issue);
        }
        let fragment = NodeRef::new_document();
        if self.markers.is_empty() {
            for run in preview.translation {
                fragment.append(NodeRef::new_text(run.text));
            }
        } else {
            let xml = format!("<envelope>{output}</envelope>");
            let doc = roxmltree::Document::parse(&xml).map_err(|_| "invalid-draft")?;
            fn append(plan: &ParagraphPlan, parent: &NodeRef, n: roxmltree::Node) {
                if let Some(text) = n.text().filter(|_| n.is_text()) {
                    parent.append(NodeRef::new_text(text));
                    return;
                }
                let source = marker_id(n).and_then(|id| plan.markers[id].element.as_ref());
                let shell = source.and_then(|node| node.as_element()).map(|el| {
                    NodeRef::new_element(el.name.clone(), el.attributes.borrow().map.clone())
                });
                for child in n.children() {
                    append(plan, shell.as_ref().unwrap_or(parent), child);
                }
                if let Some(shell) = shell {
                    parent.append(shell);
                    if let Some(separator) = source.and_then(label_separator) {
                        parent.append(separator);
                    }
                }
            }
            append(self, &fragment, doc.root_element());
        }
        if let Some(link) = &self.backlink {
            let anchor = target
                .select_first(BACKLINK)
                .map_err(|_| "reference-label")?;
            if link.leading {
                if link.separated {
                    fragment.prepend(NodeRef::new_text(" "));
                }
                fragment.prepend(anchor.as_node().clone());
            } else {
                if link.separated {
                    fragment.append(NodeRef::new_text(" "));
                }
                fragment.append(anchor.as_node().clone());
            }
        }
        for (edge, anchor) in self.heading_destinations.iter().enumerate() {
            if let Some(el) = anchor.as_ref().and_then(|node| node.as_element()) {
                let shell =
                    NodeRef::new_element(el.name.clone(), el.attributes.borrow().map.clone());
                if edge == 0 {
                    fragment.prepend(shell);
                } else {
                    fragment.append(shell);
                }
            }
        }
        for child in target.children() {
            child.detach();
        }
        for child in fragment.children() {
            target.append(child);
        }
        Ok(())
    }

    fn preview(
        &self,
        mut translation: Vec<PreviewRun>,
        issue: Option<&'static str>,
    ) -> Result<(ParagraphPreview, Option<&'static str>), &'static str> {
        let plain: String = translation.iter().map(|r| r.text.as_str()).collect();
        if plain.trim().is_empty()
            || ((self.plain_words || self.markers.iter().any(|m| m.direct_words))
                && !plain.chars().any(char::is_alphanumeric))
        {
            return Err("no-readable-text");
        }
        let original: String = self
            .model_runs
            .iter()
            .map(|run| run.text.as_str())
            .collect();
        if self
            .century
            .as_ref()
            .is_some_and(|c| !c.preserved(&plain, &translation))
        {
            return Err("reference-label");
        }
        if self.backlink.is_some() && plain.matches('↩').count() != original.matches('↩').count()
        {
            return Err("reference-label");
        }
        let issue = issue.or_else(|| {
            match (
                linked_word_boundaries(
                    &original,
                    &self.model_runs,
                    &self.markers,
                    true,
                    self.french_source,
                ),
                linked_word_boundaries(&plain, &translation, &self.markers, false, false),
            ) {
                (None, _) => Some("format-source-word-boundary"),
                (_, None) => Some("format-target-word-boundary"),
                (Some(source), Some(target)) if source != target => Some("format-linked-symbol"),
                _ => None,
            }
        });
        if issue.is_some() {
            translation = vec![PreviewRun {
                text: plain,
                style: RunStyle::default(),
            }];
        }
        Ok((
            ParagraphPreview {
                source: self.source.clone(),
                translation,
                formatting_preserved: issue.is_none(),
            },
            issue,
        ))
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum LinkedWordBoundary<'a> {
    Symbol {
        id: usize,
        word: &'a str,
        prefix_len: usize,
    },
    Note {
        id: usize,
    },
}

// Compare protected intra-word boundaries by source marker identity. The prose
// preceding a footnote can change in English; the digits of a technical value cannot.
fn linked_word_boundaries<'a>(
    text: &'a str,
    runs: &[PreviewRun],
    markers: &[Marker],
    source: bool,
    french_source: bool,
) -> Option<Vec<LinkedWordBoundary<'a>>> {
    let mut words = text.split_word_bound_indices().peekable();
    let mut offset = 0;
    let mut boundaries = Vec::new();
    for pair in runs.windows(2) {
        let left = &pair[0];
        offset += left.text.len();
        while words
            .next_if(|(start, word)| start + word.len() <= offset)
            .is_some()
        {}
        let &(start, word) = words.peek()?;
        if start == offset {
            continue;
        }
        let prefix_len = offset - start;
        let right = &pair[1];
        // French elides articles and prepositions outside ordinary linked nouns.
        // Require the entire following word in the link; the English edge is checked independently.
        let suffix = &word[prefix_len..];
        if french_source
            && matches!(
                &word[..prefix_len],
                "l’" | "l'" | "L’" | "L'" | "d’" | "d'" | "D’" | "D'"
            )
            && left.style == RunStyle::default()
            && !right.style.superscript
            && !right.style.small
            && right
                .style
                .link
                .as_ref()
                .is_some_and(|link| markers[link.id].fixed_label.is_none())
            && suffix.starts_with(char::is_lowercase)
            && suffix.chars().all(char::is_alphabetic)
            && right.text.starts_with(suffix)
        {
            continue;
        }
        // French l’ can stay outside a styled or linked proper name even though
        // Unicode treats the article and name as one word. English is checked separately.
        if source
            && matches!(&word[..prefix_len], "l’" | "l'" | "L’" | "L'")
            && left.style == RunStyle::default()
            && (right.style.italic
                || (!right.style.small
                    && !right.style.superscript
                    && right
                        .style
                        .link
                        .as_ref()
                        .is_some_and(|link| markers[link.id].fixed_label.is_none())))
            && word[prefix_len..].starts_with(char::is_uppercase)
        {
            continue;
        }
        // Unicode groups a word and an attached superscript numeral together.
        // Require the complete suffix to be a source-owned, protected note,
        // so an exponent, model-inserted link, or note inside a word cannot qualify.
        if let Some(note) = &right.style.link {
            let marker = &markers[note.id];
            if right.style.superscript
                && word[..prefix_len].ends_with(char::is_alphabetic)
                && word[prefix_len..] == right.text
                && right.text.bytes().all(|c| c.is_ascii_digit())
                && note.href.starts_with('#')
                && marker.fixed_label.as_deref() == Some(right.text.as_str())
                && marker
                    .element
                    .as_ref()
                    .and_then(|node| node.as_element())
                    .is_some_and(|el| {
                        let attrs = el.attributes.borrow();
                        attrs.get("role") == Some("doc-noteref")
                            || attrs.get("epub:type") == Some("noteref")
                    })
            {
                boundaries.push(LinkedWordBoundary::Note { id: note.id });
                continue;
            }
        }
        let link = left.style.link.as_ref()?;
        if pair[1].style != RunStyle::default()
            || left.text != word[..prefix_len]
            || !left.text.bytes().all(|c| c.is_ascii_alphabetic())
            || !word[prefix_len..].bytes().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        boundaries.push(LinkedWordBoundary::Symbol {
            id: link.id,
            word,
            prefix_len,
        });
    }
    boundaries.sort_unstable();
    Some(boundaries)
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

mod century;
pub(super) mod recovery;

#[cfg(test)]
mod source_examples;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod literal_trial;
