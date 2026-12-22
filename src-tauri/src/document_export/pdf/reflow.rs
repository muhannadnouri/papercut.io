// Work on the export projection only. Older OCR layouts have text but no font metrics.
use super::*;

fn prose_fragment(text: &str) -> bool {
    let words = text.split_whitespace().count();
    words >= 6
        && heading_label_tail(text).is_none()
        && !text.ends_with([':', '：'])
        && (predominantly_arabic(text.chars()) && text.contains(['،', '؛'])
            || text
                .split_whitespace()
                .filter(|w| w.starts_with(char::is_lowercase))
                .count()
                >= 3)
}

pub(super) fn restore_prose(blocks: &mut Vec<ReadingBlock>) {
    if is_outline_page(blocks)
        || blocks.iter().any(|b| {
            matches!(
                b,
                ReadingBlock::Contents(_) | ReadingBlock::PagePreview { art: true, .. }
            )
        })
    {
        return;
    }
    // A run of heading-sized lines can be a single sentence. Require a
    // continuation, so standalone titles retain their original level.
    for i in (0..blocks.len().saturating_sub(1)).rev() {
        let ReadingBlock::Heading { text, .. } = &blocks[i] else {
            continue;
        };
        if !prose_fragment(text) {
            continue;
        }
        let next = match &blocks[i + 1] {
            ReadingBlock::Paragraph(lines) => lines.first(),
            ReadingBlock::Heading { text, .. } if prose_fragment(text) => Some(text),
            _ => None,
        };
        let Some(next) = next else { continue };
        let wraps = reading_continues(text, next, true)
            || (text.split_whitespace().count() >= 8
                && !text.ends_with(['.', '?', '!', '؟'])
                && next.starts_with(char::is_uppercase)
                && prose_fragment(next));
        if !wraps {
            continue;
        }
        let mut lines = vec![text.clone()];
        match blocks.remove(i + 1) {
            ReadingBlock::Paragraph(rest) => lines.extend(rest),
            ReadingBlock::Heading { text, .. } => lines.push(text),
            _ => unreachable!(),
        }
        blocks[i] = ReadingBlock::Paragraph(lines);
    }
}

#[test]
fn wrapped_body_lines_keep_their_text_and_real_titles() {
    for (first, second) in [
        (
            "Travelers who arrived at the station",
            "found the road closed.",
        ),
        (
            "عندما وصل المسافرون إلى المحطة، في الصباح",
            "وجدوا الطريق مغلقا.",
        ),
    ] {
        let title = ReadingBlock::Heading {
            text: "An Ordinary Journey".into(),
            secondary: false,
        };
        let mut blocks = vec![
            title.clone(),
            ReadingBlock::Heading {
                text: first.into(),
                secondary: true,
            },
            ReadingBlock::Paragraph(vec![second.into()]),
        ];
        restore_prose(&mut blocks);
        assert_eq!(
            blocks,
            vec![
                title,
                ReadingBlock::Paragraph(vec![first.into(), second.into()])
            ]
        );
    }
}

fn note_number(line: &str) -> Option<u32> {
    let (token, rest) = line.trim().split_once(char::is_whitespace)?;
    let digits = token.strip_suffix(['.', ')', '-'])?;
    (digits.chars().count() <= 3 && rest.chars().any(char::is_alphabetic))
        .then(|| page_number(digits))?
}

// Only split at surviving visual line boundaries. Keep wrapped lines and style keys intact.
pub(super) fn separate_entries(blocks: &mut Vec<ReadingBlock>) {
    use crate::document_uploads::pdf::navigation_entry;
    let lines = blocks
        .iter()
        .filter_map(|block| match block {
            ReadingBlock::Paragraph(lines) => Some(lines),
            _ => None,
        })
        .flatten();
    let entries = lines
        .clone()
        .filter(|s| navigation_entry(s) && s.contains([',', '،']))
        .count();
    let index = entries >= 4 && entries * 3 >= lines.clone().count();
    let numbers: Vec<_> = lines.filter_map(|s| note_number(s)).collect();
    let numbered = numbers.windows(2).any(|pair| pair[0] + 1 == pair[1]);
    if !index && !numbered {
        return;
    }
    for block in std::mem::take(blocks) {
        let ReadingBlock::Paragraph(lines) = block else {
            blocks.push(block);
            continue;
        };
        let mut group: Vec<String> = Vec::new();
        for line in lines {
            let subject = index
                && navigation_entry(&line)
                && line.contains([',', '،'])
                && line.trim_start().starts_with(char::is_alphabetic);
            if !group.is_empty() && (subject || numbered && note_number(&line).is_some()) {
                blocks.push(ReadingBlock::Paragraph(std::mem::take(&mut group)));
            }
            group.push(line);
        }
        if !group.is_empty() {
            blocks.push(ReadingBlock::Paragraph(group));
        }
    }
}

#[test]
fn splits_dense_entries_without_splitting_wrapped_titles() {
    for (lines, count) in [
        (
            vec!["1. A writer,", "a wrapped title", "2. Another writer"],
            2,
        ),
        (vec!["١. المرجع الأول", "٢. المرجع الثاني"], 2),
        (vec!["بحر، ١", "جبل، ٢", "سهل، ٣", "نهر، ٤"], 4),
        (vec!["River, 12", "Forest, 15"], 1),
    ] {
        let mut blocks = vec![ReadingBlock::Paragraph(
            lines.into_iter().map(String::from).collect(),
        )];
        separate_entries(&mut blocks);
        assert_eq!(blocks.len(), count);
    }
}
