//! Source-owned inline formatting and links. Marker geometry can be checked mechanically;
//! whether the English words carry the same meaning still requires bilingual review.
use kuchikiki::NodeRef;

mod century;
mod footnotes;
pub(super) use footnotes::Footnotes;
mod planning;
mod quotation_emphasis;
pub(super) mod recovery;
mod restore;
mod validation;

#[cfg(test)]
use planning::{plan, plan_block};
pub(super) use planning::{plan_block_with_emphasis, source_emphasis};

const MAX_BYTES: usize = 32 * 1024;
#[cfg(test)]
const BAD_OUTPUT: &str = "The model did not return a readable single-paragraph draft.";

#[derive(Clone, Debug, PartialEq, Eq)]
struct PreviewRun {
    text: String,
    style: RunStyle,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RunStyle {
    bold: bool,
    italic: bool,
    small: bool,
    superscript: bool,
    strikethrough: bool,
    underline: bool,
    link: Option<PreviewLink>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PreviewLink {
    id: usize,
    href: String,
}

#[derive(Debug)]
struct ValidatedParagraph {
    #[cfg(test)]
    source: Vec<PreviewRun>,
    translation: Vec<PreviewRun>,
    #[cfg(test)]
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
    reciprocal_note: bool,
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
    #[cfg(test)]
    runs: Vec<PreviewRun>,
}

pub(super) struct ParagraphPlan {
    source_language: Option<&'static str>,
    manual_multiple_notes: bool,
    century: Option<century::Century>,
    backlink: Option<EdgeBacklink>,
    edge_destinations: [Option<NodeRef>; 2],
    input: String,
    source: Vec<PreviewRun>,
    model_runs: Vec<PreviewRun>,
    markers: Vec<Marker>,
    plain_words: bool,
}

impl ParagraphPlan {
    pub(super) fn with_source_language(mut self, language: &str) -> Self {
        self.source_language = match language {
            "fr" => Some("fr"),
            "es" => Some("es"),
            _ => None,
        };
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
