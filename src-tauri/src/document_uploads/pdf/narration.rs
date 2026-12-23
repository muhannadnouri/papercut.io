// Reconstruct logical narration text from PDF.js page fragments.

use icu_normalizer::ComposingNormalizer;
use regex::Regex;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::LazyLock;

use super::page_text::{
    catalog_number, trim_text_styles, PageTextBlock, PageTextLayer, TextStyleRun,
};

const SAME_LINE_Y_TOLERANCE: f32 = 0.45;
const WRAPPED_LINE_GAP_FACTOR: f32 = 0.9;
const WRAPPED_LINE_GAP_PADDING: f32 = 2.0;
const PAGE_EDGE_RATIO: f32 = 0.2;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PdfNarrationSegment {
    pub(crate) text: String,
    pub(crate) source_runs: Vec<PdfNarrationSourceRun>,
}

/// Maps UTF-16 offsets in reconstructed text back to one PDF.js text item.
///
/// Frontend source spans also use JavaScript string offsets, so counting UTF-16
/// here avoids corrupting later highlights for Arabic, CJK, and supplementary
/// Unicode characters. Ligatures remain isolated runs because one source glyph
/// can expand to multiple narration characters.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PdfNarrationSourceRun {
    pub(crate) page_index: u32,
    pub(crate) block_order: u32,
    pub(crate) start_offset: u32,
    pub(crate) end_offset: u32,
    pub(crate) source_start_offset: u32,
    pub(crate) source_end_offset: u32,
}

#[derive(Clone, Debug)]
struct SourcePiece {
    page_index: u32,
    block_order: u32,
    text: String,
    styles: Vec<TextStyleRun>,
}

#[derive(Clone, Debug)]
struct TextLine {
    page_index: u32,
    page_height: f32,
    top: f32,
    bottom: f32,
    height: f32,
    pieces: Vec<SourcePiece>,
}

impl TextLine {
    fn text(&self) -> String {
        self.pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect()
    }
}

#[derive(Default)]
struct SegmentBuilder {
    text: String,
    source_runs: Vec<PdfNarrationSourceRun>,
    pending_space: bool,
    text_offset: u32,
    omit_soft_hyphens: bool,
    joining_line: bool,
}

#[derive(PartialEq)]
pub(crate) enum LineJoin {
    Space,
    Joined,
    RemoveHyphen,
}

/// Rebuild paragraphs before shared TTS chunking so PDF visual line wrapping
/// does not become an audible model restart. Extraction order stays canonical:
/// geometry is used only to recognize lines, paragraph gaps, and page seams.
/// Two bounded sidecar passes collect intact compounds before reconstruction,
/// so evidence on later pages can preserve earlier compound-word hyphens.
pub(crate) fn reconstruct_narration_segments<E>(
    page_count: u32,
    mut read_page: impl FnMut(u32) -> Result<PageTextLayer, E>,
) -> Result<Vec<PdfNarrationSegment>, E> {
    let mut compounds = HashSet::new();
    let mut counts = std::collections::HashMap::new();
    for page_index in 0..page_count {
        let page = read_page(page_index)?;
        let structured = structured_page(&page);
        let lines = page_lines(page);
        let keys: HashSet<_> = margin_lines(&lines, structured)
            .map(|line| running_key(&line.text()))
            .filter(|key| key.chars().filter(|c| c.is_alphabetic()).count() >= 4)
            .collect();
        for key in keys {
            *counts.entry(key).or_insert(0usize) += 1;
        }
        for line in lines {
            collect_compounds(&line.text(), &mut compounds);
        }
    }

    let mut segments = Vec::new();
    let mut current = Vec::new();

    for page_index in 0..page_count {
        let page = read_page(page_index)?;
        let structured = structured_page(&page);
        let lines = page_lines(page);
        let skip: HashSet<_> = margin_lines(&lines, structured)
            .filter(|line| {
                counts
                    .get(&running_key(&line.text()))
                    .is_some_and(|n| *n >= 3)
            })
            .map(|line| line.pieces[0].block_order)
            .collect();
        for line in lines {
            if skip.contains(&line.pieces[0].block_order) {
                continue;
            }
            if current
                .last()
                .is_some_and(|previous| !continues_paragraph(previous, &line))
            {
                push_segment(&mut segments, std::mem::take(&mut current), &compounds);
            }
            current.push(line);
        }
    }
    push_segment(&mut segments, current, &compounds);
    Ok(segments)
}

/// Preserve visual line boundaries for page-level FTS text while reusing the
/// same inline-fragment and whitespace normalization as PDF narration.
#[cfg(test)]
pub(crate) fn reconstruct_search_text(page: PageTextLayer) -> String {
    search_text_lines(page, true).0
}

// Verify old derived text before repairing it from a saved page layer.
pub(crate) fn legacy_search_text(page: PageTextLayer) -> String {
    search_text_lines(page, false).0
}

/// Keep persisted search projections stable; narration-only repairs must not force an FTS migration.
fn search_text_lines(
    page: PageTextLayer,
    unicode_wraps: bool,
) -> (String, Vec<(TextLine, std::ops::Range<usize>)>) {
    let lines = page_lines(page);
    let mut text = String::new();
    let mut mapped: Vec<(TextLine, std::ops::Range<usize>)> = Vec::new();

    for (index, line) in lines.iter().enumerate() {
        let mut builder = SegmentBuilder::default();
        builder.push_line(line, LineJoin::Space);
        if builder.text.is_empty() {
            continue;
        }

        if !text.is_empty() {
            if index > 0
                && is_soft_hyphenated_wrap(&lines[index - 1], line)
                && (unicode_wraps || lines[index - 1].text().trim_end().ends_with('-'))
            {
                text.pop();
                if let Some((_, range)) = mapped.last_mut() {
                    range.end = text.len();
                }
            } else {
                text.push('\n');
            }
        }
        let start = text.len();
        text.push_str(&builder.text);
        mapped.push((line.clone(), start..text.len()));
    }

    (text, mapped)
}

/// Page-edge repetition is document-local evidence; page numbers alone cannot identify a header.
pub(crate) fn edge_keys(page: PageTextLayer) -> std::collections::HashSet<String> {
    page_lines(page)
        .iter()
        .filter(|line| edge(line))
        .map(|line| edge_key(&line.text()))
        .filter(|key| key.chars().count() >= 4)
        .collect()
}

/// Exact visual-line text is the key so reconstructed or ambiguous text
/// never inherits a style from an unrelated native span.
pub(crate) type ReadingStyles = std::collections::HashMap<String, Vec<TextStyleRun>>;

pub(crate) fn reading_styles(page: PageTextLayer) -> ReadingStyles {
    let mut result = ReadingStyles::new();
    let mut seen = HashSet::new();
    for line in page_lines(page) {
        let text = line.text();
        let key = text.trim().to_owned();
        if !seen.insert(key.clone()) {
            result.remove(&key);
            continue;
        }
        let mut offset = 0;
        let mut styles = Vec::new();
        for piece in line.pieces {
            styles.extend(piece.styles.into_iter().map(|mut run| {
                run.start += offset;
                run.end += offset;
                run
            }));
            offset += piece.text.len();
        }
        trim_text_styles(&text, &mut styles);
        if !styles.is_empty() {
            result.insert(key, styles);
        }
    }
    result
}

/// Exact boundary lines provide geometry evidence for reading-copy joins.
#[derive(Default)]
pub(crate) struct ReadingSeamEdges {
    pub(crate) top: HashSet<String>,
    pub(crate) bottom: HashSet<String>,
    pub(crate) hanging: HashSet<String>,
}

pub(crate) fn reading_seam_edges(page: PageTextLayer) -> ReadingSeamEdges {
    let mut edges = ReadingSeamEdges::default();
    // Carry exact continuation evidence through export without modifying
    // persisted layouts or the source text used by Find.
    for pair in page.blocks.windows(2) {
        let [previous, current] = pair else { continue };
        let text = current.text.trim();
        if !text.contains([',', '،']) || !super::page_text::navigation_entry(text) {
            continue;
        }
        let [x, y, w, h] = previous.bounds;
        let [left, top, width, _] = current.bounds;
        let indent = if super::page_text::predominantly_arabic(text.chars()) {
            x + w - left - width
        } else {
            left - x
        };
        let same_column = left < x + w && left + width > x;
        if same_column && top > y + h * 0.5 && top <= y + h * 2. && indent > h * 0.8 {
            edges.hanging.insert(text.into());
        }
    }
    for line in page_lines(page) {
        // A short line in the running-header band may be a damaged header.
        if line.top <= line.page_height * PAGE_EDGE_RATIO
            && (line.top >= line.page_height * 0.09 || line.text().split_whitespace().count() >= 6)
        {
            edges.top.insert(line.text().trim().to_owned());
        }
        if line.bottom >= line.page_height * (1.0 - PAGE_EDGE_RATIO) {
            edges.bottom.insert(line.text().trim().to_owned());
        }
    }
    edges
}

/// Use the same sentence-ending policy as PDF narration. Geometry permits
/// punctuation and capitalized continuations that the legacy text-only rule missed.
pub(crate) fn reading_continues(previous: &str, next: &str, at_page_edges: bool) -> bool {
    let previous = previous.trim_end();
    let next = next.trim_start();
    if ends_sentence(previous)
        || catalog_number(next).is_some()
        || inline_index_reference(previous)
        || index_cross_reference(previous)
    {
        return false;
    }
    let last = previous.chars().next_back();
    let legacy = last.is_some_and(|c| {
        c.is_alphabetic() || matches!(c, '-' | '\u{2010}' | '\u{2011}' | '\u{ad}')
    }) && next.starts_with(char::is_lowercase);
    let first = next
        .trim_start_matches(['"', '\'', '“', '‘', '«', '('])
        .chars()
        .next();
    let continued_capital = last.is_some_and(|c| ",;:،؛—–".contains(c))
        || previous
            .split_whitespace()
            .last()
            .is_some_and(|word| word.starts_with(char::is_uppercase));
    legacy
        || (at_page_edges
            && previous.split_whitespace().count() >= 4
            && next.split_whitespace().count() >= 2
            && first.is_some_and(|c| c.is_alphabetic() && (!c.is_uppercase() || continued_capital))
            && last.is_some_and(|c| c.is_alphanumeric() || ",;:،؛—–-‐‑)]’”".contains(c)))
}

/// Candidate running furniture in page margins, excluding larger display text.
#[derive(Default)]
pub(crate) struct ReadingMargins {
    pub top: Vec<String>,
    pub bottom: Vec<String>,
}

impl ReadingMargins {
    pub fn lines(&self) -> impl Iterator<Item = &String> {
        self.top.iter().chain(&self.bottom)
    }
}

pub(crate) fn reading_edges(page: PageTextLayer) -> ReadingMargins {
    let structured = structured_page(&page);
    let mut margins = ReadingMargins::default();
    for line in margin_lines(&page_lines(page), structured) {
        if line.top < line.page_height * 0.16 {
            margins.top.push(line.text());
        } else {
            margins.bottom.push(line.text());
        }
    }
    margins
}

// Mixed pages include verified stamps in display coordinates. Table cells
// and form labels can also repeat at the same positions on every page.
pub(super) fn structured_page(page: &PageTextLayer) -> bool {
    use super::{page_text::PageOcr, ReadingBlock};
    page.ocr.as_ref().is_some_and(
        |PageOcr::Myna {
             block_rotations,
             text_rotation,
             reading_layout,
             ..
         }| {
            *text_rotation != 0
                || !block_rotations.is_empty()
                || reading_layout
                    .iter()
                    .flatten()
                    .any(|b| matches!(b, ReadingBlock::Table { .. } | ReadingBlock::Contents(_)))
        },
    )
}

/// Collect candidates for comparison across pages. Position alone would
/// mistake chapter openings and the last lines of short pages for furniture.
fn margin_lines(lines: &[TextLine], structured: bool) -> impl Iterator<Item = &TextLine> {
    let mut heights: Vec<_> = lines.iter().map(|line| line.height).collect();
    heights.sort_by(f32::total_cmp);
    let typical = heights.get(heights.len() / 2).copied().unwrap_or_default();
    // Few lines provide little evidence that repeated text is furniture.
    let sparse = lines.len() < 8;
    // A long form can have many isolated fields but no closely set prose.
    let close_pairs = lines
        .windows(2)
        .filter(|pair| {
            let gap = pair[1].top - pair[0].bottom;
            (0.0..=typical).contains(&gap)
        })
        .count();
    let isolated_fields = close_pairs * 2 < lines.len();
    lines.iter().filter(move |line| {
        let in_body = line.top >= line.page_height * 0.16 && line.bottom <= line.page_height * 0.87;
        let display_size = line.height > typical * 1.2;
        if structured || lines.len() < 4 || in_body || display_size || (sparse && !edge(line)) {
            return false;
        }
        let text = line.text();
        let short = text.split_whitespace().take(9).count() <= 8;
        // Body-sized decisions repeat on forms, even in the outer margin.
        let body_size = line.height >= typical * 0.95;
        if (sparse || isolated_fields)
            && short
            && body_size
            && !text.trim().chars().all(char::is_numeric)
        {
            return false;
        }
        let spaced = text
            .split_whitespace()
            .filter(|s| s.chars().count() == 1)
            .take(4)
            .count()
            == 4;
        text.len() <= 2048 && (short || edge(line) || (spaced && text.chars().count() <= 80))
    })
}

/// Comparison only. Keep the original glyphs and source offsets in every layer.
pub(crate) fn running_key(text: &str) -> String {
    ComposingNormalizer::new_nfkc()
        .normalize(text)
        .chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '\u{0640}' | '\u{064b}'..='\u{0652}' | '\u{200e}' | '\u{200f}' | '\u{061c}'
                )
        })
        .flat_map(char::to_lowercase)
        .collect()
}

fn edge(line: &TextLine) -> bool {
    line.top < line.page_height * 0.07 || line.bottom > line.page_height * 0.92
}

fn edge_key(text: &str) -> String {
    running_key(text)
        .chars()
        .filter(|ch| !ch.is_numeric())
        .collect()
}

/// Classify derived spans without sorting columns or changing canonical text/reader offsets.
/// Small bottom notes, repeated edge furniture and dense navigation/citation lists stay literal-searchable.
pub(crate) fn search_content(
    page: PageTextLayer,
    repeated: &std::collections::HashSet<String>,
) -> (String, Vec<std::ops::Range<usize>>) {
    prepare_search_page(page).finish(repeated)
}

/// Retain only the projected text and candidate ranges until all running headers are known.
pub(crate) struct SearchPage {
    text: String,
    ranges: Vec<(std::ops::Range<usize>, Option<String>)>,
    edges: std::collections::HashSet<String>,
}

/// Keep literal text intact for Find and source mapping. Defer the decision
/// about running headers until we have evidence from the whole book. This
/// lets the caller drop each decoded layer, including images, after one read.
pub(crate) fn prepare_search_page(page: PageTextLayer) -> SearchPage {
    let (text, mapped) = search_text_lines(page, true);
    let mut edges = std::collections::HashSet::new();
    // shortcut: small bottom captions can resemble notes; refine against annotated layout failures.
    let mut heights = mapped
        .iter()
        .filter(|(line, _)| !edge(line))
        .map(|(line, _)| line.height)
        .collect::<Vec<_>>();
    heights.sort_by(f32::total_cmp);
    let typical = heights.get(heights.len() / 2).copied().unwrap_or(0.0);
    let contents_lines = mapped
        .iter()
        .filter(|(line, _)| {
            let value = line.text();
            value
                .split_whitespace()
                .last()
                .is_some_and(|last| last.chars().all(|ch| ch.is_numeric()))
                && value.split_whitespace().count() >= 2
        })
        .count();
    // A numeric table is not navigation: require repeated dot leaders as well as page-like endings.
    let leaders = text.matches(". . .").count() + text.matches("...").count();
    let toc = contents_lines >= 8 && contents_lines * 2 >= mapped.len() && leaders >= 2;
    let values = mapped
        .iter()
        .map(|(line, _)| line.text())
        .collect::<Vec<_>>();
    let citations = values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| {
            let number = value
                .trim_start()
                .strip_prefix('[')
                .and_then(|rest| rest.split_once(']'))
                .filter(|(number, _)| {
                    !number.is_empty() && number.chars().all(|ch| ch.is_ascii_digit())
                })
                .and_then(|(number, _)| number.parse::<u32>().ok());
            number.map(|number| (index, number))
        })
        .collect::<Vec<_>>();
    let links = text.matches("https://").count()
        + text.matches("http://").count()
        + text.matches("doi:").count();
    let printed = citations
        .iter()
        .enumerate()
        .filter(|(position, (start, _))| {
            let end = citations
                .get(position + 1)
                .map_or(values.len(), |next| next.0);
            printed_reference(&values[*start..end].join(" "))
        })
        .count();
    let sequential = citations
        .windows(2)
        .all(|pair| pair[0].1.checked_add(1) == Some(pair[1].1));
    let reference_start = (citations.len() >= 3
        && (links >= 2 || (sequential && printed >= 3 && printed * 2 >= citations.len())))
    .then(|| {
        if citations[0].0 <= 1 {
            0
        } else {
            citations[0].0
        }
    });
    let index_page = subject_index(&values);
    let mut candidates = Vec::new();
    for (index, (line, range)) in mapped.into_iter().enumerate() {
        let key = edge(&line).then(|| edge_key(&values[index]));
        if let Some(key) = &key {
            if key.chars().count() >= 4 {
                edges.insert(key.clone());
            }
            if values[index].trim().chars().all(|ch| ch.is_numeric()) {
                continue;
            }
        }
        let note = line.top > line.page_height * 0.7 && line.height < typical * 0.85;
        let in_references = reference_start.is_some_and(|start| index >= start);
        let body_prose = !(toc || index_page || note || in_references);
        if body_prose {
            candidates.push((range, key));
        }
    }
    SearchPage {
        text,
        ranges: candidates,
        edges,
    }
}

/// Count distinct pages, so a title at both edges of one page casts one vote.
/// Merge adjacent body ranges only after excluding repeated edges. A merge
/// across an excluded line would put the header back into body search.
pub(crate) fn finish_search_pages(
    mut pages: Vec<SearchPage>,
) -> impl Iterator<Item = (String, Vec<std::ops::Range<usize>>)> {
    let mut counts = std::collections::HashMap::new();
    for page in &mut pages {
        for key in page.edges.drain() {
            *counts.entry(key).or_insert(0usize) += 1;
        }
    }
    let repeated = counts
        .into_iter()
        .filter_map(|(key, count)| (count >= 3).then_some(key))
        .collect();
    pages.into_iter().map(move |page| page.finish(&repeated))
}

impl SearchPage {
    fn finish(
        self,
        repeated: &std::collections::HashSet<String>,
    ) -> (String, Vec<std::ops::Range<usize>>) {
        let text = self.text;
        let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
        for (range, key) in self.ranges {
            if key.is_some_and(|key| repeated.contains(&key)) {
                continue;
            }
            if let Some(previous) = ranges.last_mut() {
                if text[previous.end..range.start].trim().is_empty() {
                    previous.end = range.end;
                    continue;
                }
            }
            ranges.push(range);
        }
        (text, ranges)
    }
}

/// Printed references need a dated, quoted title after an author separator, not merely numbers or domains.
fn printed_reference(text: &str) -> bool {
    let Some((_, title)) = text.split_once(':') else {
        return false;
    };
    let quoted = (title.contains('“') && title.contains('”')) || title.matches('"').count() >= 2;
    quoted
        && text
            .split(|ch: char| !ch.is_ascii_digit())
            .any(|number| number.len() == 4 && matches!(number.as_bytes()[0], b'1' | b'2'))
}

fn unfinished_label(line: &str) -> bool {
    line.ends_with(['-', '‐', '\u{ad}']) || (line.contains('(') && !line.contains(')'))
}

// In dense indexes a line with a locator can finish a wrapped label.
// Require evidence that the preceding entry actually ended before splitting.
pub(crate) fn index_entry_complete(line: &str) -> bool {
    let line = line.trim();
    if unfinished_label(line) || line.ends_with([',', '،', '–', '—']) {
        return false;
    }
    let token = line.split_whitespace().next_back().unwrap_or_default();
    index_cross_reference(line)
        || inline_index_reference(line)
        || super::page_text::navigation_entry(line)
        || super::page_text::page_number(token).is_some()
        || page_references(token)
}

// A cross-reference can close an entry without a final page number.
// Require a delimiter and a target, since "see also" may itself wrap.
fn inline_index_reference(line: &str) -> bool {
    let Some((label, tail)) = line.rsplit_once([';', '؛', ',', '،']) else {
        return false;
    };
    if !label.chars().any(char::is_alphabetic) {
        return false;
    }
    let tail = tail.trim().to_lowercase();
    let Some(rest) = tail
        .strip_prefix("see ")
        .or_else(|| tail.strip_prefix("انظر "))
    else {
        return false;
    };
    let target = rest.trim().trim_start_matches([':', '：']).trim();
    let first = target
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_end_matches([':', '：']);
    let target = if matches!(first, "also" | "أيضا" | "أيضًا" | "أيضاً" | "ايضا")
    {
        target[first.len()..].trim_start_matches([' ', ':'])
    } else {
        target
    };
    target.chars().any(char::is_alphabetic)
}

#[test]
fn cross_references_need_a_destination_before_the_next_subject() {
    for line in [
        "Harbor, 12; see also Port",
        "Harbor (see also Port)",
        "Harbor, see Port",
        "الميناء، ١٢؛ انظر أيضًا المرفأ",
    ] {
        assert!(index_entry_complete(line), "{line}");
        assert!(!reading_continues(line, "Boats, 13", true));
        assert!(!reading_continues(line, "المراكب، ١٣", true));
    }
    for line in [
        "Harbor, 12; see also",
        "Harbor, 12; see also:",
        "Harbor (see also",
        "Harbor, see",
        "الميناء، ١٢؛ انظر أيضًا",
        "Coast, north of",
    ] {
        assert!(!index_entry_complete(line), "{line}");
    }
}

/// Combine independent page-list cues; numbers alone cannot distinguish an index from a table.
fn subject_index(lines: &[String]) -> bool {
    // Join only cued wraps for classification; canonical text and source locators stay untouched.
    let mut logical: Vec<String> = Vec::new();
    for line in lines {
        let value = line.trim();
        if let Some(previous) = logical.last_mut() {
            let wrapping = (page_references(value)
                && (index_entry(previous).is_none() || previous.ends_with(',')))
                || unfinished_label(previous);
            if wrapping {
                let joined = format!("{previous} {value}");
                if index_entry(&joined).is_some() || index_cross_reference(&joined) {
                    *previous = joined;
                    continue;
                }
            }
        }
        logical.push(value.to_owned());
    }
    let entries = logical
        .iter()
        .filter_map(|line| index_entry(line))
        .collect::<Vec<_>>();
    let cross_references = logical
        .iter()
        .filter(|line| index_cross_reference(line))
        .count();
    // shortcut: qualified dense indexes only; uncued wraps and other reference syntax need annotated layouts.
    entries.len() >= 8
        && (entries.len() + cross_references) * 2 >= logical.len()
        && !logical.iter().any(|line| {
            line.split_whitespace().count() > 10
                || line
                    .trim_end()
                    .ends_with(['.', '?', '!', '؟', '。', '！', '？'])
                || (index_entry(line).is_none()
                    && !index_cross_reference(line)
                    && line
                        .split_whitespace()
                        .filter(|word| word.chars().all(|ch| ch.is_ascii_digit()))
                        .count()
                        >= 2)
        })
        && entries.iter().filter(|(_, multiple)| *multiple).count() >= 2
        && entries
            .iter()
            .filter(|(label, _)| label.contains('(') && label.contains(')'))
            .count()
            >= 2
        && entries
            .windows(2)
            .filter(|pair| pair[0].0.to_lowercase() <= pair[1].0.to_lowercase())
            .count()
            * 2
            >= entries.len() - 1
}

/// Parenthesized publisher cross-references count as navigation only on an independently qualified index page.
fn index_cross_reference(text: &str) -> bool {
    let Some((label, reference)) = text.strip_suffix(')').and_then(|text| text.split_once('('))
    else {
        return false;
    };
    let Some(target) = reference
        .strip_prefix("see ")
        .or_else(|| reference.strip_prefix("See "))
    else {
        return false;
    };
    let label = label.trim();
    let target = target.strip_prefix("also ").unwrap_or(target);
    (label.is_empty()
        || (label.starts_with(char::is_alphabetic) && label.split_whitespace().count() <= 8))
        && target.starts_with(char::is_alphabetic)
        && !text.chars().any(|ch| {
            ch.is_ascii_digit()
                || matches!(ch, '.' | ':' | ';' | '!' | '?' | '؟' | '。' | '！' | '？')
        })
        && !reference.contains(['(', ')'])
}

/// Validate single page numbers and comma/range lists; whitespace-only numeric columns remain tables.
fn page_references(pages: &str) -> bool {
    !pages.is_empty()
        && pages.split([',', '-', '–', '—']).all(|part| {
            let part = part.trim();
            !part.is_empty()
                && part.chars().all(|ch| ch.is_ascii_digit())
                && part.parse::<u32>().is_ok_and(|page| page > 0)
        })
}

/// Separate a short subject label from comma/range page references; retain original UTF-8 text untouched.
fn index_entry(text: &str) -> Option<(&str, bool)> {
    let text = text.trim();
    let start = text
        .char_indices()
        .rev()
        .find(|(_, ch)| !ch.is_ascii_digit() && !matches!(ch, ' ' | ',' | '-' | '–' | '—'))
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    let (label, pages) = text.split_at(start);
    let label = label.trim_end_matches([' ', ',']);
    let pages = pages.trim_matches([' ', ',']);
    if !label.starts_with(char::is_alphabetic)
        || label.split_whitespace().count() > 8
        || label
            .chars()
            .any(|ch| ch.is_ascii_digit() || matches!(ch, '.' | ':' | ';' | '!' | '?'))
        || !page_references(pages)
    {
        return None;
    }
    Some((label, pages.contains([',', '-', '–', '—'])))
}

/// Group adjacent PDF.js items into visual lines while honoring explicit EOL
/// markers. This rejoins inline font/ligature fragments without reordering
/// columns or trusting whitespace-only extraction items as narration.
fn page_lines(mut page: PageTextLayer) -> Vec<TextLine> {
    page.blocks.sort_by_key(|block| block.order);
    let mut lines = Vec::new();
    let mut current: Option<TextLine> = None;

    for block in page.blocks {
        let explicit_break = block.text.ends_with('\r') || block.text.ends_with('\n');
        let text = block
            .text
            .trim_end_matches(|character| matches!(character, '\r' | '\n'))
            .to_string();

        if current
            .as_ref()
            .is_some_and(|line| !same_visual_line(line, &block))
        {
            push_line(&mut lines, current.take());
        }

        if !text.is_empty() {
            let top = block.bounds[1];
            let bottom = top + block.bounds[3];
            let line = current.get_or_insert_with(|| TextLine {
                page_index: page.page_index,
                page_height: page.height,
                top,
                bottom,
                height: block.bounds[3],
                pieces: Vec::new(),
            });
            line.top = line.top.min(top);
            line.bottom = line.bottom.max(bottom);
            line.height = line.height.max(block.bounds[3]);
            line.pieces.push(SourcePiece {
                page_index: page.page_index,
                block_order: block.order,
                text,
                styles: block.styles,
            });
        }

        if explicit_break {
            push_line(&mut lines, current.take());
        }
    }

    push_line(&mut lines, current);
    lines
}

fn same_visual_line(line: &TextLine, block: &PageTextBlock) -> bool {
    let line_center = (line.top + line.bottom) / 2.0;
    let block_center = block.bounds[1] + block.bounds[3] / 2.0;
    (line_center - block_center).abs() <= line.height.max(block.bounds[3]) * SAME_LINE_Y_TOLERANCE
}

fn push_line(lines: &mut Vec<TextLine>, line: Option<TextLine>) {
    if let Some(line) = line.filter(|line| {
        line.pieces
            .iter()
            .any(|piece| !piece.text.trim().is_empty())
    }) {
        lines.push(line);
    }
}

/// Keep normal leading together, but split on paragraph spacing or a backwards
/// vertical jump such as moving from the bottom of one column to the next.
/// Cross-page joins are deliberately conservative and require prose at both
/// page edges plus an unfinished prior sentence.
fn continues_paragraph(previous: &TextLine, next: &TextLine) -> bool {
    if previous.page_index == next.page_index {
        if next.top + previous.height.min(next.height) < previous.top {
            return false;
        }
        let gap = (next.top - previous.bottom).max(0.0);
        return gap
            <= previous.height.max(next.height) * WRAPPED_LINE_GAP_FACTOR
                + WRAPPED_LINE_GAP_PADDING;
    }

    next.page_index == previous.page_index + 1
        && previous.bottom >= previous.page_height * (1.0 - PAGE_EDGE_RATIO)
        && next.top <= next.page_height * PAGE_EDGE_RATIO
        && previous.text().split_whitespace().count() >= 4
        && next.text().split_whitespace().count() >= 2
        && !ends_sentence(&previous.text())
}

/// Match PDF.js's conservative broken-word rule at genuine visual line
/// boundaries. Same-line compounds retain their hyphen.
fn is_soft_hyphenated_wrap(previous: &TextLine, next: &TextLine) -> bool {
    if !continues_paragraph(previous, next) {
        return false;
    }

    let previous_text = previous.text();
    let mut previous_chars = previous_text.trim_end().chars().rev();
    if !matches!(previous_chars.next(), Some('-' | '\u{2010}' | '\u{2011}')) {
        return false;
    }
    let Some(before) = previous_chars.next() else {
        return false;
    };
    let Some(after) = next.text().trim_start().chars().next() else {
        return false;
    };

    is_word_wrap_case(before, after)
}

/// Search keeps its existing adjacent-glyph policy; narration can pass the letters beneath accent marks.
fn is_word_wrap_case(before: char, after: char) -> bool {
    (before.is_lowercase() && after.is_lowercase())
        || (before.is_uppercase() && after.is_alphabetic())
}

/// Classify marks without normalizing glyphs or duplicating Unicode tables in source-offset-sensitive code.
fn is_combining_mark(ch: char) -> bool {
    if ch.is_ascii() {
        return false;
    }
    static MARK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\p{M}").expect("Unicode mark pattern"));
    let mut encoded = [0; 4];
    MARK.is_match(ch.encode_utf8(&mut encoded))
}

/// Evidence collection and line joining must agree that accents belong to their word.
fn is_word_character(ch: char) -> bool {
    ch.is_alphabetic() || is_combining_mark(ch)
}

/// These visible hyphens share compound evidence; a discretionary soft hyphen is never evidence.
fn is_compound_hyphen(ch: char) -> bool {
    matches!(ch, '-' | '\u{2010}' | '\u{2011}')
}

/// Compare intact/wrapped spellings across font fragments without rewriting their source glyphs.
/// NFC applies only to evidence keys so equivalent accents match without moving narration source offsets.
fn compound_key(before: &str, after: &str) -> String {
    let mut key = String::new();
    for ch in before.chars().chain(['-']).chain(after.chars()) {
        if let Some(expanded) = expanded_ligature(ch) {
            key.push_str(expanded);
        } else {
            key.extend(ch.to_lowercase());
        }
    }
    ComposingNormalizer::new_nfc().normalize(&key).into_owned()
}

/// Collect intact spelling evidence while visual line boundaries still exist.
pub(crate) fn collect_compounds(text: &str, compounds: &mut HashSet<String>) {
    for token in text.split(|ch| !is_word_character(ch) && !is_compound_hyphen(ch)) {
        let parts = token.split(is_compound_hyphen).collect::<Vec<_>>();
        for pair in parts.windows(2) {
            if !pair[0].is_empty() && !pair[1].is_empty() {
                compounds.insert(compound_key(pair[0], pair[1]));
            }
        }
    }
}

/// Explicit soft/nonbreaking semantics and intact compounds outrank the ambiguous case-based fallback.
fn narration_line_join(
    previous: &TextLine,
    next: &TextLine,
    compounds: &HashSet<String>,
) -> LineJoin {
    if !continues_paragraph(previous, next) {
        return LineJoin::Space;
    }
    let previous_text = previous.text();
    let next_text = next.text();
    visual_line_join(&previous_text, &next_text, compounds)
}

pub(crate) fn visual_line_join(
    previous_text: &str,
    next_text: &str,
    compounds: &HashSet<String>,
) -> LineJoin {
    let mut chars = previous_text.trim_end().chars();
    let Some(hyphen) = chars.next_back() else {
        return LineJoin::Space;
    };
    if !is_compound_hyphen(hyphen) && hyphen != '\u{ad}' {
        return LineJoin::Space;
    }
    let before = chars
        .as_str()
        .rsplit(|ch| !is_word_character(ch))
        .next()
        .unwrap_or("");
    let after = next_text
        .trim_start()
        .split(|ch| !is_word_character(ch))
        .next()
        .unwrap_or("");
    let (Some(before_letter), Some(after_letter)) = (
        before.chars().rev().find(|ch| !is_combining_mark(*ch)),
        after.chars().find(|ch| !is_combining_mark(*ch)),
    ) else {
        return LineJoin::Space;
    };
    if hyphen == '\u{ad}' {
        // Soft hyphens are already omitted by the narration builder.
        return LineJoin::Joined;
    }
    if hyphen == '\u{2011}' || compounds.contains(&compound_key(before, after)) {
        return LineJoin::Joined;
    }
    // shortcut: unseen compounds remain ambiguous; add lexical evidence only against demonstrated failures.
    if is_word_wrap_case(before_letter, after_letter) {
        LineJoin::RemoveHyphen
    } else {
        LineJoin::Space
    }
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end()
        .trim_end_matches(|character| {
            matches!(
                character,
                '"' | '\'' | '”' | '’' | '»' | ')' | ']' | '）' | '】' | '」' | '』' | '》'
            )
        })
        .chars()
        .last()
        .is_some_and(|character| {
            matches!(
                character,
                '.' | '!' | '?' | '؟' | '。' | '！' | '？' | '।' | '॥'
            )
        })
}

/// Resolve line joins while original line boundaries still exist, before generic chunking loses them.
fn push_segment(
    segments: &mut Vec<PdfNarrationSegment>,
    lines: Vec<TextLine>,
    compounds: &HashSet<String>,
) {
    let mut builder = SegmentBuilder {
        omit_soft_hyphens: true,
        ..Default::default()
    };
    for (index, line) in lines.iter().enumerate() {
        let join = if index == 0 {
            LineJoin::Space
        } else {
            narration_line_join(&lines[index - 1], line, compounds)
        };
        builder.push_line(line, join);
    }
    if !builder.text.is_empty() {
        segments.push(PdfNarrationSegment {
            text: builder.text,
            source_runs: builder.source_runs,
        });
    }
}

impl SegmentBuilder {
    /// Remove a hyphen before appending the next line, so only its final source run needs shortening.
    /// Joining also suppresses leading layout whitespace across separately extracted items.
    fn push_line(&mut self, line: &TextLine, join: LineJoin) {
        if join == LineJoin::RemoveHyphen {
            self.text.pop();
            self.text_offset -= 1;
            let run = self
                .source_runs
                .last_mut()
                .expect("a narrated hyphen has a source run");
            run.end_offset -= 1;
            run.source_end_offset -= 1;
            if run.start_offset == run.end_offset {
                self.source_runs.pop();
            }
        }
        self.pending_space = !self.text.is_empty() && join == LineJoin::Space;
        self.joining_line = join != LineJoin::Space;
        for piece in &line.pieces {
            self.push_piece(piece);
        }
    }

    /// Collapse layout whitespace while retaining source offsets for every
    /// visible run. Spaces inserted between wrapped lines intentionally have no
    /// source run; later highlighting simply bridges to the next mapped glyph.
    fn push_piece(&mut self, piece: &SourcePiece) {
        let mut source_offset = 0u32;
        for character in piece.text.chars() {
            let source_units = character.len_utf16() as u32;
            if self.omit_soft_hyphens && character == '\u{ad}' {
                source_offset += source_units;
                continue;
            }
            if character.is_whitespace() {
                self.pending_space = !self.text.is_empty() && !self.joining_line;
                source_offset += source_units;
                continue;
            }

            self.joining_line = false;
            if self.pending_space {
                self.text.push(' ');
                self.text_offset += 1;
                self.pending_space = false;
            }

            let start_offset = self.text_offset;
            let output_units = if let Some(expanded) = expanded_ligature(character) {
                self.text.push_str(expanded);
                expanded.encode_utf16().count() as u32
            } else {
                self.text.push(character);
                source_units
            };
            self.text_offset += output_units;
            let end_offset = self.text_offset;
            self.push_source_run(
                piece,
                start_offset,
                end_offset,
                source_offset,
                source_offset + source_units,
                output_units == source_units,
            );
            source_offset += source_units;
        }
    }

    fn push_source_run(
        &mut self,
        piece: &SourcePiece,
        start_offset: u32,
        end_offset: u32,
        source_start_offset: u32,
        source_end_offset: u32,
        merge_allowed: bool,
    ) {
        if merge_allowed {
            if let Some(previous) = self.source_runs.last_mut().filter(|previous| {
                previous.page_index == piece.page_index
                    && previous.block_order == piece.block_order
                    && previous.end_offset == start_offset
                    && previous.source_end_offset == source_start_offset
                    && previous.end_offset - previous.start_offset
                        == previous.source_end_offset - previous.source_start_offset
            }) {
                previous.end_offset = end_offset;
                previous.source_end_offset = source_end_offset;
                return;
            }
        }

        self.source_runs.push(PdfNarrationSourceRun {
            page_index: piece.page_index,
            block_order: piece.block_order,
            start_offset,
            end_offset,
            source_start_offset,
            source_end_offset,
        });
    }
}

fn expanded_ligature(character: char) -> Option<&'static str> {
    Some(match character {
        'ﬀ' => "ff",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        'ﬃ' => "ffi",
        'ﬄ' => "ffl",
        'ﬅ' => "ft",
        'ﬆ' => "st",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_copy_joins_unfinished_sentences_with_edge_evidence() {
        assert!(reading_continues(
            "The party crossed the river,",
            "Following the northern road",
            true
        ));
        assert!(!reading_continues(
            "The party crossed the river,",
            "Following the northern road",
            false
        ));
        assert!(!reading_continues(
            "The party crossed the river.",
            "Following the northern road",
            true
        ));
        assert!(!reading_continues(
            "The party crossed the river",
            "A separate paragraph begins",
            true
        ));
        assert!(!reading_continues(
            "The title and its author name",
            "Book 2 Another Title",
            true
        ));
        assert!(reading_continues(
            "هذه جملة عربية طويلة،",
            "تستمر في الصفحة التالية",
            true
        ));
        assert!(!reading_continues(
            "هذه جملة عربية طويلة؟",
            "تستمر في الصفحة التالية",
            true
        ));
    }

    #[test]
    fn export_edges_preserve_large_chapter_headings() {
        let page = layer(
            0,
            vec![
                block(
                    0,
                    "A Long Running Header With Multiple Contributors And More Words\n",
                    30.0,
                    10.0,
                ),
                block(1, "Chapter Title\n", 95.0, 18.0),
                block(
                    2,
                    "A long sentence near the upper margin that belongs to the body.\n",
                    110.0,
                    10.0,
                ),
                block(3, "More body text.\n", 215.0, 10.0),
            ],
        );
        assert_eq!(
            reading_edges(page).top,
            vec!["A Long Running Header With Multiple Contributors And More Words"]
        );
    }

    #[test]
    fn derived_body_ranges_keep_source_order_but_exclude_bottom_notes_and_furniture() {
        let page = layer(
            0,
            vec![
                block(0, "i. A footnote citation.\n", 700.0, 8.0),
                block(1, "港 Electric ferries serve the island.\n", 100.0, 12.0),
                block(2, "Tickets are available at the harbor.\n", 116.0, 12.0),
                block(3, "Harbor Guide | 12", 760.0, 10.0),
            ],
        );
        let repeated = std::collections::HashSet::from([edge_key("Harbor Guide |")]);
        let canonical = reconstruct_search_text(page.clone());
        let (text, ranges) = search_content(page, &repeated);
        assert_eq!(text, canonical);
        assert!(text.starts_with("i. A footnote"));
        let body = crate::document_uploads::search_content::body_text(&text, &ranges);
        assert!(body.starts_with("港 Electric ferries"));
        assert!(!body.contains("footnote") && !body.contains("Harbor Guide"));
        assert!(crate::document_uploads::search_content::ranges(
            &text,
            Some(&serde_json::to_string(&ranges).unwrap())
        )
        .is_ok());
    }

    #[test]
    fn navigation_and_citation_lists_are_auxiliary_but_numeric_tables_are_not() {
        let table = (0..10)
            .map(|i| {
                block(
                    i,
                    &format!("Route {i} {}\n", i + 10),
                    100.0 + i as f32 * 16.0,
                    12.0,
                )
            })
            .collect::<Vec<_>>();
        let (_, ranges) = search_content(layer(0, table.clone()), &Default::default());
        assert!(!ranges.is_empty());
        let toc = (0..10)
            .map(|i| {
                block(
                    i,
                    &format!("Route {i} . . . . . {}\n", i + 10),
                    100.0 + i as f32 * 16.0,
                    12.0,
                )
            })
            .collect();
        assert!(search_content(layer(0, toc), &Default::default())
            .1
            .is_empty());
        let references = (0..4)
            .map(|i| {
                block(
                    i,
                    &format!("[{}] Author. https://example.org/{i}\n", i + 1),
                    100.0 + i as f32 * 16.0,
                    12.0,
                )
            })
            .collect();
        assert!(search_content(layer(0, references), &Default::default())
            .1
            .is_empty());
        assert_eq!(
            edge_keys(layer(0, vec![block(0, "Harbor Guide | 14", 760.0, 10.0)])),
            edge_keys(layer(1, vec![block(0, "Harbor Guide | 15", 760.0, 10.0)]))
        );
    }

    #[test]
    fn repeated_decisions_survive_in_narration_and_export() {
        for (warning, top) in [
            ("NOT APPROVED", 720.),
            ("NOT APPROVED", 750.),
            ("غير معتمد", 750.),
            ("غير معتمد", 25.),
        ] {
            let pages: Vec<_> = (0..3)
                .map(|i| {
                    layer(
                        i,
                        vec![
                            block(0, "Account", 100., 12.),
                            block(1, "Item", 240., 12.),
                            block(2, "Total", 340., 12.),
                            block(3, warning, top, 12.),
                        ],
                    )
                })
                .collect();
            assert!(reading_edges(pages[0].clone()).lines().next().is_none());
            let spoken = reconstruct(pages);
            assert_eq!(
                spoken.iter().filter(|s| s.text.contains(warning)).count(),
                3
            );
        }
    }

    #[test]
    fn eight_fields_keep_body_sized_decisions_but_dense_prose_loses_running_titles() {
        for warning in ["NOT APPROVED", "غير معتمد"] {
            for spacing in [80., 16.] {
                let warning = if spacing == 80. {
                    warning
                } else {
                    "Harbor Guide"
                };
                let pages = (0..3)
                    .map(|i| {
                        let mut fields: Vec<_> = (0..7)
                            .map(|j| block(j, "Field\n", 160. + j as f32 * spacing, 12.))
                            .collect();
                        fields.push(block(7, warning, 750., 12.));
                        layer(i, fields)
                    })
                    .collect::<Vec<_>>();
                let is_form = spacing == 80.;
                assert_eq!(
                    reading_edges(pages[0].clone()).lines().next().is_none(),
                    is_form
                );
                let spoken = reconstruct(pages);
                assert_eq!(spoken.iter().any(|s| s.text.contains(warning)), is_form);
            }
        }
    }

    #[test]
    fn narration_skips_spaced_margins_but_keeps_title_and_source_runs() {
        let pages = ["S U M M E R", "Summ er", "SUMMER"]
            .into_iter()
            .enumerate()
            .map(|(i, title)| {
                layer(
                    i as u32,
                    vec![
                        block(0, title, 30., 10.),
                        block(1, "Summer", 85., 25.),
                        block(2, "Body text.", 300., 12.),
                        block(3, ["فصل الشتاء", "فـصل الشتاء", "فصل الشّتاء"][i], 760., 10.),
                    ],
                )
            })
            .collect();
        let spoken = reconstruct(pages);
        let text = spoken.iter().map(|s| s.text.as_str()).collect::<String>();
        assert_eq!(text.matches("Summer").count(), 3);
        assert!(spoken
            .iter()
            .flat_map(|s| &s.source_runs)
            .all(|run| matches!(run.block_order, 1 | 2)));
    }

    #[test]
    fn running_headers_need_three_distinct_pages_and_keep_literal_offsets() {
        for count in [2, 3] {
            let pages = (0..count)
                .map(|index| {
                    prepare_search_page(layer(
                        index,
                        vec![
                            block(0, "Harbor Guide", 12.0, 10.0),
                            block(1, "Main text", 350.0, 12.0),
                            block(2, "Harbor Guide", 760.0, 10.0),
                        ],
                    ))
                })
                .collect();
            for (text, ranges) in finish_search_pages(pages) {
                assert_eq!(text.matches("Harbor Guide").count(), 2);
                let body = ranges.iter().map(|r| &text[r.clone()]).collect::<String>();
                assert_eq!(body.contains("Harbor Guide"), count == 2);
                assert!(body.contains("Main text"));
            }
        }
    }

    #[test]
    fn printed_references_keep_preceding_prose_and_original_offsets() {
        let references = [
            "[21] A. Reed: “Harbor Lighting,” Printed Journal, 2018.",
            "[22] B. Moss: \"Port Maps,\" Press, 2019.",
            "[23] C. Stone: “Tide Charts,” maps.example.test, 2021.",
        ];
        let mut blocks = vec![
            block(0, "港 Ferries run every day.\n", 100.0, 12.0),
            block(1, "Tickets remain valid after sunset.\n", 116.0, 12.0),
        ];
        blocks.extend(references.iter().enumerate().map(|(i, text)| {
            block(
                i as u32 + 2,
                &format!("{text}\n"),
                160.0 + i as f32 * 16.0,
                12.0,
            )
        }));
        let page = layer(0, blocks);
        let canonical = reconstruct_search_text(page.clone());
        let (text, ranges) = search_content(page, &Default::default());
        assert_eq!(text, canonical);
        assert_eq!(
            crate::document_uploads::search_content::body_text(&text, &ranges),
            "港 Ferries run every day.\nTickets remain valid after sunset."
        );
        assert!(text.contains(references[2]));
        assert_eq!(ranges, vec![0..text.find("\n[21]").unwrap()]);
        // Numeric rows and dated prose quotations do not have the author/title structure.
        for lines in [
            vec![
                "[1] Route 2018 12",
                "[2] Route 2019 13",
                "[3] Route 2020 14",
            ],
            vec![
                "[1] In 2018, “tides changed.”",
                "[2] In 2019, \"winds changed.\"",
                "[3] In 2020, “routes changed.”",
            ],
        ] {
            let blocks = lines
                .iter()
                .enumerate()
                .map(|(i, text)| {
                    block(
                        i as u32,
                        &format!("{text}\n"),
                        100.0 + i as f32 * 16.0,
                        12.0,
                    )
                })
                .collect();
            let (text, ranges) = search_content(layer(0, blocks), &Default::default());
            assert_eq!(ranges, vec![0..text.len()]);
        }
    }

    #[test]
    fn qualified_subject_indexes_need_density_order_and_multiple_page_lists() {
        let entries = [
            "Anchors (equipment), 12, 24",
            "Berths (allocation), 15–18",
            "Cargo handling, 19, 21",
            "Dock schedules, 30",
            "Electric ferries, 35",
            "Freight routes, 41",
            "Harbor maps, 50",
            "Island service, 52",
        ];
        let make_page = |lines: &[&str]| {
            layer(
                0,
                lines
                    .iter()
                    .enumerate()
                    .map(|(i, text)| {
                        block(
                            i as u32,
                            &format!("{text}\n"),
                            100.0 + i as f32 * 16.0,
                            12.0,
                        )
                    })
                    .collect(),
            )
        };
        let page = make_page(&entries);
        let canonical = reconstruct_search_text(page.clone());
        let (text, ranges) = search_content(page, &Default::default());
        assert_eq!(text, canonical);
        assert!(ranges.is_empty());
        // Similar short lists remain main content without the independent index cues.
        for lines in [
            entries[..4].to_vec(),
            vec![
                "Anchors 12 24",
                "Berths 15 18",
                "Cargo 19 21",
                "Docks 30 32",
                "Ferries 35 39",
                "Freight 41 44",
                "Harbors 50 51",
                "Islands 52 53",
            ],
            {
                let mut lines = entries.to_vec();
                lines.push("This sentence explains the routes.");
                lines
            },
            {
                let mut lines = entries.to_vec();
                lines.reverse();
                lines
            },
            vec![
                "Equipment 2020 2021",
                "Anchors (count), 12, 24",
                "Berths (count), 15, 18",
                "Cargo (tons), 19, 21",
                "Docks (count), 30, 32",
                "Ferries (count), 35, 39",
                "Freight (tons), 41, 44",
                "Harbors (count), 50, 51",
                "Islands (count), 52, 53",
            ],
        ] {
            let (text, ranges) = search_content(make_page(&lines), &Default::default());
            assert_eq!(ranges, vec![0..text.len()]);
        }
        assert_eq!(
            index_entry("港 (航路), 12—14, 20"),
            Some(("港 (航路)", true))
        );
        for invalid in [
            "Cargo 0",
            "Cargo 12,,14",
            "Cargo -12",
            "Cargo 12-",
            "Route 2 12",
        ] {
            assert!(index_entry(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn wrapped_index_entries_and_cross_references_keep_literal_source_text() {
        let lines = [
            "Anchors (equipment),",
            "12, 24",
            "Anchor lights (see Beacons)",
            "Berths (allocation), 15–",
            "18",
            "Berth maps (see Harbor maps)",
            "Cargo handling, 19, 21",
            "Cargo lifts (see Cranes)",
            "Coastal routes (see",
            "Ferry routes)",
            "Dock schedules, 30",
            "Dock signs (see Beacons)",
            "Electric ferries, 35",
            "Electric motors (see Propulsion)",
            "Freight trans-",
            "port, 41",
            "Freight ships (see Vessels)",
            "Harbor maps, 50",
            "(see also Navigation)",
            "Island service, 52",
            "Island terminals (see Berths)",
            "港 (航路), 61—63, 70",
        ];
        let page = |lines: &[&str]| {
            layer(
                0,
                lines
                    .iter()
                    .enumerate()
                    .map(|(i, text)| {
                        block(
                            i as u32,
                            &format!("{text}\n"),
                            100.0 + i as f32 * 12.0,
                            12.0,
                        )
                    })
                    .collect(),
            )
        };
        let canonical = reconstruct_search_text(page(&lines));
        let (text, ranges) = search_content(page(&lines), &Default::default());
        assert_eq!(text, canonical);
        assert!(text.contains("12, 24") && text.contains("港 (航路)"));
        assert!(ranges.is_empty(), "wrapped navigation must be auxiliary");

        for extra in [
            "This sentence explains the ferry routes.",
            "هذه جملة تشرح مسارات العبارات؟",
            "港の航路を説明します。",
            "Equipment 2020 2021",
            "These operational observations describe the routes and their maintenance requirements in detail",
        ] {
            let mut mixed = lines.to_vec();
            mixed.push(extra);
            let (text, ranges) = search_content(page(&mixed), &Default::default());
            assert_eq!(ranges, vec![0..text.len()], "retain ambiguous page: {extra}");
        }
        let mut malformed = lines.to_vec();
        malformed[1] = "0, 24";
        malformed[4] = "18,,19";
        // Losing both qualified entries must not turn arbitrary wrapped numbers into navigation.
        let (text, ranges) = search_content(page(&malformed), &Default::default());
        assert_eq!(ranges, vec![0..text.len()]);

        let mut columns = lines.to_vec();
        columns.extend(["Equipment", "2020 2021"]);
        let (text, ranges) = search_content(page(&columns), &Default::default());
        assert_eq!(ranges, vec![0..text.len()]);
        let references = ["Anchors (see Berths)"; 12];
        let (text, ranges) = search_content(page(&references), &Default::default());
        assert_eq!(
            ranges,
            vec![0..text.len()],
            "references alone are insufficient"
        );
        for invalid in [
            "(see )",
            "(see also )",
            "(see Routes. More prose)",
            "Dock 2020 (see Maps)",
            "(see Routes",
        ] {
            assert!(!index_cross_reference(invalid), "{invalid}");
        }
    }

    #[test]
    fn rebuilds_wrapped_prose_ligatures_and_page_seams() {
        let pages = vec![
            layer(
                0,
                vec![
                    block(0, "Heading\n", 40.0, 20.0),
                    block(1, "A paragraph wraps at the\n", 100.0, 12.0),
                    block(2, "exempli", 117.0, 12.0),
                    block(3, "ﬁ", 117.0, 12.0),
                    block(4, "ed result.\n", 117.0, 12.0),
                    block(5, "A new paragraph starts here.\n", 150.0, 12.0),
                    block(6, "This sentence continues onto the\n", 770.0, 12.0),
                ],
            ),
            layer(
                1,
                vec![
                    block(0, "next page without a seam.\n", 30.0, 12.0),
                    block(1, "Another paragraph.\n", 65.0, 12.0),
                ],
            ),
        ];

        let segments = reconstruct(pages);
        assert_eq!(
            segments
                .iter()
                .map(|segment| segment.text.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Heading",
                "A paragraph wraps at the exemplified result.",
                "A new paragraph starts here.",
                "This sentence continues onto the next page without a seam.",
                "Another paragraph.",
            ]
        );
        let ligature_run = segments[1]
            .source_runs
            .iter()
            .find(|run| run.block_order == 3)
            .expect("ligature source run");
        assert_eq!(ligature_run.end_offset - ligature_run.start_offset, 2);
        assert_eq!(
            ligature_run.source_end_offset - ligature_run.source_start_offset,
            1
        );
    }

    #[test]
    fn keeps_extraction_order_and_splits_a_column_jump() {
        let segments = reconstruct(vec![layer(
            0,
            vec![
                block(0, "العَرَبِيَّة हिन्दी\n", 100.0, 12.0),
                block(1, "简体中文\n", 117.0, 12.0),
                block(2, "Second column\n", 80.0, 12.0),
            ],
        )]);

        assert_eq!(segments[0].text, "العَرَبِيَّة हिन्दी 简体中文");
        assert_eq!(segments[1].text, "Second column");
        assert!(segments[0]
            .source_runs
            .windows(2)
            .all(|runs| runs[0].start_offset <= runs[1].start_offset));
    }

    #[test]
    fn preserves_visual_lines_in_search_text_without_splitting_inline_fragments() {
        let text = reconstruct_search_text(layer(
            0,
            vec![
                block(0, "Inline ", 100.0, 12.0),
                block(1, "formatting", 100.0, 12.0),
                block(2, "continues below", 117.0, 12.0),
            ],
        ));

        assert_eq!(text, "Inline formatting\ncontinues below");
    }

    #[test]
    fn rejoins_soft_hyphens_but_preserves_same_line_compounds() {
        let text = reconstruct_search_text(layer(
            0,
            vec![
                block(0, "Visible high-\n", 100.0, 12.0),
                block(1, "lights remain searchable.\n", 117.0, 12.0),
                block(2, "A state-owned archive.\n", 150.0, 12.0),
            ],
        ));

        assert_eq!(
            text,
            "Visible highlights remain searchable.\nA state-owned archive."
        );
    }

    #[test]
    fn unicode_hyphen_wraps_join_only_at_continuing_visual_lines() {
        for hyphen in ['-', '\u{2010}', '\u{2011}'] {
            let page = layer(
                0,
                vec![
                    block(0, &format!("港 A high{hyphen}\n"), 100.0, 12.0),
                    block(1, "light guides the ferry.\n", 117.0, 12.0),
                    block(2, &format!("A state{hyphen}owned archive."), 150.0, 12.0),
                ],
            );
            let (text, ranges) = search_content(page.clone(), &Default::default());
            assert_eq!(
                text,
                format!("港 A highlight guides the ferry.\nA state{hyphen}owned archive.")
            );
            assert!(ranges.iter().all(|range| text.get(range.clone()).is_some()));
            if hyphen != '-' {
                assert!(legacy_search_text(page).contains(&format!("high{hyphen}\nlight")));
            }
            for (top, following) in [(150.0, "light"), (117.0, "Light")] {
                let separated = reconstruct_search_text(layer(
                    0,
                    vec![
                        block(0, &format!("A high{hyphen}"), 100.0, 12.0),
                        block(1, following, top, 12.0),
                    ],
                ));
                assert!(separated.contains(&format!("high{hyphen}\n{following}")));
            }
        }
        for dash in ['\u{2013}', '\u{2014}'] {
            assert!(reconstruct_search_text(layer(
                0,
                vec![
                    block(0, &format!("A word{dash}"), 100.0, 12.0),
                    block(1, "continuation", 117.0, 12.0),
                ]
            ))
            .contains(&format!("word{dash}\ncontinuation")));
        }
    }

    #[test]
    fn narration_rejoins_wrapped_words_with_original_utf16_source_offsets() {
        for hyphen in ['-', '\u{2010}'] {
            let pages = vec![layer(
                0,
                vec![
                    block(0, "😀 An envi", 100.0, 12.0),
                    block(1, &format!("{hyphen}  \n"), 100.0, 12.0),
                    block(2, "  ronment.\n", 117.0, 12.0),
                ],
            )];
            let segments = reconstruct(pages.clone());
            assert_eq!(segments[0].text, "😀 An environment.");
            assert!(!segments[0]
                .source_runs
                .iter()
                .any(|run| run.block_order == 1));
            let continuation = segments[0].source_runs.last().unwrap();
            assert_eq!(continuation.start_offset, 10);
            assert_eq!(continuation.source_start_offset, 2);
            assert_source_runs(&pages, &segments);
        }
    }

    #[test]
    fn narration_preserves_compounds_seen_intact_on_later_pages() {
        for hyphen in ['-', '\u{2010}'] {
            let pages = vec![
                layer(
                    0,
                    vec![
                        block(0, &format!("A producer{hyphen}\n"), 100.0, 12.0),
                        block(1, "consumer queue.\n", 117.0, 12.0),
                        block(2, "A state-owned archive.\n", 150.0, 12.0),
                        block(3, "A ﬁle-\n", 185.0, 12.0),
                        block(4, "system interface.\n", 202.0, 12.0),
                    ],
                ),
                layer(
                    1,
                    vec![block(
                        0,
                        "Producer-consumer queues, producerconsumer, and file-system interfaces.\n",
                        100.0,
                        12.0,
                    )],
                ),
            ];
            let segments = reconstruct(pages.clone());
            assert_eq!(
                segments[0].text,
                format!("A producer{hyphen}consumer queue.")
            );
            assert_eq!(segments[1].text, "A state-owned archive.");
            assert_eq!(segments[2].text, "A file-system interface.");
            assert_source_runs(&pages, &segments);
        }

        let segments = reconstruct(vec![layer(
            0,
            vec![
                block(0, "A producer-\n", 100.0, 12.0),
                block(1, "consumer queue.\n", 117.0, 12.0),
                block(
                    2,
                    "multiproducer-consumers is a different token.\n",
                    150.0,
                    12.0,
                ),
            ],
        )]);
        assert_eq!(segments[0].text, "A producerconsumer queue.");
    }

    #[test]
    fn narration_distinguishes_discretionary_and_nonbreaking_hyphens() {
        let pages = vec![layer(
            0,
            vec![
                block(0, "😀 An en\u{ad}vi\u{ad}  \n", 100.0, 12.0),
                block(1, "  ronment and co\u{ad}operation.\n", 117.0, 12.0),
                block(2, "A producer\u{2011}\n", 150.0, 12.0),
                block(3, "Consumer queue.\n", 167.0, 12.0),
            ],
        )];
        let segments = reconstruct(pages.clone());
        assert_eq!(segments[0].text, "😀 An environment and cooperation.");
        assert_eq!(segments[1].text, "A producer\u{2011}Consumer queue.");
        assert_source_runs(&pages, &segments);
    }

    #[test]
    fn narration_keeps_combining_marks_inside_wrapped_words_and_compounds() {
        for word in ["varié", "varie\u{301}", "a\u{20dd}"] {
            for hyphen in ['-', '\u{2010}', '\u{2011}', '\u{ad}'] {
                let pages = vec![layer(
                    0,
                    vec![
                        block(0, &format!("😀 Une {word}{hyphen}\n"), 100.0, 12.0),
                        block(1, "te\u{301}.\n", 117.0, 12.0),
                    ],
                )];
                let segments = reconstruct(pages.clone());
                let retained = if hyphen == '\u{2011}' { "\u{2011}" } else { "" };
                assert_eq!(
                    segments[0].text,
                    format!("😀 Une {word}{retained}te\u{301}.")
                );
                assert_source_runs(&pages, &segments);
            }
        }
        for (before, after) in [("cafe\u{301}", "restaurant"), ("porte", "cafe\u{301}")] {
            let pages = vec![layer(
                0,
                vec![
                    block(0, &format!("Un {before}-\n"), 100.0, 12.0),
                    block(1, &format!("{after}.\n"), 117.0, 12.0),
                    block(2, &format!("Un {before}-{after}.\n"), 180.0, 12.0),
                ],
            )];
            let segments = reconstruct(pages.clone());
            assert_eq!(segments[0].text, format!("Un {before}-{after}."));
            assert_source_runs(&pages, &segments);
        }
        for (before, after) in [("कि", "ताब."), ("كِ", "تاب.")] {
            let pages = vec![layer(
                0,
                vec![
                    block(0, &format!("{before}\u{ad}\n"), 100.0, 12.0),
                    block(1, after, 117.0, 12.0),
                ],
            )];
            let segments = reconstruct(pages.clone());
            assert_eq!(segments[0].text, format!("{before}{after}"));
            assert_source_runs(&pages, &segments);
        }
        for before in ["e\u{301},-", "\u{301}-"] {
            let pages = vec![layer(
                0,
                vec![
                    block(0, before, 100.0, 12.0),
                    block(1, "word.", 117.0, 12.0),
                ],
            )];
            let segments = reconstruct(pages.clone());
            assert_eq!(segments[0].text, format!("{before} word."));
            assert_source_runs(&pages, &segments);
        }
    }

    /// Later-page evidence can use a different accent encoding; narration and source runs must keep the wrapped glyphs.
    #[test]
    fn narration_matches_canonically_equivalent_compound_evidence() {
        for (wrapped, evidence) in [
            ("café", "CAFE\u{301}"),
            ("cafe\u{301}", "CAFÉ"),
            ("café", "CAFÉ"),
            ("cafe\u{301}", "CAFE\u{301}"),
        ] {
            for (before, after, evidence_before, evidence_after) in [
                (wrapped, "restaurant", evidence, "restaurant"),
                ("porte", wrapped, "porte", evidence),
            ] {
                for hyphen in ['-', '\u{2010}', '\u{2011}', '\u{ad}'] {
                    let intact = format!("Un {evidence_before}-{evidence_after}.");
                    let pages = vec![
                        layer(
                            0,
                            vec![
                                block(0, &format!("😀 Un {before}{hyphen}\n"), 100.0, 12.0),
                                block(1, &format!("{after}.\n"), 117.0, 12.0),
                            ],
                        ),
                        layer(1, vec![block(0, &intact, 100.0, 12.0)]),
                    ];
                    let segments = reconstruct(pages.clone());
                    let retained = if hyphen == '\u{ad}' {
                        String::new()
                    } else {
                        hyphen.to_string()
                    };
                    assert_eq!(
                        segments[0].text,
                        format!("😀 Un {before}{retained}{after}."),
                        "wrapped={wrapped:?}, evidence={evidence:?}, hyphen={hyphen:?}"
                    );
                    assert_eq!(segments[1].text, intact);
                    assert_source_runs(&pages, &segments);
                }
            }
        }
    }

    /// Matching accent encodings must not erase accents or equate unrelated compatibility characters.
    #[test]
    fn compound_evidence_normalization_preserves_spelling_distinctions() {
        assert_eq!(
            compound_key("a\u{301}\u{327}", "word"),
            compound_key("a\u{327}\u{301}", "word")
        );
        assert_ne!(
            compound_key("café", "restaurant"),
            compound_key("cafe", "restaurant")
        );
        assert_ne!(compound_key("Ａ", "word"), compound_key("A", "word"));
    }

    #[test]
    fn narration_keeps_paragraph_column_and_punctuation_boundaries() {
        for (before, after, top, expected) in [
            ("An envi-", "ronment.", 150.0, vec!["An envi-", "ronment."]),
            ("An envi-", "ronment.", 70.0, vec!["An envi-", "ronment."]),
            (
                "A lower-",
                "Upper word.",
                117.0,
                vec!["A lower- Upper word."],
            ),
            ("An ID7-", "word.", 117.0, vec!["An ID7- word."]),
            (
                "A clause–",
                "continues.",
                117.0,
                vec!["A clause– continues."],
            ),
            (
                "A clause—",
                "continues.",
                117.0,
                vec!["A clause— continues."],
            ),
        ] {
            let pages = vec![layer(
                0,
                vec![block(0, before, 100.0, 12.0), block(1, after, top, 12.0)],
            )];
            let segments = reconstruct(pages.clone());
            assert_eq!(
                segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
                expected
            );
            assert_source_runs(&pages, &segments);
        }

        let segments = reconstruct(vec![layer(
            0,
            vec![
                block(0, "A state-", 100.0, 12.0),
                block(1, "owned archive.\n", 100.0, 12.0),
            ],
        )]);
        assert_eq!(segments[0].text, "A state-owned archive.");
    }

    #[test]
    fn narration_rejoins_words_only_at_accepted_page_seams() {
        for top in [30.0, 300.0] {
            let pages = vec![
                layer(
                    0,
                    vec![block(0, "We observe a changing envi-\n", 770.0, 12.0)],
                ),
                layer(1, vec![block(0, "ronment with more changes.\n", top, 12.0)]),
            ];
            let segments = reconstruct(pages.clone());
            if top == 30.0 {
                assert_eq!(
                    segments[0].text,
                    "We observe a changing environment with more changes."
                );
                assert_eq!(segments.len(), 1);
            } else {
                assert_eq!(segments[0].text, "We observe a changing envi-");
                assert_eq!(segments[1].text, "ronment with more changes.");
            }
            assert_source_runs(&pages, &segments);
        }
    }

    #[test]
    fn narration_propagates_sidecar_errors_in_either_pass() {
        for failure_at in [1, 2] {
            let mut reads = 0;
            let result = reconstruct_narration_segments(1, |index| {
                assert_eq!(index, 0);
                reads += 1;
                if reads == failure_at {
                    Err("unreadable sidecar")
                } else {
                    Ok(layer(0, vec![block(0, "A paragraph.", 100.0, 12.0)]))
                }
            });
            assert_eq!(result.unwrap_err(), "unreadable sidecar");
            assert_eq!(reads, failure_at);
        }
    }

    /// Check against original UTF-16 glyph slices, not a second implementation of the wrap repair.
    fn assert_source_runs(pages: &[PageTextLayer], segments: &[PdfNarrationSegment]) {
        for segment in segments {
            let narration = segment.text.encode_utf16().collect::<Vec<_>>();
            let mut cursor = 0;
            for run in &segment.source_runs {
                assert!(run.start_offset >= cursor && run.end_offset > run.start_offset);
                assert!(
                    String::from_utf16(&narration[cursor as usize..run.start_offset as usize])
                        .unwrap()
                        .trim()
                        .is_empty()
                );
                let block = pages[run.page_index as usize]
                    .blocks
                    .iter()
                    .find(|block| block.order == run.block_order)
                    .unwrap();
                let source = block.text.encode_utf16().collect::<Vec<_>>();
                let source = String::from_utf16(
                    &source[run.source_start_offset as usize..run.source_end_offset as usize],
                )
                .unwrap();
                let expected = source
                    .chars()
                    .map(|ch| {
                        expanded_ligature(ch)
                            .map(str::to_owned)
                            .unwrap_or_else(|| ch.to_string())
                    })
                    .collect::<String>();
                assert_eq!(
                    String::from_utf16(
                        &narration[run.start_offset as usize..run.end_offset as usize]
                    )
                    .unwrap(),
                    expected
                );
                cursor = run.end_offset;
            }
            assert!(String::from_utf16(&narration[cursor as usize..])
                .unwrap()
                .trim()
                .is_empty());
        }
    }

    #[test]
    fn hanging_rows_follow_the_leading_edge_in_both_directions() {
        for (text, x) in [("later works, 13", 60.), ("أعمال أخرى، ١٣", 40.)] {
            let first = block(0, "First, 12", 40., 10.);
            let mut second = block(1, text, 55., 10.);
            second.bounds = [x, 55., 480., 10.];
            let edges = reading_seam_edges(layer(
                0,
                vec![first, second, block(2, "Next, 15", 70., 10.)],
            ));
            assert_eq!(edges.hanging, HashSet::from([text.to_owned()]));
        }
    }

    fn layer(page_index: u32, blocks: Vec<PageTextBlock>) -> PageTextLayer {
        PageTextLayer {
            schema_version: 1,
            page_index,
            width: 600.0,
            height: 800.0,
            ocr: None,
            blocks,
        }
    }

    fn block(order: u32, text: &str, top: f32, height: f32) -> PageTextBlock {
        PageTextBlock {
            text: text.into(),
            bounds: [40.0, top, 500.0, height],
            order,
            confidence: None,
            styles: Vec::new(),
        }
    }

    /// Match indexed sidecar reads: reconstruction can revisit a page to use later compound evidence.
    fn reconstruct(pages: Vec<PageTextLayer>) -> Vec<PdfNarrationSegment> {
        let page_count = pages.len() as u32;
        reconstruct_narration_segments(page_count, |index| {
            Ok::<_, ()>(pages[index as usize].clone())
        })
        .expect("reconstruct narration")
    }
}
