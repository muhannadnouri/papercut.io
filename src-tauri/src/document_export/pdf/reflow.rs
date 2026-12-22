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
