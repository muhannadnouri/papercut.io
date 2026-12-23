use super::*;
#[derive(Default)]
pub(super) struct NoteIndex {
    pub(super) blocks: HashMap<u16, Vec<(usize, usize)>>,
    pub(super) native: HashMap<(usize, u16), Option<usize>>,
    pub(super) excluded: HashSet<usize>,
}

fn note_target(number: u16, page: usize, notes: &NoteIndex) -> Option<(usize, usize)> {
    let result = resolve_note_target(number, page, notes)?;
    (!notes.excluded.contains(&result.0)).then_some(result)
}

/// Note numbering may restart in every chapter. An ambiguous native destination
/// must stay unresolved even if a nearby note shares the number. Check page
/// selection after resolution so omitting a page never redirects its references.
fn resolve_note_target(number: u16, page: usize, notes: &NoteIndex) -> Option<(usize, usize)> {
    let candidates = notes.blocks.get(&number)?;
    if let Some(target_page) = notes.native.get(&(page, number)) {
        let target_page = (*target_page)?;
        let mut matches = candidates.iter().filter(|(page, _)| *page == target_page);
        let target = matches.next()?;
        return matches.next().is_none().then_some(*target);
    }
    let mut local = candidates
        .iter()
        .filter(|(candidate, _)| *candidate == page);
    match (local.next(), local.next()) {
        (Some(target), None) => Some(*target),
        (Some(_), Some(_)) => None,
        (None, _) => {
            let mut adjacent = candidates
                .iter()
                .filter(|(candidate, _)| page.checked_add(1) == Some(*candidate));
            match (adjacent.next(), adjacent.next(), candidates.as_slice()) {
                (Some(target), None, _) | (None, None, [target]) => Some(*target),
                _ => None,
            }
        }
    }
}

type NoteReferences = Vec<((usize, usize), String)>;

fn write_note_reference(
    writer: &mut impl Write,
    value: &str,
    target: (usize, usize),
    page: usize,
    block: usize,
    references: &mut NoteReferences,
) -> std::io::Result<()> {
    let id = format!("page-{page}-block-{block}-ref-{}", references.len() + 1);
    let (note_page, note_block) = target;
    write!(
        writer,
        r##"<a id="{id}" href="#page-{note_page}-block-{note_block}" role="doc-noteref">{}</a>"##,
        escape_html_text(value)
    )?;
    references.push((target, id));
    Ok(())
}

pub(super) fn write_styled(
    writer: &mut impl Write,
    text: &str,
    runs: &[TextStyleRun],
    page: usize,
    block: usize,
    notes: &NoteIndex,
) -> std::io::Result<NoteReferences> {
    let mut references = Vec::new();
    let mut offset = 0;
    for run in runs {
        write_references(
            writer,
            &text[offset..run.start],
            page,
            block,
            notes,
            &mut references,
        )?;
        let value = &text[run.start..run.end];
        if run.flags & STYLE_BOLD != 0 {
            write!(writer, "<strong>")?;
        }
        if run.flags & STYLE_ITALIC != 0 {
            write!(writer, "<em>")?;
        }
        if run.flags & STYLE_SUPERSCRIPT != 0 {
            write!(writer, "<sup>")?;
        }
        let target = (run.flags & STYLE_SUPERSCRIPT != 0)
            .then(|| page_number(value.trim()).and_then(|n| u16::try_from(n).ok()))
            .flatten()
            .and_then(|number| note_target(number, page, notes));
        if let Some(target) = target {
            write_note_reference(writer, value, target, page, block, &mut references)?;
        } else {
            write_references(writer, value, page, block, notes, &mut references)?;
        }
        if run.flags & STYLE_SUPERSCRIPT != 0 {
            write!(writer, "</sup>")?;
        }
        if run.flags & STYLE_ITALIC != 0 {
            write!(writer, "</em>")?;
        }
        if run.flags & STYLE_BOLD != 0 {
            write!(writer, "</strong>")?;
        }
        offset = run.end;
    }
    write_references(writer, &text[offset..], page, block, notes, &mut references)?;
    Ok(references)
}

fn write_references(
    writer: &mut impl Write,
    mut text: &str,
    page: usize,
    block: usize,
    notes: &NoteIndex,
    references: &mut NoteReferences,
) -> std::io::Result<()> {
    while let Some((prefix, tail)) = text.split_once('[') {
        write!(writer, "{}", escape_html_text(prefix))?;
        if let Some((label, target, rest)) = tail.split_once(']').and_then(|(label, rest)| {
            if label.chars().any(char::is_whitespace) {
                return None;
            }
            let number = u16::try_from(page_number(label)?).ok()?;
            let target = note_target(number, page, notes)?;
            Some((label, target, rest))
        }) {
            let marker = &text[prefix.len()..prefix.len() + label.len() + 2];
            write_note_reference(writer, marker, target, page, block, references)?;
            text = rest;
        } else {
            write!(writer, "[")?;
            text = tail;
        }
    }
    write!(writer, "{}", escape_html_text(text))
}

/// A reference near a page break can have its note on the next page. Require
/// a matching inline reference before treating a bracketed list item as a note.
pub(super) fn mark_cross_page_notes(pages: &mut [Vec<ReadingBlock>]) {
    for page in 1..pages.len() {
        let (previous, remaining) = pages.split_at_mut(page);
        let previous = &previous[page - 1];
        let blocks = &mut remaining[0];
        for block in blocks.iter_mut().rev().take(3) {
            let ReadingBlock::Paragraph(lines) = block else {
                continue;
            };
            let [text] = lines.as_slice() else { continue };
            let Some((label, body)) = text
                .strip_prefix('[')
                .and_then(|value| value.split_once(']'))
            else {
                continue;
            };
            if !(1..=3).contains(&label.len())
                || !label.bytes().all(|c| c.is_ascii_digit())
                || !body.starts_with(char::is_whitespace)
                || body.split_whitespace().count() < 3
            {
                continue;
            }
            let reference = &text[..label.len() + 2];
            if previous.iter().any(|block| match block {
                ReadingBlock::Paragraph(lines) => lines
                    .iter()
                    .any(|line| !line.starts_with(reference) && line.contains(reference)),
                _ => false,
            }) {
                *block = ReadingBlock::Footnote {
                    number: label.parse().expect("at most three ASCII digits"),
                    text: text.clone(),
                };
            }
        }
    }
}

/// Index every note before filtering links. An omitted destination must not
/// redirect a reference to the same note number in another chapter.
pub(super) fn index_notes(
    pages: &[Vec<ReadingBlock>],
    included: &[bool],
    native_notes: &[NativeNote],
) -> NoteIndex {
    let mut notes = NoteIndex {
        excluded: included
            .iter()
            .enumerate()
            .filter_map(|(index, keep)| (!keep).then_some(index + 1))
            .collect(),
        ..Default::default()
    };
    for (index, blocks) in pages.iter().enumerate() {
        for (block_index, block) in blocks.iter().enumerate() {
            if let ReadingBlock::Footnote { number, .. } = block {
                notes
                    .blocks
                    .entry(*number)
                    .or_default()
                    .push((index + 1, block_index + 1));
            }
        }
    }
    for note in native_notes.iter().take(4000) {
        if (1..=pages.len()).contains(&note.page) && (1..=pages.len()).contains(&note.target_page) {
            notes
                .native
                .entry((note.page, note.number))
                .and_modify(|page| {
                    if *page != Some(note.target_page) {
                        *page = None;
                    }
                })
                .or_insert(Some(note.target_page));
        }
    }
    notes
}
