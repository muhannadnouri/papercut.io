//! Source-owned inline formatting and links. Marker geometry can be checked mechanically;
//! whether the English words carry the same meaning still requires bilingual review.
use kuchikiki::NodeRef;
use serde::Serialize;

mod century;
mod footnotes;
pub(super) use footnotes::Footnotes;
mod planning;
pub(super) mod recovery;
mod quotation_emphasis;
mod restore;
mod validation;

#[cfg(test)]
use planning::plan_block;
pub(super) use planning::{plan, plan_block_with_emphasis, source_emphasis};

const MAX_BYTES: usize = 32 * 1024;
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
    strikethrough: bool,
    underline: bool,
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
    local_note: bool,
}

impl Marker {
    // A conservative identity check for manual review. Translated phrases and
    // multi-word spans cannot qualify a paragraph for the possessive exception.
    fn review_name(&self) -> Option<String> {
        if self.parent.is_some() || !matches!(self.tag, "em" | "strong") {
            return None;
        }
        let name = self.element.as_ref()?.text_contents();
        (name.starts_with(char::is_uppercase) && name.chars().all(char::is_alphabetic))
            .then_some(name)
    }
}

const BACKLINK: &str = "a[role='doc-backlink']";

struct EdgeBacklink {
    node: NodeRef,
    leading: bool,
    separated: bool,
    runs: Vec<PreviewRun>,
}

pub(super) struct ParagraphPlan {
    french_source: bool,
    manual_multiple_notes: bool,
    century: Option<century::Century>,
    backlink: Option<EdgeBacklink>,
    heading_destinations: [Option<NodeRef>; 2],
    input: String,
    source: Vec<PreviewRun>,
    model_runs: Vec<PreviewRun>,
    markers: Vec<Marker>,
    plain_words: bool,
}

impl ParagraphPlan {
    pub(super) fn with_source_language(mut self, language: &str) -> Self {
        self.french_source = language == "fr";
        self
    }

    pub(super) fn model_input(&self) -> &str {
        &self.input
    }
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

fn marker_id(n: roxmltree::Node<'_, '_>) -> Option<usize> {
    let raw = n.attribute("data-pc")?;
    let id: usize = raw.parse().ok()?;
    (id.to_string() == raw).then_some(id)
}

#[cfg(test)]
#[path = "../tests/markup_preservation.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/quotation_emphasis.rs"]
mod quotation_emphasis_tests;

#[cfg(test)]
#[path = "../tests/footnote_opener.rs"]
mod footnote_opener_tests;
