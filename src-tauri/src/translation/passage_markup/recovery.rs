//! Stage smaller translations away from the saved reader until every group validates.
use super::{plan_block_with_emphasis, source_emphasis, MAX_BYTES};
use crate::translation::hy_mt3::{GenerationLimit, PassageDraft};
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

fn copy_tree(node: &NodeRef) -> NodeRef {
    let copy = NodeRef::new(node.data().clone());
    for child in node.children() {
        copy.append(copy_tree(&child));
    }
    copy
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
        && attrs
            .get("href")
            .and_then(|h| h.strip_prefix('#'))
            .is_some_and(|f| !f.is_empty() && !f.chars().any(char::is_whitespace))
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

#[derive(Clone, Copy)]
enum Split<'a> {
    #[cfg(test)]
    Balanced,
    #[cfg(test)]
    EachSafeBoundary,
    #[cfg(test)]
    Semicolons,
    OneIntact(&'a dyn Fn(&str) -> Result<bool, String>),
}

fn groups(target: &NodeRef, language: &str, split: Split<'_>) -> Option<Vec<(NodeRef, String)>> {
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
                || ends_at_note(before, gap.start, &children, language))
            && starts_sentence(&text[end..], language)
            && children
                .iter()
                .any(|(r, n)| n.as_text().is_some() && r.start <= gap.start && gap.end <= r.end)
        {
            cuts.push(gap);
        }
    }

    #[cfg(test)]
    if matches!(split, Split::Semicolons) {
        // Leave punctuation with its source clause and never cut inside an inline element.
        for (i, _) in text.match_indices(';') {
            let start = i + 1;
            let end = text.len() - text[start..].trim_start().len();
            if start < end
                && end < text.len()
                && children
                    .iter()
                    .any(|(r, n)| n.as_text().is_some() && r.start <= start && end <= r.end)
            {
                cuts.push(start..end);
            }
        }
        cuts.sort_by_key(|r| r.start);
        cuts.dedup();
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
        let selected = match split {
            #[cfg(test)]
            Split::EachSafeBoundary => candidates.into_iter().next(),
            _ => candidates.min_by_key(|(_, count)| count.abs_diff(goal)),
        };
        let selected = if matches!(split, Split::OneIntact(_))
            && selected.is_none()
            && !used_intact
            && remaining > MAX_WORDS
        {
            // No eligible cut within budget: take only the indivisible run, once.
            used_intact = true;
            match cuts.iter().find(|gap| gap.start > start) {
                Some(gap) => Some((gap, text[start..gap.start].split_whitespace().count())),
                None if start > 0 && remaining <= MAX_INTACT_WORDS => break,
                None => return None, // identical to the original whole-paragraph request
            }
        } else {
            selected
        };
        let (cut, count) = selected?;
        if count > MAX_INTACT_WORDS {
            return None;
        }
        ranges.push((start..cut.start, &text[cut.clone()]));
        start = cut.end;
        remaining -= count;
        #[cfg(test)]
        if matches!(split, Split::EachSafeBoundary) && cuts.iter().any(|gap| gap.start > start) {
            continue;
        }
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

#[cfg(test)]
pub(in crate::translation) fn retry_sentences(
    target: &NodeRef,
    language: &str,
    mut translate: impl FnMut(&str) -> Result<PassageDraft, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let Ok(emphasis) = source_emphasis(target) else {
        return Ok(None);
    };
    apply_groups(
        target,
        language,
        emphasis,
        Split::Balanced,
        |group, plan| translate_group(group, plan, &mut translate),
    )
}

/// Use ordinary sentence cuts first. A recovery attempt can
/// admit one indivisible run, with its actual prompt checked before generation.
pub(in crate::translation) fn retry_paragraph(
    target: &NodeRef,
    lang: &str,
    fits: &dyn Fn(&str) -> Result<bool, String>,
    mut generate: impl FnMut(&str) -> Result<PassageDraft, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let Ok(emphasis) = source_emphasis(target) else {
        return Ok(None);
    };
    apply_groups(target, lang, emphasis, Split::OneIntact(fits), |g, p| {
        translate_group(g, p, &mut generate)
    })
}

/// Preserve exact formatting whenever possible. A saved invalid draft may also
/// qualify for the existing one-shot intact retry before loosening emphasis.
pub(in crate::translation) fn recover_paragraph(
    target: &NodeRef,
    language: &str,
    retry_invalid_whole: bool,
    fits: &dyn Fn(&str) -> Result<bool, String>,
    mut generate: impl FnMut(&str) -> Result<PassageDraft, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let mut exact = retry_paragraph(target, language, fits, &mut generate)?;
    let Ok(emphasis) = source_emphasis(target) else {
        return Ok(exact);
    };
    if exact.is_none()
        && retry_invalid_whole
        && target.text_contents().split_whitespace().count() <= MAX_INTACT_WORDS
    {
        if let Ok(plan) = plan_block_with_emphasis(&copy_tree(target), None, emphasis) {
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
            .is_some_and(|el| el.name.local.as_ref() == "p")
    {
        return Ok(exact);
    }
    let candidate = copy_tree(target);
    let removable: Vec<_> = candidate
        .select("em,strong,i,b")
        .expect("static selector")
        .filter(|el| el.attributes.borrow().map.is_empty())
        .collect();
    if removable.is_empty() {
        return Ok(exact);
    }
    for mark in removable {
        let node = mark.as_node();
        for child in node.children() {
            node.insert_before(child);
        }
        node.detach();
    }
    if candidate.text_contents() != target.text_contents() {
        return Ok(exact);
    }
    let review = apply_groups(
        &candidate,
        language,
        emphasis,
        Split::OneIntact(fits),
        |g, p| translate_group(g, p, &mut generate),
    )?;
    if review != Some(Ok(())) {
        return Ok(review.or(exact));
    }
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
    if links(target) != links(&candidate) {
        return Ok(Some(Err("reference-label")));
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
    Ok(Some(Ok(())))
}

/// Visit the normal retry inputs on a disposable tree so an offline comparison
/// can examine every group's wording even when one draft fails restoration.
#[cfg(all(test, not(mobile), feature = "native-translation-llama"))]
pub(in crate::translation) fn inspect_retry_groups(
    target: &NodeRef,
    language: &str,
    fits: &dyn Fn(&str) -> Result<bool, String>,
    mut inspect: impl FnMut(&NodeRef, &super::ParagraphPlan) -> Result<(), String>,
) -> Result<bool, String> {
    let emphasis = source_emphasis(target)?;
    let visited = apply_groups(
        &copy_tree(target),
        language,
        emphasis,
        Split::OneIntact(fits),
        |group, plan| {
            inspect(group, plan)?;
            Ok(Ok(()))
        },
    )?;
    Ok(visited.is_some())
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

// The trial and the saved-reader path use the same preflight and all-or-nothing restoration.
fn apply_groups(
    target: &NodeRef,
    language: &str,
    emphasis: (bool, bool),
    split: Split<'_>,
    mut apply: impl FnMut(&NodeRef, &super::ParagraphPlan) -> Result<Result<(), &'static str>, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let Some(groups) = groups(target, language, split) else {
        return Ok(None);
    };
    let mut planned = Vec::new();
    for (group, separator) in groups {
        let Ok(plan) = plan_block_with_emphasis(&copy_tree(&group), None, emphasis) else {
            return Ok(None);
        };
        if !plan.keeps_destinations(&group) {
            return Ok(None);
        }
        if group.text_contents().split_whitespace().count() > MAX_WORDS {
            match split {
                Split::OneIntact(fits) if fits(plan.model_input())? => (),
                _ => return Ok(None),
            }
        }
        planned.push((group, separator, plan.with_source_language(language)));
    }
    let fragment = NodeRef::new_document();
    for (group, separator, plan) in planned {
        if let Err(reason) = apply(&group, &plan)? {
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

/// Trial only: spend at most one additional round on a group with lost emphasis.
/// The caller can time sentence calls separately from the ordinary recovery work.
#[cfg(test)]
pub(in crate::translation) fn trial_marker_recovery(
    target: &NodeRef,
    language: &str,
    mut translate: impl FnMut(&str, bool) -> Result<PassageDraft, String>,
) -> Result<Option<Result<(), &'static str>>, String> {
    let Ok(emphasis) = source_emphasis(target) else {
        return Ok(None);
    };
    let mut attempted = false;
    apply_groups(
        target,
        language,
        emphasis,
        Split::Balanced,
        |group, plan| {
            let result = translate_group(group, plan, &mut |input| translate(input, false))?;
            if !attempted
                && matches!(
                    result,
                    Err("format-missing-marker" | "format-empty-marker" | "invalid-draft")
                )
            {
                attempted = true;
                let retry = apply_groups(
                    group,
                    language,
                    emphasis,
                    Split::EachSafeBoundary,
                    |sentence, plan| {
                        translate_group(sentence, plan, &mut |input| translate(input, true))
                    },
                )?;
                return Ok(retry.unwrap_or(result));
            }
            Ok(result)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translation::html::parse_html_document;

    fn paragraph(html: &str) -> NodeRef {
        parse_html_document(html)
            .select_first("p")
            .unwrap()
            .as_node()
            .clone()
    }

    #[test]
    fn review_retries_failed_exact_groups_and_preserves_attributed_emphasis() {
        let p = paragraph(
            "<p><em>Un arbre pousse.</em> Une fleur <strong id='rose'>rouge</strong> reste.</p>",
        );
        let mut calls = 0;
        let result = recover_paragraph(&p, "fr", false, &|_| Ok(true), |input| {
            calls += 1;
            if calls == 1 {
                return Ok(Err(GenerationLimit::InvalidOutput));
            }
            Ok(Ok(input
                .replace("Un arbre pousse", "A tree grows")
                .replace("Une fleur", "A flower")
                .replace("rouge", "red")
                .replace("reste", "stays")))
        });
        assert_eq!(result, Ok(Some(Ok(()))));
        assert_eq!(calls, 3);
        assert_eq!(
            p.select_first("strong#rose").unwrap().text_contents(),
            "red"
        );
        assert!(p.select_first("em").is_err());
        assert_eq!(p.text_contents(), "A tree grows. A flower red stays.");
    }

    #[test]
    fn review_never_unwraps_a_protected_passage() {
        for source in [
            "<div translate='no'><p><em>Un arbre pousse. Une fleur reste.</em></p></div>",
            "<p><em>Un arbre pousse. Une <span translate='no'>fleur</span> reste.</em></p>",
            "<p><em>Un arbre pousse. Une <code>fleur</code> reste.</em></p>",
        ] {
            let doc = parse_html_document(source);
            let p = doc.select_first("p").unwrap();
            let before = p.as_node().to_string();
            assert_eq!(
                recover_paragraph(p.as_node(), "fr", true, &|_| Ok(true), |_| panic!(
                    "protected text reached inference"
                )),
                Ok(None)
            );
            assert_eq!(p.as_node().to_string(), before);
        }
    }

    #[test]
    fn exception_allows_one_indivisible_group_but_never_repeats_a_whole_paragraph() {
        let long = format!("Una {}verde.", "hoja ".repeat(140));
        for text in [long.clone(), format!("{long} {long}")] {
            assert!(groups(
                &paragraph(&format!("<p>{text}</p>")),
                "es",
                Split::OneIntact(&|_| Ok(true))
            )
            .is_none());
        }
        for text in [
            format!("{long} Otra flor crece."),
            format!("Otra flor crece. {long}"),
        ] {
            let p = paragraph(&format!("<p>{text}</p>"));
            assert!(groups(&p, "es", Split::Balanced).is_none());
            let groups = groups(&p, "es", Split::OneIntact(&|_| Ok(true))).unwrap();
            assert_eq!(groups.len(), 2);
            assert_eq!(
                groups
                    .iter()
                    .filter(|(g, _)| g.text_contents().split_whitespace().count() > MAX_WORDS)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn saved_retry_preflights_one_group_before_any_inference() {
        for words in [140, 141, 190, 191] {
            let over = format!("Una {}verde.", "hoja ".repeat(words - 2));
            for text in [
                format!("{over} Otra flor crece."),
                format!("Otra flor crece. {over}"),
            ] {
                for fits in [true, false] {
                    let p = paragraph(&format!("<p>{text}</p>"));
                    let original = p.to_string();
                    let checked = std::cell::Cell::new(0);
                    let mut calls = 0;
                    let result = retry_paragraph(
                        &p,
                        "es",
                        &|prompt| {
                            assert!(prompt.contains("verde"));
                            checked.set(checked.get() + 1);
                            Ok(fits)
                        },
                        |_| {
                            calls += 1;
                            Ok(Ok("A leaf grows.".into()))
                        },
                    )
                    .unwrap();
                    let eligible = words == 140 || (words <= 190 && fits);
                    assert_eq!(checked.get(), usize::from((141..=190).contains(&words)));
                    assert_eq!(calls, if eligible { 2 } else { 0 });
                    assert_eq!(result, eligible.then_some(Ok(())));
                    if !eligible {
                        assert_eq!(original, p.to_string());
                    }
                }
            }
        }
    }

    #[test]
    fn saved_retry_discards_a_completed_long_group_on_late_refusal_or_cancel() {
        let long = format!("Una {}verde.", "hoja ".repeat(150));
        for cancel in [false, true] {
            let p = paragraph(&format!("<p>{long} La palabra l<em>u</em>na aparece.</p>"));
            let before = p.to_string();
            let mut calls = 0;
            let result = retry_paragraph(&p, "es", &|_| Ok(true), |input| {
                calls += 1;
                if calls == 1 {
                    return Ok(Ok("A green leaf.".into()));
                }
                if cancel {
                    return Err("cancelled".into());
                }
                Ok(Ok(input.replace("La palabra", "The word")))
            });
            assert_eq!(calls, 2);
            if cancel {
                assert_eq!(result, Err("cancelled".into()));
            } else {
                assert_eq!(result, Ok(Some(Err("format-source-word-boundary"))));
            }
            assert_eq!(p.to_string(), before);
        }
    }

    #[test]
    fn semicolon_trial_keeps_spanning_emphasis_and_link_intact() {
        for html in [
            "<p>Un <em>arbre; deux</em> fleurs.</p>",
            "<p>Une <a href='#a'>rose; une fleur</a>.</p>",
        ] {
            let p = paragraph(html);
            assert!(groups(&p, "fr", Split::Semicolons).is_none());
        }
    }

    /// Only the built-in synthetic controls may print translated text. Stdin replays
    /// report aggregate results so reader content stays in memory.
    #[cfg(all(not(mobile), feature = "native-translation-llama"))]
    #[test]
    #[ignore = "requires local Hy weights"]
    fn compare_clause_recovery() {
        use crate::translation::hy_mt3::Session;
        use std::io::Read;
        let model = Session::load(
            std::path::Path::new(&std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
            true,
        )
        .unwrap();
        let mut input = String::new();
        std::io::stdin().read_to_string(&mut input).unwrap();
        let language = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap_or_else(|_| "es".into());
        let controls = [
            ("es", "<p>El museo cierra los <em>lunes</em>; la biblioteca abre los <strong>martes</strong>.</p>"),
            ("es", "<p>La jueza absolvió al médico; <em>ella</em> salió primero.</p>"),
            ("es", "<p>Solo quedan dos cajas (la roja y la azul); ¡trae la <em>azul</em>!</p>"),
            ("fr", "<p>Le train part à <em>huit heures</em> ; le bus part à <strong>midi</strong>.</p>"),
            ("fr", "<p>Camille a défendu deux clients devant le tribunal ; ses <em>honoraires</em> restent impayés.</p>"),
            ("fr", "<p>Paul a posé la tasse près du verre ; <em>elle</em> était fêlée.</p>"),
        ];
        let synthetic = input.trim().is_empty();
        let doc = parse_html_document(&input);
        let cases: Vec<_> = if synthetic {
            controls.iter().map(|(l, h)| (*l, paragraph(h))).collect()
        } else {
            doc.select("p")
                .unwrap()
                .map(|p| (language.as_str(), p.as_node().clone()))
                .collect()
        };
        assert!(!cases.is_empty());
        for (lang, p) in cases {
            let original = p.to_string();
            if synthetic {
                let whole = copy_tree(&p);
                let plan = super::super::plan_block(&whole, None).unwrap();
                let outcome =
                    translate_group(&whole, &plan, &mut |s| model.generate(lang, s, || Ok(())))
                        .unwrap();
                println!("whole={outcome:?} {whole}");
            }
            let mut calls = 0;
            let emphasis = source_emphasis(&p).unwrap();
            let result = apply_groups(&p, lang, emphasis, Split::Semicolons, |group, plan| {
                calls += 1;
                translate_group(group, plan, &mut |s| model.generate(lang, s, || Ok(())))
            })
            .unwrap();
            if result != Some(Ok(())) {
                assert!(p.to_string() == original);
            }
            println!("block=clause calls={calls} result={result:?}");
            if synthetic {
                println!("split={p}");
            }
        }
    }

    #[test]
    fn trial_retries_only_the_failed_group_and_commits_all_sentences_together() {
        let html = "<p>Un <em>chat</em> arrive. Une <b>fleur</b> pousse. Le <em>vent</em> souffle. La <b>pluie</b> tombe.</p>";
        for failure in [None, Some("formatting"), Some("cancelled")] {
            let p = paragraph(html);
            let original = p.to_string();
            let mut calls = Vec::new();
            let outcome = trial_marker_recovery(&p, "fr", |input, extra| {
                calls.push((extra, input.to_owned()));
                if !extra && input.contains("vent") {
                    return Ok(Ok("The wind blows. The rain falls.".into()));
                }
                if extra && input.contains("pluie") {
                    match failure {
                        Some("cancelled") => return Err("cancelled".into()),
                        Some(_) => return Ok(Ok("The rain falls.".into())),
                        None => (),
                    }
                }
                Ok(Ok(input
                    .replace("Un ", "A ")
                    .replace("chat", "cat")
                    .replace("arrive.", "arrives.")
                    .replace("Une ", "A ")
                    .replace("fleur", "flower")
                    .replace("pousse.", "grows.")
                    .replace("Le ", "The ")
                    .replace("vent", "wind")
                    .replace("souffle.", "blows.")
                    .replace("La ", "The ")
                    .replace("pluie", "rain")
                    .replace("tombe.", "falls.")))
            });
            assert_eq!(
                calls.iter().map(|(extra, _)| *extra).collect::<Vec<_>>(),
                [false, false, true, true]
            );
            assert!(calls[2].1.contains("vent") && !calls[2].1.contains("pluie"));
            assert!(calls[3].1.contains("pluie") && !calls[3].1.contains("vent"));
            if let Some(reason) = failure {
                if reason == "cancelled" {
                    assert_eq!(outcome, Err(reason.into()));
                } else {
                    assert_eq!(outcome, Ok(Some(Err("format-missing-marker"))));
                }
                assert_eq!(p.to_string(), original);
            } else {
                assert_eq!(outcome, Ok(Some(Ok(()))));
                assert_eq!(
                    p.text_contents(),
                    "A cat arrives. A flower grows. The wind blows. The rain falls."
                );
                for (tag, words) in [("em", ["cat", "wind"]), ("b", ["flower", "rain"])] {
                    assert_eq!(
                        p.select(tag)
                            .unwrap()
                            .map(|n| n.text_contents())
                            .collect::<Vec<_>>(),
                        words
                    );
                }
            }
        }
    }

    #[test]
    fn trial_keeps_an_unsplittable_group_without_resubmitting_it() {
        let p = paragraph("<p>Le chat arrive. Le <em>vent souffle. La pluie</em> tombe.</p>");
        let original = p.to_string();
        assert_eq!(
            trial_marker_recovery(&p, "fr", |input, extra| {
                assert!(!extra);
                Ok(Ok(if input.contains("vent") {
                    "The wind blows. The rain falls.".into()
                } else {
                    "The cat arrives.".into()
                }))
            }),
            Ok(Some(Err("format-missing-marker")))
        );
        assert_eq!(p.to_string(), original);
    }

    #[test]
    fn restores_local_markers_and_exact_source_separator() {
        let p = paragraph("<p id='outer'>Un <em id='leaf'>arbre</em> immense. \n Une <a href='#fleur'>fleur</a> orange.</p>");
        let mut inputs = Vec::new();
        let result = retry_sentences(&p, "fr", |input| {
            inputs.push(input.to_owned());
            Ok(Ok(input
                .replace("Un ", "A ")
                .replace("arbre", "tree")
                .replace("immense", "grew")
                .replace("Une ", "An ")
                .replace("fleur", "orange flower")
                .replace(" orange.", " bloomed.")))
        })
        .unwrap();
        assert_eq!(result, Some(Ok(())));
        assert_eq!(inputs.len(), 2);
        assert_eq!(
            p.text_contents(),
            "A tree grew. \n An orange flower bloomed."
        );
        assert_eq!(p.select_first("em#leaf").unwrap().text_contents(), "tree");
        assert_eq!(
            p.select_first("a[href='#fleur']").unwrap().text_contents(),
            "orange flower"
        );
        assert_eq!(
            p.as_element().unwrap().attributes.borrow().get("id"),
            Some("outer")
        );
    }

    #[test]
    fn linked_note_before_period_stays_with_its_sentence() {
        for (language, word, note, next) in [
            (
                "fr",
                "ouverte",
                "<a role='doc-noteref' href='#fn'><sup>12</sup></a>",
                "La pluie arrive.",
            ),
            (
                "es",
                "«abierta»",
                "<sup><a epub:type='noteref' href='#fn'>12</a></sup>",
                "La lluvia llega.",
            ),
        ] {
            let p = paragraph(&format!("<p>{word}{note}.  {next}</p>"));
            let mut calls = Vec::new();
            assert_eq!(
                retry_sentences(&p, language, |input| {
                    calls.push(input.to_owned());
                    Ok(Ok(input
                        .replace("ouverte", "open")
                        .replace("abierta", "open")
                        .replace(next, "Rain comes.")))
                }),
                Ok(Some(Ok(())))
            );
            assert_eq!(calls.len(), 2);
            assert!(calls[0].contains(">12<") && !calls[1].contains(">12<"));
            assert_eq!(
                p.select_first("a[href='#fn']").unwrap().text_contents(),
                "12"
            );
            assert!(p.text_contents().ends_with("12.  Rain comes."));
        }
    }

    #[test]
    fn ordinary_numbers_exponents_and_abbreviations_cannot_supply_a_note_boundary() {
        for end in [
            "volume12",
            "volume<sup>12</sup>",
            "volume<a href='#fn'><sup>12</sup></a>",
            "volume<sup><a role='doc-noteref' href='https://example.org'>12</a></sup>",
            "«prof»<sup><a role='doc-noteref' href='#fn'>12</a></sup>",
        ] {
            let p = paragraph(&format!("<p>{end}.  La neige tombe.</p>"));
            assert!(groups(&p, "fr", Split::Balanced).is_none(), "{end}");
        }
        let spanning = paragraph("<p><em>volume<sup><a role='doc-noteref' href='#fn'>12</a></sup>.  La pluie</em> arrive.</p>");
        assert!(groups(&spanning, "fr", Split::Balanced).is_none());
    }

    #[test]
    fn second_group_failure_or_cancellation_preserves_the_original() {
        let p = paragraph("<p>Un arbre pousse. Une note<a href='#n' role='doc-noteref'><sup>1</sup></a> reste.</p>");
        let original = p.to_string();
        for cancel in [false, true] {
            let mut calls = 0;
            let result = retry_sentences(&p, "fr", |input| {
                calls += 1;
                if calls == 1 {
                    Ok(Ok("A tree grows.".into()))
                } else if cancel {
                    Err("cancelled".into())
                } else {
                    Ok(Ok(input.replace(">1<", ">9<")))
                }
            });
            assert_eq!(calls, 2);
            if cancel {
                assert_eq!(result, Err("cancelled".into()));
            } else {
                assert_eq!(result, Ok(Some(Err("reference-label"))));
            }
            assert_eq!(p.to_string(), original);
        }
    }

    #[test]
    fn groups_keep_cross_sentence_emphasis_intact_when_a_later_cut_is_safe() {
        for (open, close, selector) in [
            ("<b>", "</b>", "b"),
            ("<i>", "</i>", "i"),
            ("<strong><em>", "</em></strong>", "strong > em"),
        ] {
            let p = paragraph(&format!(
                "<p>Inicio {open}verde. Otra flor{close} crece. Una nube llega.</p>"
            ));
            let mut calls = 0;
            let result = retry_sentences(&p, "es", |input| {
                calls += 1;
                if calls == 1 {
                    assert!(input.contains("verde. Otra flor"));
                } else {
                    assert_eq!(input, "<p>Una nube llega.</p>");
                }
                Ok(Ok(input
                    .replace("Inicio", "Start")
                    .replace("verde. Otra flor", "green. Another flower")
                    .replace("crece", "grows")
                    .replace("Una nube llega", "A cloud arrives")))
            });
            assert_eq!(result, Ok(Some(Ok(()))));
            assert_eq!(calls, 2);
            assert_eq!(p.select(selector).unwrap().count(), 1);
            assert_eq!(
                p.select_first(selector).unwrap().text_contents(),
                "green. Another flower"
            );
            assert_eq!(
                p.text_contents(),
                "Start green. Another flower grows. A cloud arrives."
            );
        }
    }

    #[test]
    fn keeps_original_markup_when_the_only_cut_would_divide_emphasis() {
        for (open, close) in [
            ("<strong>", "</strong>"),
            ("<em>", "</em>"),
            ("<b><i>", "</i></b>"),
        ] {
            let p = paragraph(&format!(
                "<p>Voici {open}une rose. Deux fleurs{close} poussent.</p>"
            ));
            let original = p.to_string();
            assert_eq!(
                retry_sentences(&p, "fr", |_| panic!("unsafe split reached the model")),
                Ok(None)
            );
            assert_eq!(p.to_string(), original);
        }
    }

    #[test]
    fn recovers_before_independent_parenthesized_sentences() {
        for (language, first, second, word, english) in [
            (
                "es",
                "El taller abre mañana.",
                "(¿Llueve <em>mucho</em>?)",
                "mucho",
                "heavily",
            ),
            (
                "fr",
                "La boutique reste ouverte.",
                "(Le <em>pain</em> arrive.)",
                "pain",
                "bread",
            ),
        ] {
            let p = paragraph(&format!("<p>{first}  {second}</p>"));
            let mut inputs = Vec::new();
            assert_eq!(
                retry_sentences(&p, language, |input| {
                    inputs.push(input.to_owned());
                    Ok(Ok(input.replace(word, english)))
                }),
                Ok(Some(Ok(())))
            );
            assert_eq!(inputs.len(), 2);
            assert!(!inputs[0].contains('(') && inputs[1].contains('('));
            assert!(p.text_contents().contains("  ("));
            assert_eq!(p.select_first("em").unwrap().text_contents(), english);
        }
    }

    #[test]
    fn parenthetical_asides_and_spanning_markup_stay_with_their_sentence() {
        for (language, body) in [
            (
                "es",
                "Llegaron temprano! (según dicen); siguieron adelante.",
            ),
            ("fr", "La boutique ouvre. (Paris) accueille les visiteurs."),
            ("es", "Llegó la prof. (La clase espera.)"),
            (
                "fr",
                "Elle <strong>revient demain. (Le pain</strong> arrive.)",
            ),
            ("es", "Hay <em>tiempo. (¿Vienes</em> mañana?)"),
            ("fr", "La boutique ouvre. (Le mardi, sans exception"),
        ] {
            let p = paragraph(&format!("<p>{body}</p>"));
            let original = p.to_string();
            assert_eq!(
                retry_sentences(&p, language, |_| panic!("unexpected inference")),
                Ok(None),
                "{body}"
            );
            assert_eq!(p.to_string(), original);
        }
    }

    #[test]
    fn honors_emphasis_and_protection_from_ancestors() {
        let html = "<em><section><p>Un arbre pousse. Une fleur reste.</p></section></em>";
        let doc = parse_html_document(html);
        let p = doc.select_first("p").unwrap().as_node().clone();
        let mut calls = 0;
        assert_eq!(
            retry_sentences(&p, "fr", |input| {
                calls += 1;
                assert!(input.contains(r#"<em data-pc="0">"#));
                Ok(Ok(input.replace("arbre", "tree")))
            }),
            Ok(Some(Ok(())))
        );
        assert_eq!(calls, 2);
        assert!(p.select_first("em").is_err());
        let protected_doc =
            parse_html_document(html.replace("<section>", "<section translate='no'>"));
        let protected = protected_doc.select_first("p").unwrap().as_node().clone();
        assert_eq!(
            retry_sentences(&protected, "fr", |_| panic!("unexpected retry")),
            Ok(None)
        );
    }

    #[test]
    fn large_paragraph_fits_twelve_bounded_groups() {
        let html = format!("<p>{}</p>", "Una hoja parece verde. ".repeat(420));
        let mut sizes = Vec::new();
        let p = paragraph(&html);
        assert_eq!(
            retry_sentences(&p, "es", |input| {
                sizes.push(input.split_whitespace().count());
                Ok(Ok("A leaf looks green.".into()))
            }),
            Ok(Some(Ok(())))
        );
        assert_eq!(sizes, vec![140; 12]);
    }

    #[test]
    fn bounded_recovery_accepts_lexical_compounds_and_skips_abbreviated_endings() {
        for ending in [
            "A-verde.",
            "pre-2026.",
            "pré-prof.",
            "arc--vert.",
            "mi-ABCD.",
        ] {
            assert!(!ends_sentence(ending, "fr"), "{ending}");
        }
        assert!(ends_sentence("rouge-cerise.", "fr"));
        let sentence = format!("Una {}azul-verde. ", "hoja ".repeat(49));
        let text = sentence.repeat(4);
        assert_eq!(text.split_sentence_bounds().count(), 4);
        let p = paragraph(&format!(
            "<p>{}</p>",
            text.replace("azul-verde.", "azul-prof.")
        ));
        let original = p.to_string();
        assert_eq!(
            retry_sentences(&p, "es", |_| panic!("unexpected inference")),
            Ok(None)
        );
        assert_eq!(p.to_string(), original);

        let p = paragraph(&format!("<p>{text}</p>"));
        assert_eq!(
            retry_sentences(&p, "es", |input| {
                assert!(input.split_whitespace().count() <= MAX_WORDS);
                Ok(Ok("A green leaf.".into()))
            }),
            Ok(Some(Ok(())))
        );
    }

    #[test]
    fn skips_unsafe_or_unbounded_splits_without_inference() {
        for html in [
            "<p>Une seule phrase.</p>",
            "<p><em>Un arbre pousse. Une fleur éclot.</em></p>",
            "<p>Voici Mme. Dupont.</p>",
            "<p>Un arbre pousse. <span class='linenum'>12</span> Une fleur éclot.</p>",
            "<p>Un arbre pousse. Une <span id='page'>fleur</span> éclot.</p>",
        ] {
            assert_eq!(
                retry_sentences(&paragraph(html), "fr", |_| panic!("unexpected retry")),
                Ok(None)
            );
        }
        let html = format!("<p>{}</p>", "Una hoja verde. ".repeat(600));
        assert_eq!(
            retry_sentences(&paragraph(&html), "es", |_| panic!("unexpected retry")),
            Ok(None)
        );
    }
}
