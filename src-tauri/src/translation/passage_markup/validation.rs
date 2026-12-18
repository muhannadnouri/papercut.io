//! Check a model draft against the paragraph’s source markers before restoration.
#[cfg(test)]
use super::BAD_OUTPUT;
use super::{
    marker_id, push_run, Marker, ParagraphPlan, PreviewRun, RunStyle, ValidatedParagraph, MAX_BYTES,
};
use crate::document_uploads::normalize_text;
use unicode_segmentation::UnicodeSegmentation;

impl ParagraphPlan {
    /// Expose the plain-text fallback and restored runs to the markup regression tests.
    #[cfg(test)]
    pub(super) fn finish(&self, output: &str) -> Result<ValidatedParagraph, String> {
        let (mut preview, issue) = self.finish_prose(output).map_err(|check| {
            if check == "reference-label" {
                "The draft changed a protected reference label."
            } else {
                BAD_OUTPUT
            }
        })?;
        if issue.is_some() && self.markers.iter().any(|m| m.fixed_label.is_some()) {
            return Err("The draft could not preserve the paragraph’s reference markers.".into());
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

    pub(super) fn finish_prose(
        &self,
        output: &str,
    ) -> Result<(ValidatedParagraph, Option<&'static str>), &'static str> {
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
                    &[],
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
        let mut text_bytes = 0;
        let mut possessive_edges = Vec::new();
        let mut last_note = None;
        for n in body.descendants().skip(1) {
            if n.is_element() {
                let tag = n.tag_name().name();
                let supported = matches!(tag, "strong" | "em" | "a" | "sup" | "small" | "s" | "u");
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
                if self.manual_multiple_notes {
                    if marker.tag == "a" && last_note.replace(id).is_some_and(|prior| prior >= id) {
                        return Err("reference-order");
                    }
                    if let Some(name) = marker.review_name() {
                        if n.children().count() != 1 || n.text() != Some(name.as_str()) {
                            return Err("changed-name");
                        }
                        possessive_edges.push(text_bytes + name.len());
                    }
                }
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
                    let preserved = if marker.style.underline {
                        returned == *label
                    } else {
                        normalize_text(&returned) == *label
                    };
                    if !preserved {
                        return Err("reference-label");
                    }
                }
                seen[id] = true;
            } else if n.is_text() {
                text_bytes += n.text().unwrap_or_default().len();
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
        self.preview(translation, issue, &possessive_edges)
    }

    fn preview(
        &self,
        mut translation: Vec<PreviewRun>,
        issue: Option<&'static str>,
        possessive_edges: &[usize],
    ) -> Result<(ValidatedParagraph, Option<&'static str>), &'static str> {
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
                    self.source_language,
                    &[],
                ),
                linked_word_boundaries(
                    &plain,
                    &translation,
                    &self.markers,
                    false,
                    self.source_language.map(|_| "en"),
                    possessive_edges,
                ),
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
            ValidatedParagraph {
                #[cfg(test)]
                source: self.source.clone(),
                translation,
                #[cfg(test)]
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
        year: Option<&'a str>,
    },
    NumericNote {
        id: usize,
        value: NumericValue,
        period: bool,
    },
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum NumericValue {
    Integer(String),
    Clock(u8, u8),
}

/// Match the value immediately beside a verified note in its own locale. Repeated values
/// leave the note's attachment ambiguous even when both numbers are equal.
fn numeric_note_value(before: &str, after: &str, language: &str) -> Option<NumericValue> {
    use regex::Regex;
    use std::sync::LazyLock;
    static SPANISH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:(?P<h>[0-9]{1,2}):(?P<m>[0-9]{2})|[0-9]{1,3}(?:\.[0-9]{3})+|[0-9]+)")
            .unwrap()
    });
    static FRENCH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:(?P<h>[0-9]{1,2})(?:[ \x{a0}\x{202f}]*h[ \x{a0}\x{202f}]*|:)(?P<m>[0-9]{2})|[0-9]{1,3}(?:[\x{a0}\x{202f}][0-9]{3})+|[0-9]+)").unwrap()
    });
    static ENGLISH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:(?P<h>[0-9]{1,2}):(?P<m>[0-9]{2})|[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+)")
            .unwrap()
    });
    let pattern = match language {
        "es" => &SPANISH,
        "fr" => &FRENCH,
        "en" => &ENGLISH,
        _ => return None,
    };
    let values = |text: &str| {
        pattern
            .captures_iter(text)
            .filter_map(move |captures| {
                let span = captures.get(0)?;
                let prefix = &text[..span.start()];
                let suffix = &text[span.end()..];
                if !prefix.is_empty() && !prefix.ends_with(|c: char| c.is_whitespace() || c == '(')
                    || suffix
                        .starts_with(|c: char| c.is_alphanumeric() || matches!(c, ':' | '+' | '-'))
                    || suffix
                        .strip_prefix(['.', ',', ' ', '\u{a0}', '\u{202f}'])
                        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
                {
                    return None;
                }
                // A single Spanish dot can be a decimal point in technical prose.
                if language == "es" && span.as_str().matches('.').count() == 1 {
                    return None;
                }
                let value = if let Some(hours) = captures.name("h") {
                    let hour: u8 = hours.as_str().parse().ok()?;
                    let minute: u8 = captures.name("m")?.as_str().parse().ok()?;
                    if hour > 23 || minute > 59 {
                        return None;
                    }
                    NumericValue::Clock(hour, minute)
                } else {
                    let digits: String =
                        span.as_str().chars().filter(char::is_ascii_digit).collect();
                    NumericValue::Integer(digits)
                };
                Some((span.end(), value))
            })
            .collect::<Vec<_>>()
    };
    let mut preceding = values(before);
    let (end, value) = preceding.pop()?;
    if matches!(value, NumericValue::Clock(..))
        && after
            .trim_start()
            .split_whitespace()
            .next()
            .is_some_and(|word| {
                matches!(
                    word.trim_matches('.').to_ascii_lowercase().as_str(),
                    "am" | "pm" | "a.m" | "p.m"
                )
            })
    {
        return None;
    }
    if end != before.len()
        || preceding
            .iter()
            .chain(&values(after))
            .any(|(_, other)| other == &value)
    {
        return None;
    }
    Some(value)
}

// Compare protected intra-word boundaries by source marker identity. The prose
// preceding a footnote can change in English; the digits of a technical value cannot.
fn linked_word_boundaries<'a>(
    text: &'a str,
    runs: &[PreviewRun],
    markers: &[Marker],
    source: bool,
    language: Option<&str>,
    possessive_edges: &[usize],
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
        // Only the end of an individually verified name in a manual candidate
        // can touch the English suffix. Its owner and cited claim still need review.
        if matches!(suffix, "'s" | "’s")
            && right.style == RunStyle::default()
            && right.text.starts_with(suffix)
            && possessive_edges.contains(&offset)
        {
            continue;
        }
        if language == Some("fr")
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
                && word[prefix_len..] == right.text
                && right.text.bytes().all(|c| c.is_ascii_digit())
                && marker.local_note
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
                if marker.reciprocal_note
                    && word[..prefix_len]
                        .trim_end_matches('.')
                        .ends_with(|c: char| c.is_ascii_digit())
                {
                    if let Some(language) = language {
                        let before = &text[..offset];
                        let period = before.ends_with('.');
                        let numeric_prefix = before.strip_suffix('.').unwrap_or(before);
                        let value = numeric_note_value(
                            numeric_prefix,
                            &text[offset + right.text.len()..],
                            language,
                        )?;
                        boundaries.push(LinkedWordBoundary::NumericNote {
                            id: note.id,
                            value,
                            period,
                        });
                        continue;
                    }
                }
                let prefix = &word[..prefix_len];
                // Unicode joins a year, optional sentence period and note into one
                // word. Keep that exact year and punctuation attached on both sides.
                let year = if prefix.ends_with(char::is_alphabetic) {
                    None
                } else {
                    let digits = prefix.strip_suffix('.').unwrap_or(prefix);
                    let before = &text[..start];
                    if digits.len() != 4
                        || !digits.bytes().all(|b| b.is_ascii_digit())
                        || !(before.is_empty() || before.ends_with(char::is_whitespace))
                        || before.trim_end().ends_with(char::is_numeric)
                    {
                        return None;
                    }
                    Some(prefix)
                };
                boundaries.push(LinkedWordBoundary::Note { id: note.id, year });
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
