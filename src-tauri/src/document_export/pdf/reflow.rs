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

/// OCR can promote a wrapped sentence fragment to a heading. Recover it
/// before building navigation so it cannot become a spurious chapter link.
/// On outline and art pages, short isolated titles are expected.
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
    // Work backwards so consecutive fragments first recover their sentence tail.
    for i in (0..blocks.len()).rev() {
        let ReadingBlock::Heading { text, secondary } = &blocks[i] else {
            continue;
        };
        let punctuation = text.starts_with([',', '،', '؛', ';']);
        if !prose_fragment(text) && !(punctuation && text.split_whitespace().count() >= 2) {
            continue;
        }
        let previous = match i.checked_sub(1).and_then(|j| blocks.get(j)) {
            Some(ReadingBlock::Paragraph(lines)) => lines.last(),
            _ => None,
        };
        let next = match blocks.get(i + 1) {
            Some(ReadingBlock::Paragraph(lines)) => lines.first(),
            Some(ReadingBlock::Heading { text, .. }) if prose_fragment(text) => Some(text),
            _ => None,
        };
        // A detached citation or an address ending in a proper name can
        // look like unfinished prose. A capital alone is weak evidence.
        let previous = previous.filter(|line| {
            let line = line.trim();
            let citation = (line.starts_with('(') && line.ends_with(')'))
                || (line.starts_with('[') && line.ends_with(']'));
            let metadata = line.contains([',', '،'])
                && line.chars().any(char::is_numeric)
                && line
                    .split_whitespace()
                    .next_back()
                    .is_some_and(|w| w.starts_with(char::is_uppercase));
            !citation && !metadata
        });
        let left = previous.is_some_and(|line| {
            reading_continues(line, text, true)
                || punctuation && line.ends_with(char::is_alphanumeric)
        });
        // A following paragraph alone cannot disprove a title, especially
        // in uncased scripts. A second heading after a title can be a wrap.
        let follows_title =
            *secondary && i > 0 && matches!(blocks[i - 1], ReadingBlock::Heading { .. });
        let unfinished = text.ends_with([',', '،', ';', '؛', '–', '—']);
        let allow_weak_join = left || follows_title || unfinished;
        let right =
            !punctuation && next.is_some_and(|line| reading_continues(text, line, allow_weak_join));
        // A capital can start a proper name in mid-sentence. Only use this
        // weaker cue between substantial lines, never across a quotation end.
        let capital = |a: &str, b: &str| {
            a.split_whitespace().count() >= 8
                && a.ends_with(char::is_lowercase)
                && b.starts_with(char::is_uppercase)
                && prose_fragment(b)
                && ![".'", ".”", ".’"].iter().any(|stop| a.contains(stop))
        };
        let lowercase_tail = next.is_some_and(|line| line.starts_with(char::is_lowercase));
        let bridge = right && lowercase_tail && previous.is_some_and(|line| capital(line, text));
        let forward = !punctuation && !left && next.is_some_and(|line| capital(text, line));
        if !left && !right && !forward {
            continue;
        }
        // Without case evidence (including RTL text), two plausible seams
        // aren't enough to collapse two independent paragraphs.
        let ambiguous = left && right && !lowercase_tail;
        let mut lines = vec![text.clone()];
        if !ambiguous && (forward || right) {
            match blocks.remove(i + 1) {
                ReadingBlock::Paragraph(rest) => lines.extend(rest),
                ReadingBlock::Heading { text, .. } => lines.push(text),
                _ => unreachable!(),
            }
        }
        if !ambiguous && (left || bridge) {
            if let ReadingBlock::Paragraph(previous) = &mut blocks[i - 1] {
                previous.extend(lines);
                blocks.remove(i);
            }
        } else {
            blocks[i] = ReadingBlock::Paragraph(lines);
        }
    }
}

#[test]
fn standalone_titles_survive_a_following_sentence() {
    for (title, sentence) in [
        (
            "الحياة في الريف، في مطلع القرن العشرين",
            "بدأت الحياة تتغير مع مرور الزمن.",
        ),
        (
            "The road from the valley to London",
            "The journey began at sunrise.",
        ),
    ] {
        let heading = ReadingBlock::Heading {
            text: title.into(),
            secondary: false,
        };
        let mut blocks = vec![
            heading.clone(),
            ReadingBlock::Paragraph(vec![sentence.into()]),
        ];
        restore_prose(&mut blocks);
        assert_eq!(blocks[0], heading);
        assert_eq!(blocks.len(), 2);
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
pub(super) fn separate_entries(blocks: &mut Vec<ReadingBlock>, edges: Option<&ReadingSeamEdges>) {
    use crate::document_uploads::pdf::{index_entry_complete, navigation_entry};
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
                && !edges.is_some_and(|e| e.hanging.contains(line.trim()))
                && group
                    .last()
                    .is_some_and(|previous| index_entry_complete(previous))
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
        separate_entries(&mut blocks, None);
        assert_eq!(blocks.len(), count);
    }
}

#[test]
fn recovered_fragment_can_finish_or_bridge_paragraphs() {
    for (before, fragment, after, bridge) in [
        (
            "The sailors had traveled all the way to",
            "Iceland and the islands off the coast",
            "before turning home.",
            true,
        ),
        (
            "The final report described the whole community",
            "(including the families in the valley) as safe.'s",
            "Another expedition arrived the following week.",
            false,
        ),
        (
            "وصلت القافلة عند الغروب إلى",
            "المدينة القديمة، بعد رحلة طويلة عبر الجبال.",
            "في الصباح بدأت رحلة جديدة.",
            false,
        ),
    ] {
        let paragraph = |line: &str| ReadingBlock::Paragraph(vec![line.into()]);
        let mut blocks = vec![
            paragraph(before),
            ReadingBlock::Heading {
                text: fragment.into(),
                secondary: false,
            },
            paragraph(after),
        ];
        restore_prose(&mut blocks);
        let mut lines = vec![before.to_owned(), fragment.to_owned()];
        if bridge {
            lines.push(after.into());
        }
        assert_eq!(blocks[0], ReadingBlock::Paragraph(lines));
        if !bridge {
            assert_eq!(blocks[1], paragraph(after));
        }
    }
}

#[test]
fn competing_uncased_seams_preserve_independent_paragraphs() {
    let mut blocks = vec![
        ReadingBlock::Paragraph(vec!["وصلت القافلة عند الغروب إلى".into()]),
        ReadingBlock::Heading {
            text: "المدينة القديمة، بعد رحلة طويلة عبر الجبال".into(),
            secondary: false,
        },
        ReadingBlock::Paragraph(vec!["في الصباح بدأت رحلة جديدة.".into()]),
    ];
    restore_prose(&mut blocks);
    assert_eq!(blocks.len(), 3);
    assert!(blocks
        .iter()
        .all(|b| matches!(b, ReadingBlock::Paragraph(_))));
}

#[test]
fn saved_indexes_keep_wrapped_labels_and_separate_complete_neighbors() {
    for (start, end) in [
        ("Builder, apprentice of", "Marin, 12, 19"),
        ("Harbor, northern (pier 3", "extension), 21"),
        ("الميناء، بالقرب من", "المدينة، ١٢، ١٣"),
        ("Architect, 12,", "later works, 24"),
        ("Old harbor, cross-", "section, 15"),
    ] {
        let mut blocks = vec![ReadingBlock::Paragraph(
            ["Alpine, 2", start, end, "Valley, 30", "Woods, 44"]
                .map(String::from)
                .to_vec(),
        )];
        separate_entries(&mut blocks, None);
        assert_eq!(blocks.len(), 4, "{blocks:?}");
        assert_eq!(
            blocks[1],
            ReadingBlock::Paragraph(vec![start.into(), end.into()])
        );
    }
}

#[test]
fn completed_cross_references_release_the_next_subject() {
    for (entry, next) in [
        ("Coast, 12; see also Harbor", "Docks, 13"),
        ("الساحل، ١٢؛ انظر أيضا الميناء", "المرفأ، ١٣"),
    ] {
        let mut blocks = vec![ReadingBlock::Paragraph(
            [entry, next, "River, 14", "Valley, 15", "Wood, 16"]
                .map(String::from)
                .to_vec(),
        )];
        separate_entries(&mut blocks, None);
        assert_eq!(blocks.len(), 5);
    }
}

#[test]
fn detached_sources_do_not_absorb_the_next_paragraph() {
    for source in [
        "(Book iii, 9, 14)",
        "[المصدر، ٢٣]",
        "Press, 12 Hill Road, New Zealand",
    ] {
        let mut blocks = vec![
            ReadingBlock::Paragraph(vec![source.into()]),
            ReadingBlock::Heading {
                text: "Travelers who arrived at the station".into(),
                secondary: false,
            },
            ReadingBlock::Paragraph(vec!["found the doors closed.".into()]),
        ];
        restore_prose(&mut blocks);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0], ReadingBlock::Paragraph(vec![source.into()]));
    }
}

pub(super) fn prepare_pages(
    pages: &mut [Vec<ReadingBlock>],
    labels: &[Option<u32>],
    seam_edges: &[ReadingSeamEdges],
) {
    // Apply the same policy to saved layouts before computing navigation,
    // review counts and paragraph joins. The ZIP always includes original.pdf.
    for (index, blocks) in pages.iter_mut().enumerate() {
        for block in blocks.iter_mut() {
            block.demote_chart_axes();
            block.classify_years();
        }
        separate_entries(blocks, seam_edges.get(index));
        restore_prose(blocks);
        crate::document_uploads::pdf::visuals::prepare_saved_visuals(
            blocks,
            labels.get(index).copied().flatten(),
        );
    }
}
