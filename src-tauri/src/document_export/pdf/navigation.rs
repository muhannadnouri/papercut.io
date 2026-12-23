use super::*;
use crate::document_uploads::pdf::{running_key, ReadingMargins};
/// Suppress only repeated edge text and verified printed page numbers. Keep a
/// printed label only when it agrees with a neighboring page's numbering.
pub(super) fn remove_running_furniture(
    pages: &mut [Vec<ReadingBlock>],
    edges: &[ReadingMargins],
) -> Vec<Option<u32>> {
    let number = |text: &str| {
        let value = text.trim();
        if value.chars().count() > 7 {
            return None;
        }
        page_number(value).filter(|&n| n > 0)
    };
    let mut counts = HashMap::new();
    for edge in edges {
        for line in edge
            .lines()
            .map(|line| running_key(line))
            .collect::<HashSet<_>>()
        {
            if line.chars().filter(|c| c.is_alphabetic()).count() >= 4 {
                *counts.entry(line).or_insert(0usize) += 1;
            }
        }
    }
    let candidates: Vec<HashSet<u32>> = edges
        .iter()
        .map(|edge| edge.lines().filter_map(|line| number(line)).collect())
        .collect();
    let mut labels: Vec<_> = candidates
        .iter()
        .enumerate()
        .map(|(i, values)| {
            let mut supported = values.iter().copied().filter(|&n| {
                let mut neighbors =
                    (i.saturating_sub(6)..(i + 7).min(candidates.len())).filter(|&j| {
                        j != i
                            && candidates[j]
                                .iter()
                                .any(|&other| other as i64 - j as i64 == n as i64 - i as i64)
                    });
                neighbors
                    .clone()
                    .any(|j| i.abs_diff(j) <= 3 && (values.len() == 1 || candidates[j].len() == 1))
                    || neighbors.nth(1).is_some()
            });
            let first = supported.next()?;
            supported.next().is_none().then_some(first)
        })
        .collect();
    // A recurring digit error can form a locally consistent but false run.
    // Discard conflicting labels inside a much stronger numbering sequence,
    // while allowing genuine resets before or after that sequence.
    let mut sequences: HashMap<i64, (usize, usize, usize)> = HashMap::new();
    for (index, label) in labels.iter().enumerate() {
        if let Some(number) = label {
            let entry = sequences
                .entry(*number as i64 - index as i64)
                .or_insert((0, index, index));
            entry.0 += 1;
            entry.2 = index;
        }
    }
    if let Some((&dominant, &(count, first, last))) = sequences
        .iter()
        .max_by_key(|(_, (count, _, _))| *count)
        .filter(|(dominant, (count, _, _))| {
            sequences
                .iter()
                .all(|(offset, (other, _, _))| offset == *dominant || other < count)
        })
    {
        for (index, label) in labels.iter_mut().enumerate().take(last).skip(first + 1) {
            if let Some(number) = label {
                let offset = *number as i64 - index as i64;
                if offset != dominant && count >= 4 * sequences[&offset].0 {
                    *label = None;
                }
            }
        }
    }
    for (i, (blocks, edge)) in pages.iter_mut().zip(edges).enumerate() {
        // Match from the measured side. A chapter title and footer can
        // have identical text even on a short page with just two blocks.
        for (bottom, lines) in [(false, &edge.top), (true, &edge.bottom)] {
            let mut candidates: Vec<_> = lines
                .iter()
                .map(|line| line.trim())
                .filter(|line| {
                    let repeated = counts.get(&running_key(line)).copied().unwrap_or(0) >= 3;
                    let printed = labels[i].is_some_and(|label| number(line) == Some(label));
                    repeated || printed
                })
                .collect();
            let mut consume = |text: &str| {
                let Some(index) = candidates.iter().position(|&line| line == text.trim()) else {
                    return false;
                };
                candidates.swap_remove(index);
                true
            };
            for offset in 0..blocks.len().min(3) {
                let index = if bottom {
                    blocks.len() - 1 - offset
                } else {
                    offset
                };
                match &mut blocks[index] {
                    ReadingBlock::Paragraph(lines) if bottom => {
                        while lines.last().is_some_and(|line| consume(line)) {
                            lines.pop();
                        }
                    }
                    ReadingBlock::Paragraph(lines) => {
                        while lines.first().is_some_and(|line| consume(line)) {
                            lines.remove(0);
                        }
                    }
                    ReadingBlock::Heading { text, .. } if consume(text) => {
                        blocks[index] = ReadingBlock::Paragraph(Vec::new());
                    }
                    _ => {}
                }
            }
        }
        blocks.retain(|block| !matches!(block, ReadingBlock::Paragraph(lines) if lines.is_empty()));
    }
    labels
}

// A chapter number can be a separate block at the destination. Prefer
// the full title and never disambiguate duplicate titles by dropping words.
fn chapter_target(label: &str, headings: &HashMap<String, Option<usize>>) -> Option<usize> {
    if let Some(page) = headings.get(&heading_key(label)) {
        return *page;
    }
    let (prefix, title) = label.trim().split_once(char::is_whitespace)?;
    if prefix.chars().count() > 3
        || page_number(prefix).is_none()
        || title.chars().filter(|c| c.is_alphabetic()).count() < 4
    {
        return None;
    }
    headings.get(&heading_key(title)).copied().flatten()
}

// An OCR contents pass can leave Roman numerals and ranges as plain text.
// Preserve the token verbatim. Only promote rows with a unique destination.
pub(super) fn recover_contents_rows(
    pages: &mut [Vec<ReadingBlock>],
    headings: &HashMap<String, Option<usize>>,
    included: &[bool],
) {
    for blocks in pages {
        if !blocks
            .iter()
            .any(|block| matches!(block, ReadingBlock::Contents(_)))
        {
            continue;
        }
        for block in blocks {
            let ReadingBlock::Paragraph(lines) = block else {
                continue;
            };
            let [line] = lines.as_slice() else { continue };
            let Some((label, token)) = line.trim().rsplit_once(char::is_whitespace) else {
                continue;
            };
            let roman = token.chars().all(|c| "ivxlcdmIVXLCDM".contains(c));
            let range = token
                .split_once(['-', '–', '—'])
                .is_some_and(|(a, b)| page_number(a).is_some() && page_number(b).is_some());
            if token.len() > 24 || !(roman || range || page_number(token).is_some()) {
                continue;
            }
            let Some(page) = chapter_target(label, headings) else {
                continue;
            };
            if included[page - 1] {
                *block = ReadingBlock::Contents(vec![(
                    label.trim().into(),
                    ContentsPage::Uncertain(token.into()),
                )]);
            }
        }
    }
}

/// A printed page label may differ from the PDF position. For Arabic entries
/// OCR can also reorder digits, so require title evidence before trusting a
/// number. The second return value flags uncertainty even for a usable link.
pub(super) fn contents_target(
    label: &str,
    destination: &ContentsPage,
    printed_pages: &HashMap<u32, Option<usize>>,
    headings: &HashMap<String, Option<usize>>,
    pages: &[Vec<ReadingBlock>],
) -> (Option<usize>, bool) {
    let arabic_title = predominantly_arabic(label.chars());
    let number = match destination {
        ContentsPage::Number(number) => Some(*number),
        ContentsPage::Uncertain(token) if arabic_title => page_number(token),
        ContentsPage::Uncertain(_) => None,
    };
    let printed = number.and_then(|number| printed_pages.get(&number).copied().flatten());
    let heading = chapter_target(label, headings);
    let target = if arabic_title {
        heading.or_else(|| {
            printed.filter(|&page| {
                pages
                    .get(page - 1)
                    .is_some_and(|blocks| arabic_title_on_page(label, blocks))
            })
        })
    } else {
        printed.or(heading)
    };
    let uncertain = target.is_none()
        || matches!(destination, ContentsPage::Uncertain(_))
        || (arabic_title && (printed.is_none() || printed != target));
    (target, uncertain)
}

/// Outline pages are short, dense lists of headings or bullets, with very
/// little continuous prose. Ordinary section headings remain document content.
pub(super) fn is_outline_page(blocks: &[ReadingBlock]) -> bool {
    let mut headings = 0;
    let mut numbered = 0;
    let mut items = 0;
    let mut prose = 0;
    for block in blocks {
        match block {
            ReadingBlock::Heading { text, .. } => {
                headings += 1;
                if heading_label_tail(text).is_some() {
                    numbered += 1;
                }
            }
            ReadingBlock::PagePreview { .. } => return false,
            ReadingBlock::List(entries) => items += entries.len(),
            ReadingBlock::Paragraph(lines) => {
                prose += lines
                    .iter()
                    .map(|line| line.split_whitespace().count())
                    .sum::<usize>()
            }
            _ => {}
        }
    }
    prose <= 50 && ((headings >= 2 && items >= 5) || (headings >= 5 && numbered >= 3))
}

pub(super) fn write_outline_link(
    writer: &mut impl Write,
    text: &str,
    outline: bool,
    headings: &HashMap<String, Option<usize>>,
) -> std::io::Result<()> {
    if outline {
        if let Some(Some(page)) = headings.get(&heading_key(text)) {
            return write!(
                writer,
                r##"<a href="#page-{page}">{}</a>"##,
                escape_html_text(text)
            );
        }
    }
    write!(writer, "{}", escape_html_text(text))
}

/// A unique, exact chapter title supplies a destination when its printed
/// page number is absent. Ignore Roman chapter prefixes and punctuation.
pub(super) fn heading_key(text: &str) -> String {
    let text = text.trim();
    let text = heading_label_tail(text)
        .or_else(|| {
            let (prefix, rest) = text.split_once(char::is_whitespace)?;
            // Printed chapter numbers may omit their period. Only recognize
            // unpunctuated Roman numerals in uppercase display headings.
            let letters = rest.chars().filter(|ch| ch.is_alphabetic());
            (prefix.chars().all(|ch| "IVXLCDM".contains(ch))
                && letters.clone().count() >= 4
                && letters.clone().all(|ch| ch.is_uppercase()))
            .then_some(rest.trim())
        })
        .unwrap_or(text);
    text.split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|ch| ch.is_alphanumeric() && *ch != 'ـ')
                .map(|ch| match ch {
                    'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
                    'ى' | 'ی' => 'ي',
                    _ => ch,
                })
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Small Arabic digits sometimes resemble unrelated glyphs even across OCR
/// crops. A numeric destination also needs corroborating title text.
fn arabic_title_on_page(title: &str, blocks: &[ReadingBlock]) -> bool {
    if blocks
        .iter()
        .any(|block| matches!(block, ReadingBlock::Contents(_)))
    {
        return false;
    }
    let title = heading_key(title);
    let words: HashSet<_> = title
        .split_whitespace()
        .filter(|word| word.chars().count() >= 4 && predominantly_arabic(word.chars()))
        .collect();
    if words.len() < 3 {
        return false;
    }
    blocks.iter().any(|block| {
        let text = match block {
            ReadingBlock::Heading { text, .. } => heading_key(text),
            ReadingBlock::Paragraph(lines) => heading_key(&lines.join(" ")),
            _ => return false,
        };
        let tokens: HashSet<_> = text.split_whitespace().collect();
        let matches = words.iter().filter(|word| tokens.contains(**word)).count();
        matches >= 3 && matches * 4 >= words.len() * 3
    })
}

/// Preserve the PDF bookmark hierarchy while removing unreachable pages.
pub(super) fn write_navigation(
    writer: &mut impl Write,
    pages: &[Vec<ReadingBlock>],
    included: &[bool],
    outlines: &[bool],
    options: &ReadingCopyOptions,
    english: &str,
) -> std::io::Result<()> {
    let contents_pages: Vec<_> = pages
        .iter()
        .enumerate()
        .filter(|(index, blocks)| {
            included[*index]
                && blocks
                    .iter()
                    .any(|block| matches!(block, ReadingBlock::Contents(_)))
        })
        .map(|(index, _)| index + 1)
        .collect();
    let native_outline: Vec<_> = options
        .navigation
        .outline
        .iter()
        .take(2000)
        .filter(|entry| {
            (1..=pages.len()).contains(&entry.page)
                && (included[entry.page - 1] || options.skipped_images.is_some())
                && !entry.title.trim().is_empty()
                && entry.title.chars().count() <= 500
                && entry.depth <= 12
        })
        .collect();
    if !contents_pages.is_empty()
        || outlines
            .iter()
            .zip(included)
            .any(|(&outline, &keep)| outline && keep)
        || !native_outline.is_empty()
    {
        writeln!(
            writer,
            "<nav{english} aria-label=\"Reading copy navigation\"><ul>"
        )?;
        for page in contents_pages {
            writeln!(
                writer,
                r##"<li><a href="#page-{page}">Contents (PDF Page {page})</a></li>"##
            )?;
        }
        for (index, &outline) in outlines.iter().enumerate() {
            if outline && included[index] {
                let page = index + 1;
                writeln!(
                    writer,
                    r##"<li><a href="#page-{page}">Outline (PDF Page {page})</a></li>"##
                )?;
            }
        }
        if !native_outline.is_empty() {
            writeln!(writer, "<li>PDF Bookmarks<ul>")?;
            let mut depth = 0;
            for (index, entry) in native_outline.iter().enumerate() {
                let next_depth = if index == 0 {
                    0
                } else {
                    entry.depth.min(depth + 1)
                };
                if index > 0 {
                    if next_depth > depth {
                        write!(writer, "<ul>")?;
                    } else {
                        write!(writer, "</li>")?;
                        for _ in next_depth..depth {
                            write!(writer, "</ul></li>")?;
                        }
                    }
                }
                depth = next_depth;
                let title = escape_html_text(&entry.title);
                let page = entry.page;
                write!(
                    writer,
                    r##"<li><a href="#page-{page}" dir="auto">{title}</a>"##
                )?;
            }
            write!(writer, "</li>")?;
            for _ in 0..depth {
                write!(writer, "</ul></li>")?;
            }
            writeln!(writer, "</ul></li>")?;
        }
        writeln!(writer, "</ul></nav>")?;
    }
    Ok(())
}

pub(super) fn index_headings(
    pages: &[Vec<ReadingBlock>],
    outlines: &[bool],
) -> HashMap<String, Option<usize>> {
    let mut headings = HashMap::new();
    for (index, blocks) in pages.iter().enumerate() {
        if outlines[index]
            || blocks
                .iter()
                .any(|block| matches!(block, ReadingBlock::Contents(_)))
        {
            continue;
        }
        for block in blocks {
            if let ReadingBlock::Heading { text, secondary } = block {
                if *secondary && !predominantly_arabic(text.chars()) {
                    continue;
                }
                headings
                    .entry(heading_key(text))
                    .and_modify(|page| *page = None)
                    .or_insert(Some(index + 1));
            }
        }
    }
    headings
}

pub(super) fn page_labels(
    native_labels: &[String],
    labels: &[Option<u32>],
    count: usize,
) -> (Vec<Option<String>>, HashMap<u32, Option<usize>>) {
    // PDF page labels are author-supplied. Use the OCR-derived labels only
    // when the PDF has no usable label metadata.
    let valid_labels = native_labels.len() == count
        && native_labels
            .iter()
            .all(|label| label.chars().count() <= 100)
        && native_labels
            .iter()
            .enumerate()
            .any(|(index, label)| label != &(index + 1).to_string());
    let labels = if valid_labels {
        native_labels
            .iter()
            .map(|label| page_number(label))
            .collect::<Vec<_>>()
    } else {
        labels.to_vec()
    };
    let mut printed_pages = HashMap::new();
    for (index, label) in labels.iter().enumerate() {
        if let Some(label) = label {
            printed_pages
                .entry(*label)
                .and_modify(|page| *page = None)
                .or_insert(Some(index + 1));
        }
    }
    let observed: Vec<_> = labels
        .iter()
        .enumerate()
        .filter_map(|(index, label)| label.map(|number| (index, number)))
        .collect();
    for pair in observed.windows(2).filter(|_| !valid_labels) {
        let [(start, number), (end, last)] = pair else {
            continue;
        };
        let distance = end - start;
        if distance <= 4 && number.checked_add(distance as u32) == Some(*last) {
            for offset in 1..distance {
                printed_pages
                    .entry(number + offset as u32)
                    .and_modify(|page| *page = None)
                    .or_insert(Some(start + offset + 1));
            }
        }
    }
    let display = if valid_labels {
        native_labels
            .iter()
            .map(|s| (!s.trim().is_empty()).then(|| s.clone()))
            .collect()
    } else {
        labels
            .into_iter()
            .map(|value| value.map(|n| n.to_string()))
            .collect()
    };
    (display, printed_pages)
}
