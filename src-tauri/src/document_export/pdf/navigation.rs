use super::*;
use crate::document_uploads::pdf::running_key;
/// Suppress only repeated edge text and verified printed page numbers. Keep a
/// printed label only when it agrees with a neighboring page's numbering.
pub(super) fn remove_running_furniture(
    pages: &mut [Vec<ReadingBlock>],
    edges: &[Vec<String>],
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
            .iter()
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
        .map(|edge| edge.iter().filter_map(|line| number(line)).collect())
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
        // A display heading can repeat the running title on the very same page.
        // Consume each actual margin occurrence only once.
        let mut candidates = edge.iter().map(|line| line.trim()).collect::<Vec<_>>();
        let mut furniture = |line: &str| {
            let Some(index) = candidates
                .iter()
                .position(|&candidate| candidate == line.trim())
            else {
                return false;
            };
            let repeated = counts.get(&running_key(line)).copied().unwrap_or(0) >= 3;
            let printed = labels[i].is_some_and(|label| number(line) == Some(label));
            if repeated || printed {
                candidates.swap_remove(index);
                return true;
            }
            false
        };
        let count = blocks.len();
        for (position, block) in blocks.iter_mut().enumerate() {
            if position >= 3 && position + 3 < count {
                continue;
            }
            match block {
                ReadingBlock::Paragraph(lines) => {
                    while lines.first().is_some_and(|line| furniture(line)) {
                        lines.remove(0);
                    }
                    while lines.last().is_some_and(|line| furniture(line)) {
                        lines.pop();
                    }
                }
                ReadingBlock::Heading { text, .. } if furniture(text) => {
                    *block = ReadingBlock::Paragraph(Vec::new());
                }
                _ => {}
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
