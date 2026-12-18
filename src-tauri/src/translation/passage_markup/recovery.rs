//! Stage smaller translations away from the saved reader until every group validates.
use super::planning::{plan_block_with_emphasis, source_emphasis};
use super::{Footnotes, MAX_BYTES};
use crate::translation::inference::{GenerationLimit, PassageDraft};
use crate::translation::retry_plan::RetryScope;
use kuchikiki::NodeRef;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

const MAX_GROUPS: usize = 12;
const MAX_WORDS: usize = 140;
pub(in crate::translation) const MAX_INTACT_WORDS: usize = 190;

pub(in crate::translation) fn limit_reason(limit: GenerationLimit) -> &'static str {
    match limit {
        GenerationLimit::InputContextLimit => "input-limit",
        GenerationLimit::OutputTokenLimit => "output-limit",
        GenerationLimit::TimedOut => "timed-out",
        GenerationLimit::InvalidOutput => "invalid-draft",
    }
}

pub(in crate::translation) fn copy_tree(node: &NodeRef) -> NodeRef {
    let copy = NodeRef::new(node.data().clone());
    for child in node.children() {
        copy.append(copy_tree(&child));
    }
    copy
}

/// Recheck a legacy saved block without passing its review label to Hy.
pub(in crate::translation) fn supported_saved_inline(saved: &NodeRef, notes: &Footnotes) -> bool {
    let Some((node, _ancestors)) = saved_source_copy(saved) else {
        return false;
    };
    source_emphasis(&node)
        .and_then(|e| plan_block_with_emphasis(&node, None, e, notes))
        .is_ok_and(|plan| plan.keeps_destinations(saved))
}

// Keep the ancestor shells alive while checking inherited reader restrictions.
fn saved_source_copy(saved: &NodeRef) -> Option<(NodeRef, NodeRef)> {
    let node = copy_tree(saved);
    let Some(label) = node.first_child() else {
        return None;
    };
    if !label.as_element().is_some_and(|e| {
        e.attributes
            .borrow()
            .get("data-papercut-translation-review")
            == Some("label")
    }) {
        return None;
    }
    label.detach();
    node.as_element()
        .unwrap()
        .attributes
        .borrow_mut()
        .remove("data-papercut-translation-review");
    // Preserve the inherited protection and formatting of the saved reader.
    let mut root = node.clone();
    for ancestor in saved.ancestors().filter(|n| n.as_element().is_some()) {
        let shell = NodeRef::new(ancestor.data().clone());
        shell.append(root);
        root = shell;
    }
    Some((node, root))
}

/// Newly supported markup never reached inference in the original job. Plan
/// from a copy because preparing an edge backlink detaches it from that DOM.
pub(in crate::translation) fn first_supported_attempt(
    notes: &Footnotes,
    target: &NodeRef,
    language: &str,
    generate: &mut impl FnMut(&str) -> Result<PassageDraft, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let Ok(emphasis) = source_emphasis(target) else {
        return Ok(None);
    };
    let Ok(plan) = plan_block_with_emphasis(&copy_tree(target), None, emphasis, notes) else {
        return Ok(None);
    };
    if !plan.keeps_destinations(target) {
        return Ok(None);
    }
    Ok(Some(translate_group(
        target,
        &plan.with_source_language(language),
        generate,
    )?))
}

fn ends_sentence(sentence: &str, language: &str) -> bool {
    let sentence = sentence.trim_end_matches(['”', '»', '"', '’', ')']);
    if sentence.ends_with(['!', '?']) {
        return true;
    }
    let Some(stem) = sentence.strip_suffix('.') else {
        return false;
    };
    ends_in_full_word(stem, language)
}

// Unicode may put a boundary after "p." inside the citation. Inspect the
// original prefix at the proposed cut so the opening parenthesis is available.
fn ends_in_page_citation(prefix: &str, language: &str) -> bool {
    let Some((_, citation)) = prefix.strip_suffix(").").and_then(|s| s.rsplit_once('(')) else {
        return false;
    };
    static CITATION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"\A(?:[^()\r\n]+,[\p{Zs}\t]*)?(p|pp|pág|págs)\.[\p{Zs}\t]+[0-9]+(?:[-–][0-9]+)?\z",
        )
        .expect("static page citation regex")
    });
    CITATION.captures(citation).is_some_and(|m| match language {
        "es" => true,
        "fr" => matches!(&m[1], "p" | "pp"),
        _ => false,
    })
}

fn ends_in_full_word(stem: &str, language: &str) -> bool {
    let last = stem.split_whitespace().last().unwrap_or_default();
    // A lexical compound can close a sentence. Keep initials, codes and
    // abbreviated suffixes subject to the same conservative period checks.
    let last = match last.split_once('-') {
        Some((prefix, suffix))
            if prefix.chars().count() >= 2
                && prefix.chars().all(char::is_alphabetic)
                && prefix.chars().any(char::is_lowercase) =>
        {
            suffix
        }
        _ => last,
    };
    // Initials, common titles, dotted abbreviations, ellipses and numbers
    // often precede a capital without ending the sentence.
    last.chars().count() >= 4
        && last.chars().all(char::is_alphabetic)
        && last.chars().any(char::is_lowercase)
        && !matches!(
            (language, last.to_lowercase().as_str()),
            (
                "fr",
                "mlle" | "mmes" | "mlles" | "prof" | "chap" | "ibid" | "exem"
            ) | (
                "es",
                "sres"
                    | "sras"
                    | "srta"
                    | "srtas"
                    | "prof"
                    | "págs"
                    | "aprox"
                    | "atte"
                    | "dpto"
                    | "ejem"
            )
        )
}

/// A linked note is transparent only for deciding whether the preceding word
/// can end a sentence. Its subtree, label and period stay in the first group.
fn ends_at_note(
    notes: &Footnotes,
    sentence: &str,
    end: usize,
    children: &[(Range<usize>, NodeRef)],
    language: &str,
) -> bool {
    let Some(stem) = sentence.strip_suffix('.') else {
        return false;
    };
    let word = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    if word.len() == stem.len() {
        return false;
    }
    let last = word.split_whitespace().last().unwrap_or_default();
    // A single quoted word carries both delimiters. In a longer quotation
    // only the closing delimiter touches its final word.
    let last = [('«', '»'), ('“', '”'), ('"', '"')]
        .into_iter()
        .find_map(|(open, close)| {
            let unquoted = last.strip_suffix(close)?;
            Some(unquoted.strip_prefix(open).unwrap_or(unquoted))
        })
        .unwrap_or(last);
    if !ends_in_full_word(last, language) {
        return false;
    }
    let note_end = end - 1;
    let note_start = note_end - (stem.len() - word.len());
    let Some((_, node)) = children
        .iter()
        .find(|(r, _)| r.start == note_start && r.end == note_end)
    else {
        return false;
    };
    let Some(inner) = node.first_child().filter(|n| n.next_sibling().is_none()) else {
        return false;
    };
    let tag = |n: &NodeRef| n.as_element().map(|e| e.name.local.clone());
    let anchor = match (tag(node).as_deref(), tag(&inner).as_deref()) {
        (Some("sup"), Some("a")) => &inner,
        (Some("a"), Some("sup")) => node,
        _ => return false,
    };
    let attrs = anchor.as_element().unwrap().attributes.borrow();
    (attrs.get("role") == Some("doc-noteref") || attrs.get("epub:type") == Some("noteref"))
        && attrs.get("href").is_some_and(|h| notes.recognizes(h))
}

// A parenthesis can introduce an inline aside. Only admit a new cut before
// a complete, capitalized Unicode sentence enclosed by its own parentheses.
fn starts_sentence(text: &str, language: &str) -> bool {
    let capitalized = |s: &str| {
        s.trim_start_matches(['«', '“', '"', '¿', '¡'])
            .starts_with(char::is_uppercase)
    };
    if !text.starts_with('(') {
        return capitalized(text);
    }
    let sentence = text.split_sentence_bounds().next().unwrap_or_default();
    let Some(inner) = sentence
        .trim_end()
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
    else {
        return false;
    };
    let following = text[sentence.len()..].trim_start();
    capitalized(inner)
        && !inner.contains(['(', ')'])
        && ends_sentence(inner, language)
        && (following.is_empty() || capitalized(following))
}

fn groups(notes: &Footnotes, target: &NodeRef, language: &str) -> Option<Vec<(NodeRef, String)>> {
    groups_with_limit(notes, target, language, MAX_INTACT_WORDS)
}

fn groups_with_limit(
    notes: &Footnotes,
    target: &NodeRef,
    language: &str,
    ceiling: usize,
) -> Option<Vec<(NodeRef, String)>> {
    // Existing planning flattens line breaks and editorial labels. They have
    // no reliable translated location within a recovered group.
    if target.select_first("br, span.linenum").is_ok() {
        return None;
    }
    let mut text = String::new();
    let mut children = Vec::new();
    for child in target.children() {
        let start = text.len();
        text.push_str(&child.text_contents());
        if text.len() > MAX_BYTES || start == text.len() {
            return None;
        }
        children.push((start..text.len(), child));
    }
    let words = text.split_whitespace().count();
    if words < 2 || words > MAX_GROUPS * MAX_WORDS {
        return None;
    }
    let mut cuts = Vec::new();
    for (start, sentence) in text.split_sentence_bound_indices() {
        // Unicode sentence segmentation stops at a newline, even when more
        // whitespace follows. Retain that entire gap with its source parent.
        let end = text.len() - text[start + sentence.len()..].trim_start().len();
        let before = sentence.trim_end();
        let gap = start + before.len()..end;
        if end < text.len()
            && !gap.is_empty()
            && (ends_sentence(before, language)
                || ends_in_page_citation(&text[..gap.start], language)
                || ends_at_note(notes, before, gap.start, &children, language))
            && starts_sentence(&text[end..], language)
            && children
                .iter()
                .any(|(r, n)| n.as_text().is_some() && r.start <= gap.start && gap.end <= r.end)
        {
            cuts.push(gap);
        }
    }

    let mut ranges: Vec<(Range<usize>, &str)> = Vec::new();
    let mut start = 0;
    let mut remaining = words;
    let mut used_intact = false;
    loop {
        if ranges.len() + 1 >= MAX_GROUPS {
            return None;
        }
        let available = MAX_GROUPS - ranges.len();
        let goal = remaining.div_ceil(remaining.div_ceil(110).clamp(2, available));
        let candidates = cuts
            .iter()
            .filter(|gap| gap.start > start)
            .map(|gap| (gap, text[start..gap.start].split_whitespace().count()))
            .take_while(|(_, count)| *count <= MAX_WORDS);
        let selected = candidates.min_by_key(|(_, count)| count.abs_diff(goal));
        let selected = if selected.is_none() && !used_intact && remaining > MAX_WORDS {
            // No eligible cut within budget: take only the indivisible run, once.
            used_intact = true;
            match cuts.iter().find(|gap| gap.start > start) {
                Some(gap) => Some((gap, text[start..gap.start].split_whitespace().count())),
                None if start > 0 && remaining <= ceiling => break,
                None => return None, // identical to the original whole-paragraph request
            }
        } else {
            selected
        };
        let (cut, count) = selected?;
        if count > ceiling {
            return None;
        }
        ranges.push((start..cut.start, &text[cut.clone()]));
        start = cut.end;
        remaining -= count;
        if remaining <= MAX_WORDS {
            break;
        }
    }
    ranges.push((start..text.len(), ""));
    let mut groups = Vec::new();
    for (range, separator) in ranges {
        let group = NodeRef::new(target.data().clone());
        for (child_range, node) in &children {
            let left = range.start.max(child_range.start);
            let right = range.end.min(child_range.end);
            if left >= right {
                continue;
            }
            if left == child_range.start && right == child_range.end {
                group.append(copy_tree(node));
            } else if node.as_text().is_some() {
                group.append(NodeRef::new_text(&text[left..right]));
            } else {
                return None;
            }
        }
        groups.push((group, separator.to_owned()));
    }
    Some(groups)
}

/// Use ordinary sentence cuts first. A recovery attempt can
/// admit one indivisible run, with its actual prompt checked before generation.
#[cfg(test)]
pub(in crate::translation) fn retry_paragraph(
    target: &NodeRef,
    lang: &str,
    fits: &dyn Fn(&str) -> Result<bool, String>,
    mut generate: impl FnMut(&str) -> Result<PassageDraft, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let Ok(emphasis) = source_emphasis(target) else {
        return Ok(None);
    };
    translate_groups(
        &Footnotes::default(),
        target,
        lang,
        emphasis,
        fits,
        &mut generate,
    )
}

#[cfg(test)]
pub(in crate::translation) fn recover_paragraph(
    target: &NodeRef,
    language: &str,
    retry_invalid_whole: bool,
    fits: &dyn Fn(&str) -> Result<bool, String>,
    generate: impl FnMut(&str) -> Result<PassageDraft, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    recover_with_notes(
        &Footnotes::default(),
        target,
        language,
        retry_invalid_whole,
        fits,
        generate,
    )
}

// A plain-text emphasis span may end partway through a word. Leave that
// whole word plain for review while keeping any preceding styled words.
fn relax_split_word(node: &NodeRef) -> bool {
    let Some(next) = node.next_sibling() else {
        return false;
    };
    if !next
        .as_text()
        .is_some_and(|s| s.borrow().starts_with(char::is_alphabetic))
    {
        return false;
    }
    let Some(child) = node.first_child().filter(|n| n.next_sibling().is_none()) else {
        return false;
    };
    let Some(text) = child.as_text() else {
        return false;
    };
    let mut text = text.borrow_mut();
    let Some((start, tail)) = text.split_word_bound_indices().next_back() else {
        return false;
    };
    if !tail.chars().all(char::is_alphabetic) {
        return false;
    }
    let tail = text.split_off(start);
    node.insert_after(NodeRef::new_text(tail));
    if text.is_empty() {
        node.detach();
    }
    true
}

/// Preserve exact formatting whenever possible. A saved invalid draft may also
/// qualify for the existing one-shot intact retry before loosening emphasis.
pub(in crate::translation) fn recover_with_notes(
    notes: &Footnotes,
    target: &NodeRef,
    language: &str,
    retry_invalid_whole: bool,
    fits: &dyn Fn(&str) -> Result<bool, String>,
    mut generate: impl FnMut(&str) -> Result<PassageDraft, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let Ok(emphasis) = source_emphasis(target) else {
        return Ok(None);
    };
    let mut exact = translate_groups(notes, target, language, emphasis, fits, &mut generate)?;
    if exact.is_none()
        && retry_invalid_whole
        && target.text_contents().split_whitespace().count() <= MAX_INTACT_WORDS
    {
        if let Ok(plan) = plan_block_with_emphasis(&copy_tree(target), None, emphasis, notes) {
            if plan.keeps_destinations(target) && fits(plan.model_input())? {
                exact = Some(translate_group(
                    target,
                    &plan.with_source_language(language),
                    &mut generate,
                )?);
            }
        }
    }
    if matches!(exact, Some(Ok(()) | Err("timed-out")))
        || !target
            .as_element()
            .is_some_and(|el| matches!(el.name.local.as_ref(), "p" | "blockquote"))
    {
        return Ok(exact);
    }
    // Only a rejected source boundary can benefit from moving an emphasis edge.
    // Keep the broader review available if the narrower attempt cannot be saved.
    let split_boundary = exact == Some(Err("format-source-word-boundary"));
    for selective in [true, false] {
        if selective && !split_boundary {
            continue;
        }
        let candidate = copy_tree(target);
        let removable: Vec<_> = candidate
            .select("em,strong,i,b")
            .expect("static selector")
            .filter(|el| el.attributes.borrow().map.is_empty())
            .collect();
        if removable.is_empty() {
            break;
        }
        if selective {
            let mut changed = false;
            for mark in removable {
                changed |= relax_split_word(mark.as_node());
            }
            if !changed || candidate.select_first("em,strong,i,b").is_err() {
                continue;
            }
        } else {
            for mark in removable {
                let node = mark.as_node();
                for child in node.children() {
                    node.insert_before(child);
                }
                node.detach();
            }
        }
        if candidate.text_contents() != target.text_contents() {
            return Ok(exact);
        }
        let review = translate_groups(notes, &candidate, language, emphasis, fits, &mut generate)?;
        match review {
            Some(Ok(())) => {
                let result = publish_formatting_review(target, &candidate);
                if result.is_ok() || !selective {
                    return Ok(Some(result));
                }
            }
            Some(Err("timed-out")) => return Ok(review),
            _ if !selective => return Ok(review.or(exact)),
            _ => {}
        }
    }
    Ok(exact)
}

fn publish_formatting_review(target: &NodeRef, candidate: &NodeRef) -> Result<(), &'static str> {
    // Keep links in source order, with original attributes and fixed numeric labels.
    let links = |node: &NodeRef| {
        node.select("a[href]")
            .expect("static selector")
            .map(|a| {
                let label = a.text_contents();
                let numeric = label
                    .trim()
                    .chars()
                    .all(|c| c.is_ascii_digit())
                    .then_some(label);
                (a.attributes.borrow().map.clone(), numeric)
            })
            .collect::<Vec<_>>()
    };
    if links(target) != links(candidate) {
        return Err("reference-label");
    }
    for child in target.children() {
        child.detach();
    }
    for child in candidate.children() {
        target.append(child);
    }
    target
        .as_element()
        .unwrap()
        .attributes
        .borrow_mut()
        .insert("data-papercut-formatting-review", "true".into());
    Ok(())
}

fn translate_group(
    group: &NodeRef,
    plan: &super::ParagraphPlan,
    translate: &mut impl FnMut(&str) -> Result<PassageDraft, String>,
) -> Result<Result<(), &'static str>, String> {
    Ok(translate(plan.model_input())?
        .map_err(limit_reason)
        .and_then(|output| plan.replace_block(group, &output)))
}

// Preflight every group before changing the saved paragraph.
fn translate_groups(
    notes: &Footnotes,
    target: &NodeRef,
    language: &str,
    emphasis: (bool, bool),
    fits: &dyn Fn(&str) -> Result<bool, String>,
    generate: &mut impl FnMut(&str) -> Result<PassageDraft, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let Some(groups) = groups(notes, target, language) else {
        #[cfg(test)]
        eprintln!("recovery_check=no-safe-groups");
        return Ok(None);
    };
    translate_group_plan(notes, target, language, emphasis, fits, generate, groups)
}

/// Admit only a plan made possible by the wider ceiling. A formatting refusal
/// alone does not distinguish a size failure from a damaged marker.
fn review_groups(
    notes: &Footnotes,
    target: &NodeRef,
    language: &str,
) -> Option<Vec<(NodeRef, String)>> {
    if groups(notes, target, language).is_some() {
        return None;
    }
    groups_with_limit(notes, target, language, 200)
}

/// Require prose on both sides of a direct paragraph reference. Its position
/// relative to the *same claim* still needs the reader's judgment in English.
fn interior_reference(node: &NodeRef) -> bool {
    if !node
        .as_element()
        .is_some_and(|e| e.name.local.as_ref() == "p")
    {
        return false;
    }
    let mut anchors = node.select("a").expect("static selector");
    let Some(note) = anchors.next() else {
        return false;
    };
    let note = note.as_node();
    let prose = |n: NodeRef| n.text_contents().chars().any(char::is_alphanumeric);
    anchors.next().is_none()
        && note.parent().as_ref() == Some(node)
        && note.preceding_siblings().any(prose)
        && note.following_siblings().any(prose)
}

fn note_review_plan(
    notes: &Footnotes,
    node: &NodeRef,
    emphasis: (bool, bool),
    scope: RetryScope,
) -> Option<(super::ParagraphPlan, bool)> {
    if node.text_contents().split_whitespace().count() > MAX_INTACT_WORDS {
        return None;
    }
    let mut plan = plan_block_with_emphasis(&copy_tree(node), None, emphasis, notes).ok()?;
    if node.as_element()?.name.local.as_ref() == "p" && plan.supports_multi_note_review() {
        plan.manual_multiple_notes = true;
        return plan.keeps_destinations(node).then_some((plan, false));
    }
    if scope == RetryScope::MultipleNotes {
        return None;
    }
    let interior = interior_reference(node);
    if interior {
        if !plan.model_input().contains(&plan.verified_note_markup()?) {
            return None;
        }
    } else {
        if scope == RetryScope::InteriorNote
            || (scope == RetryScope::PlainTerminal && detachable_note(node).is_none())
        {
            return None;
        }
        plan.terminal_note_suffix()?;
    }
    plan.keeps_destinations(node).then_some((plan, interior))
}

/// The caller has verified the reciprocal note. Only unadorned prose and
/// emphasis may be flattened; even an ID on an italic span is a destination.
fn detachable_note(node: &NodeRef) -> Option<NodeRef> {
    if node.as_element()?.name.local.as_ref() != "p" {
        return None;
    }
    let note = node.last_child()?;
    if note.as_element()?.name.local.as_ref() != "a" {
        return None;
    }
    for element in node.descendants().filter_map(|n| n.into_element_ref()) {
        if element.as_node().inclusive_ancestors().any(|n| n == note) {
            continue;
        }
        if !matches!(element.name.local.as_ref(), "em" | "strong" | "i" | "b")
            || !element.attributes.borrow().map.is_empty()
        {
            return None;
        }
    }
    Some(note)
}

pub(in crate::translation) fn saved_review_candidate(
    notes: &Footnotes,
    saved: &NodeRef,
    language: &str,
    scope: RetryScope,
) -> bool {
    let Some((node, _ancestors)) = saved_source_copy(saved) else {
        return false;
    };
    let Ok(emphasis) = source_emphasis(&node) else {
        return false;
    };
    note_review_plan(notes, &node, emphasis, scope).is_some()
        || (matches!(scope, RetryScope::Manual | RetryScope::All)
            && review_groups(notes, &node, language).is_some())
}

/// Translate a detached candidate, leaving the verified original available for
/// comparison. Only the reader's affirmative choice may replace its children.
pub(in crate::translation) fn review_original(
    notes: &Footnotes,
    target: &NodeRef,
    language: &str,
    scope: RetryScope,
    fits: &dyn Fn(&str) -> Result<bool, String>,
    generate: &mut impl FnMut(&str) -> Result<PassageDraft, String>,
    decide: &mut dyn FnMut(&NodeRef, &NodeRef) -> Result<bool, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let Ok(emphasis) = source_emphasis(target) else {
        return Ok(None);
    };
    let candidate = copy_tree(target);
    let result = if let Some((plan, interior)) = note_review_plan(notes, target, emphasis, scope) {
        let plan = plan.with_source_language(language);
        if interior || plan.manual_multiple_notes {
            if !fits(plan.model_input())? {
                return Ok(None);
            }
            let checked = translate_group(&candidate, &plan, generate)?;
            if interior && checked.is_ok() && !interior_reference(&candidate) {
                return Ok(Some(Err("formatting")));
            }
            Some(checked)
        } else {
            let mut exact = None;
            if scope != RetryScope::PlainTerminal && fits(plan.model_input())? {
                match generate(plan.model_input())? {
                    Ok(output) => {
                        let fixed = plan.terminal_note_for_review(&output);
                        exact = Some(
                            plan.replace_block(&candidate, fixed.as_deref().unwrap_or(&output)),
                        );
                    }
                    Err(GenerationLimit::TimedOut) => return Ok(Some(Err("timed-out"))),
                    Err(_) => {}
                }
            }
            if exact == Some(Ok(())) {
                exact
            } else {
                let Some(note) = detachable_note(&candidate) else {
                    return Ok(exact);
                };
                let simplified = candidate.select_first("em,strong,i,b").is_ok();
                note.detach();
                let prose = candidate.text_contents();
                for child in candidate.children() {
                    child.detach();
                }
                candidate.append(NodeRef::new_text(prose));
                let Ok(plain) = plan_block_with_emphasis(&candidate, None, emphasis, notes) else {
                    return Ok(None);
                };
                let plain = plain.with_source_language(language);
                if !fits(plain.model_input())? {
                    return Ok(None);
                }
                let checked = translate_group(&candidate, &plain, generate)?;
                if checked.is_ok() {
                    candidate.append(note);
                    if simplified {
                        candidate
                            .as_element()
                            .unwrap()
                            .attributes
                            .borrow_mut()
                            .insert("data-papercut-formatting-review", "simplified".into());
                    }
                }
                Some(checked)
            }
        }
    } else if !matches!(scope, RetryScope::Manual | RetryScope::All) {
        return Ok(None);
    } else if let Some(groups) = review_groups(notes, target, language) {
        translate_group_plan(
            notes, &candidate, language, emphasis, fits, generate, groups,
        )?
    } else {
        return Ok(None);
    };
    if result != Some(Ok(())) {
        return Ok(result);
    }
    if !decide(target, &candidate)? {
        return Ok(Some(Err("original")));
    }
    if candidate
        .as_element()
        .unwrap()
        .attributes
        .borrow()
        .get("data-papercut-formatting-review")
        == Some("simplified")
    {
        target
            .as_element()
            .unwrap()
            .attributes
            .borrow_mut()
            .insert("data-papercut-formatting-review", "simplified".into());
    }
    for child in target.children() {
        child.detach();
    }
    for child in candidate.children() {
        target.append(child);
    }
    Ok(Some(Ok(())))
}

fn translate_group_plan(
    notes: &Footnotes,
    target: &NodeRef,
    language: &str,
    emphasis: (bool, bool),
    fits: &dyn Fn(&str) -> Result<bool, String>,
    generate: &mut impl FnMut(&str) -> Result<PassageDraft, String>,
    groups: Vec<(NodeRef, String)>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let mut planned = Vec::new();
    for (group, separator) in groups {
        let Ok(plan) = plan_block_with_emphasis(&copy_tree(&group), None, emphasis, notes) else {
            return Ok(None);
        };
        if !plan.keeps_destinations(&group) {
            return Ok(None);
        }
        if group.text_contents().split_whitespace().count() > MAX_WORDS
            && !fits(plan.model_input())?
        {
            return Ok(None);
        }
        planned.push((group, separator, plan.with_source_language(language)));
    }
    let fragment = NodeRef::new_document();
    for (group, separator, plan) in planned {
        if let Err(reason) = translate_group(&group, &plan, generate)? {
            return Ok(Some(Err(reason)));
        }
        for child in group.children() {
            fragment.append(child);
        }
        if !separator.is_empty() {
            fragment.append(NodeRef::new_text(separator));
        }
    }
    for child in target.children() {
        child.detach();
    }
    for child in fragment.children() {
        target.append(child);
    }
    Ok(Some(Ok(())))
}

#[cfg(test)]
#[path = "../tests/paragraph_recovery.rs"]
mod tests;
