// SPDX-License-Identifier: Apache-2.0
//! Reading order uses whitespace cuts in the upright page. Tables require
//! repeated cell alignment and numeric rows before they receive table semantics.

use super::super::number_cell;
use super::super::page_text::MAX_TABLE_COLUMNS;
use super::page::Line;
use crate::document_uploads::pdf::{
    catalog_number, heading_label_tail, index_entry_complete, navigation_entry, page_number,
    predominantly_arabic, ContentsPage, ReadingBlock, STYLE_BOLD, STYLE_SUPERSCRIPT,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, GenericImageView};

// Coverage rectangles are page coordinates [left, top, right, bottom].
// Keep them only for this pass so stored layouts need no migration.
pub(super) fn analyze<'a>(
    lines: &'a [Line],
    deskewed: bool,
    raster: Option<(&DynamicImage, f32, f32)>,
) -> (Vec<&'a Line>, Vec<ReadingBlock>, Vec<[f32; 4]>) {
    let mut sizes: Vec<_> = lines.iter().map(height).collect();
    sizes.sort_by(f32::total_cmp);
    let Some(&unit) = sizes.get(sizes.len() / 2) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let unit = unit.max(1.0);
    let rtl = super::super::right_to_left(lines.iter().flat_map(|line| line.text.chars()), false);
    let mut ordered: Vec<_> = lines.iter().collect();
    // Short table cells may keep some vertical drift after deskew.
    let overlap = if deskewed { 0.4 } else { 0.5 };
    order_rows(&mut ordered, rtl, overlap);
    let mut rows: Vec<Vec<&Line>> = Vec::new();
    for line in ordered {
        if let Some(row) = rows
            .last_mut()
            .filter(|row| same_row(row[0], line, overlap))
        {
            row.push(line);
        } else {
            rows.push(vec![line]);
        }
    }

    if let Some((ordered, contents)) = contents_page(&rows, unit, rtl) {
        return (ordered, contents, Vec::new());
    }
    let mut covered = Vec::new();
    let mut result = Vec::new();
    let mut pending = Vec::new();
    let mut ordered = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < rows.len() {
        if let Some((count, mut table)) = table_at(&rows[index..], unit, rtl) {
            // Consume the whole group so its tail cannot become another table.
            table.demote_chart_axes();
            text_blocks(
                std::mem::take(&mut pending),
                unit,
                rtl,
                raster,
                &mut ordered,
                &mut result,
                &mut covered,
            );
            for row in &mut rows[index..index + count] {
                if let ReadingBlock::Table {
                    rtl: Some(direction),
                    ..
                } = &table
                {
                    sort_inline(row, *direction);
                }
                ordered.extend(row.iter().copied());
            }
            result.push(table);
            index += count;
        } else {
            pending.extend(rows[index].iter().copied());
            index += 1;
        }
    }
    text_blocks(
        pending,
        unit,
        rtl,
        raster,
        &mut ordered,
        &mut result,
        &mut covered,
    );
    mark_footnotes(
        &mut result,
        &ordered,
        unit,
        raster.map(|(_, _, height)| height),
    );
    (ordered, result, covered)
}

/// Pair separately detected page numbers with titles on their original rows.
fn contents_page<'a>(
    rows: &[Vec<&'a Line>],
    unit: f32,
    rtl: bool,
) -> Option<(Vec<&'a Line>, Vec<ReadingBlock>)> {
    if rtl {
        if let Some(blocks) = rtl_contents_page(rows, unit) {
            return Some((rows.iter().flatten().copied().collect(), blocks));
        }
    }
    let heading = rows
        .iter()
        .position(|row| row.len() == 1 && contents_heading(&row[0].text))?;
    let row_text = |row: &[&Line]| {
        row.iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let entry = |text: &str, row: &[&Line]| {
        let (label, token) = text.trim().rsplit_once(char::is_whitespace)?;
        let number = page_number(token)?;
        let destination = if rtl
            && !row.last().is_some_and(|line| {
                line.source == "text"
                    || (line.number_confirmed && page_number(&line.text) == Some(number))
            }) {
            ContentsPage::Uncertain(token.into())
        } else {
            ContentsPage::Number(number)
        };
        let label = label.trim_end_matches(['.', ' ', '…']).trim();
        (!label.is_empty() && label.chars().any(char::is_alphabetic))
            .then(|| (label.to_owned(), destination))
    };
    let mut blocks = Vec::new();
    let mut entries = Vec::new();
    let mut paired = 0;
    let mut index = 0;
    while index < rows.len() {
        let row = &rows[index];
        let mut text = row_text(row);
        let mut parsed = (index > heading).then(|| entry(&text, row)).flatten();
        if index > heading && parsed.is_none() && text.split_whitespace().count() > 1 {
            if let Some(next) = rows.get(index + 1) {
                let a = row[0].layout_bounds;
                let b = next[0].layout_bounds;
                let indent = if rtl { a[2] - b[2] } else { b[0] - a[0] };
                if indent >= unit * 0.4 && b[1] - a[3] <= unit {
                    if let Some((label, number)) = entry(&row_text(next), next) {
                        text.push(' ');
                        text.push_str(&label);
                        parsed = Some((text.clone(), number));
                        index += 1;
                    }
                }
            }
        }
        if let Some(entry) = parsed {
            entries.push(entry);
            paired += 1;
        } else {
            if !entries.is_empty() {
                blocks.push(ReadingBlock::Contents(std::mem::take(&mut entries)));
            }
            if index == heading {
                blocks.push(ReadingBlock::Heading {
                    text,
                    secondary: false,
                });
            } else {
                blocks.push(ReadingBlock::Paragraph(vec![text]));
            }
        }
        index += 1;
    }
    if !entries.is_empty() {
        blocks.push(ReadingBlock::Contents(entries));
    }
    (paired >= 3).then(|| (rows.iter().flatten().copied().collect(), blocks))
}

fn contents_heading(text: &str) -> bool {
    matches!(
        text.trim().to_lowercase().as_str(),
        "contents"
            | "table of contents"
            | "sommaire"
            | "table des matières"
            | "contenido"
            | "índice de contenidos"
            | "inhaltsverzeichnis"
            | "الفهرس"
            | "فهرس المحتويات"
            | "المحتويات"
            | "جدول المحتويات"
    )
}

/// Arabic contents often continue over several pages without repeating their
/// heading. Require a repeated, narrow left-hand destination column alongside
/// Arabic titles before interpreting a headingless page as contents.
fn rtl_contents_page<'a>(rows: &[Vec<&'a Line>], unit: f32) -> Option<Vec<ReadingBlock>> {
    let candidate = |row: &[&'a Line]| {
        let (number, title) = row.split_last()?;
        let [left, _, right, _] = number.layout_bounds;
        (!title.is_empty()
            && right - left <= 3.4 * unit
            && number.text.chars().count() <= 8
            && !predominantly_arabic(number.text.chars())
            && predominantly_arabic(title.iter().flat_map(|line| line.text.chars())))
        .then_some(*number)
    };
    let candidates: Vec<_> = rows.iter().filter_map(|row| candidate(row)).collect();
    let aligned = |a: &Line, b: &Line| (a.layout_bounds[0] - b.layout_bounds[0]).abs() <= unit;
    let column = candidates.iter().max_by_key(|line| {
        candidates
            .iter()
            .filter(|other| aligned(line, other))
            .count()
    })?;
    let aligned_count = candidates
        .iter()
        .filter(|line| aligned(column, line))
        .count();
    if aligned_count < 5 || aligned_count * 4 < rows.len() {
        return None;
    }
    // A table can also have a narrow numeric column. Contents titles wrap or
    // have several words, and their destinations occupy the same outer edge.
    let long_titles = rows
        .iter()
        .filter(|row| {
            candidate(row).is_some_and(|line| aligned(column, line))
                && row[..row.len() - 1]
                    .iter()
                    .any(|line| line.text.split_whitespace().count() >= 3)
        })
        .count();
    let wrapped = rows
        .windows(2)
        .filter(|pair| {
            candidate(&pair[1]).is_some_and(|line| aligned(column, line))
                && pair[0].len() == 1
                && pair[0][0].layout_bounds[0] > column.layout_bounds[2]
                && predominantly_arabic(pair[0][0].text.chars())
                && pair[1][0].layout_bounds[1] - pair[0][0].layout_bounds[3] <= 1.8 * unit
        })
        .count();
    let column_heading = rows.iter().flatten().any(|line| {
        matches!(line.text.trim(), "الصفحة" | "صفحة") && horizontal_overlap(column, line) > 0.0
    });
    if long_titles < 2 || (wrapped < 2 && !column_heading) {
        return None;
    }
    let mut blocks = Vec::new();
    let mut entries = Vec::new();
    let mut pending: Vec<&Line> = Vec::new();
    for row in rows {
        let number = candidate(row).filter(|line| aligned(column, line));
        let inline = (row.len() == 1 && row[0].layout_bounds[0] <= column.layout_bounds[2] + unit)
            .then(|| row[0].text.rsplit_once(char::is_whitespace))
            .flatten()
            .filter(|(title, token)| {
                predominantly_arabic(title.chars()) && page_number(token).is_some()
            });
        let heading = row.len() == 1 && contents_heading(&row[0].text);
        let wraps = !heading
            && row.iter().all(|line| {
                line.layout_bounds[0] > column.layout_bounds[2]
                    && predominantly_arabic(line.text.chars())
            });
        if pending.last().is_some_and(|previous| {
            row[0].layout_bounds[1] - previous.layout_bounds[3] > 1.8 * unit
        }) || (number.is_none() && inline.is_none() && !wraps)
        {
            if !entries.is_empty() {
                blocks.push(ReadingBlock::Contents(std::mem::take(&mut entries)));
            }
            if !pending.is_empty() {
                blocks.push(ReadingBlock::Paragraph(
                    pending.drain(..).map(|line| line.text.clone()).collect(),
                ));
            }
        }
        if let Some(number) = number {
            pending.extend(row[..row.len() - 1].iter().copied());
            let title = pending
                .drain(..)
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let page = page_number(&number.text)
                .filter(|&page| page > 0 && number.number_confirmed)
                .map(ContentsPage::Number)
                .unwrap_or_else(|| ContentsPage::Uncertain(number.text.clone()));
            entries.push((title, page));
        } else if let Some((title, token)) = inline {
            let title = pending
                .drain(..)
                .map(|line| line.text.as_str())
                .chain(std::iter::once(title))
                .collect::<Vec<_>>()
                .join(" ");
            entries.push((title, ContentsPage::Uncertain(token.to_owned())));
        } else if heading {
            blocks.push(ReadingBlock::Heading {
                text: row[0].text.clone(),
                secondary: false,
            });
        } else if wraps {
            pending.extend(row.iter().copied());
        } else {
            blocks.push(ReadingBlock::Paragraph(
                row.iter().map(|line| line.text.clone()).collect(),
            ));
        }
    }
    if !entries.is_empty() {
        blocks.push(ReadingBlock::Contents(entries));
    }
    if !pending.is_empty() {
        blocks.push(ReadingBlock::Paragraph(
            pending.into_iter().map(|line| line.text.clone()).collect(),
        ));
    }
    Some(blocks)
}

fn native_note_number(line: &Line, unit: f32, page_height: Option<f32>) -> Option<u16> {
    if height(line) > unit * 1.15
        || !page_height.is_some_and(|height| line.layout_bounds[1] > height * 0.65)
    {
        return None;
    }
    let run = line
        .styles
        .first()
        .filter(|run| run.start == 0 && run.flags & STYLE_SUPERSCRIPT != 0)?;
    if !line.text.get(run.end..)?.starts_with(char::is_whitespace) {
        return None;
    }
    line.text.get(..run.end)?.trim().parse().ok()
}

fn mark_footnotes(
    blocks: &mut [ReadingBlock],
    ordered: &[&Line],
    unit: f32,
    page_height: Option<f32>,
) {
    let mut earlier = Vec::new();
    let mut assigned = std::collections::HashSet::new();
    for block in blocks {
        let ReadingBlock::Paragraph(lines) = block else {
            continue;
        };
        if let Some(first) = lines.first() {
            if let Some((position, line)) = ordered
                .iter()
                .enumerate()
                .find(|(_, line)| &line.text == first)
            {
                if let Some(number) = native_note_number(line, unit, page_height) {
                    let cited = ordered[..position].iter().any(|line| {
                        line.styles.iter().any(|run| {
                            run.flags & STYLE_SUPERSCRIPT != 0
                                && line
                                    .text
                                    .get(run.start..run.end)
                                    .and_then(|text| text.trim().parse::<u16>().ok())
                                    == Some(number)
                        })
                    });
                    let at_bottom =
                        page_height.is_some_and(|height| line.layout_bounds[1] > height * 0.85);
                    if (cited || at_bottom) && assigned.insert(number) {
                        *block = ReadingBlock::Footnote {
                            number,
                            text: lines.join(" "),
                        };
                        continue;
                    }
                }
            }
        }
        if let [text] = lines.as_slice() {
            let text = text.as_str();
            if let Some((label, rest)) = text
                .strip_prefix('[')
                .and_then(|value| value.split_once(']'))
            {
                if (1..=3).contains(&label.len())
                    && label.bytes().all(|c| c.is_ascii_digit())
                    && rest.starts_with(char::is_whitespace)
                    && earlier
                        .iter()
                        .any(|line: &String| line.contains(&text[..label.len() + 2]))
                {
                    let number = label.parse().expect("at most three ASCII digits");
                    if assigned.insert(number) {
                        *block = ReadingBlock::Footnote {
                            number,
                            text: text.to_owned(),
                        };
                        continue;
                    }
                }
            }
        }
        earlier.extend(lines.iter().cloned());
    }
}

fn table_at(rows: &[Vec<&Line>], unit: f32, rtl: bool) -> Option<(usize, ReadingBlock)> {
    let mut length = 0;
    for row in rows {
        if row.len() < 2
            || row.len() > MAX_TABLE_COLUMNS
            || row
                .iter()
                .any(|line| line.text.split_whitespace().count() > 7)
        {
            break;
        }
        if length > 0 {
            let gap = midpoint(row[0]) - midpoint(rows[length - 1][0]);
            if gap > 4.0 * unit {
                break;
            }
        }
        length += 1;
    }
    if length < 3 {
        return None;
    }
    let template = rows[..length].iter().max_by_key(|row| row.len())?;
    if template.len() > 8 {
        // A footer with a page number can align to two of the columns.
        // Leave sparse edges for the normal text pass.
        let sparse = |row: &Vec<&Line>| row.len() * 2 < template.len();
        if sparse(&rows[0]) {
            return None;
        }
        while sparse(&rows[length - 1]) {
            length -= 1;
        }
    }
    // A translated introduction can outweigh every label in the table.
    // Choose the label edge before counting numeric cells in the other columns.
    let rtl = super::super::right_to_left(
        rows[..length]
            .iter()
            .flatten()
            .flat_map(|line| line.text.chars()),
        rtl,
    );
    let mut columns = template.clone();
    sort_inline(&mut columns, rtl);
    let mut tight = false;
    for pair in columns.windows(2) {
        let left = pair[0].layout_bounds;
        let right = pair[1].layout_bounds;
        let gap = (right[0] - left[2]).max(left[0] - right[2]);
        if gap < unit * 0.5 {
            return None;
        }
        tight |= gap < unit;
    }
    let mut mapped = Vec::new();
    let mut dense_rows = 0;
    let mut numeric_rows = 0;
    let mut headers = 0;
    for row in &rows[..length] {
        let mut cells = vec![None; columns.len()];
        for line in row {
            let [x0, _, x1, _] = line.layout_bounds;
            let (index, distance) = columns
                .iter()
                .enumerate()
                .map(|(i, column)| {
                    (
                        i,
                        (column.layout_bounds[0] - x0)
                            .abs()
                            .min((column.layout_bounds[2] - x1).abs()),
                    )
                })
                .min_by(|(_, a), (_, b)| a.total_cmp(b))?;
            if distance > 1.2 * unit || cells[index].replace(line.text.clone()).is_some() {
                return None;
            }
        }
        let numeric = cells
            .iter()
            .skip(1)
            .flatten()
            .filter(|cell| number_cell(cell))
            .count();
        if numeric > 0 {
            numeric_rows += 1;
            if numeric * 2 >= columns.len() {
                dense_rows += 1;
            }
        } else if numeric_rows == 0 {
            headers += 1;
        } else {
            return None;
        }
        mapped.push(cells);
    }
    // A single long row could be a line of labels above unrelated text.
    // Require repeated alignment across most of a wide numeric grid.
    if (columns.len() > 8 || tight) && (dense_rows < 3 || dense_rows * 2 < numeric_rows) {
        return None;
    }
    (numeric_rows >= 2).then_some((
        length,
        ReadingBlock::Table {
            rtl: Some(rtl),
            rows: mapped,
            headers,
        },
    ))
}

/// Merge adjacent display lines only when their alignment and type size match.
/// Numbered entries are separate link destinations even when styled identically.
fn continues_display_heading(old: &Line, line: &Line, unit: f32) -> bool {
    let numbered = heading_label_tail(&line.text).is_some() || catalog_number(&line.text).is_some();
    if numbered || !(is_bold(line) || is_uppercase(line)) {
        return false;
    }
    let a = old.layout_bounds;
    let b = line.layout_bounds;
    let close = (b[1] - a[3]).abs() <= unit * 0.65;
    let same_size = (height(old) - height(line)).abs() <= unit * 0.25;
    let left_aligned = (a[0] - b[0]).abs() <= unit * 0.6;
    let centered = (a[0] + a[2] - b[0] - b[2]).abs() <= unit * 1.5;
    close && same_size && (left_aligned || centered)
}

fn text_blocks<'a>(
    mut lines: Vec<&'a Line>,
    unit: f32,
    rtl: bool,
    raster: Option<(&DynamicImage, f32, f32)>,
    reading_order: &mut Vec<&'a Line>,
    blocks: &mut Vec<ReadingBlock>,
    covered: &mut Vec<[f32; 4]>,
) {
    let reference_lines = lines
        .iter()
        .filter(|line| navigation_entry(&line.text))
        .count();
    let index_page = reference_lines >= 5 && reference_lines * 3 >= lines.len();
    let mut ordered = Vec::new();
    if !index_page || !order_reference_columns(&lines, unit, rtl, &mut ordered) {
        order_columns(&mut lines, unit, rtl, 0, &mut ordered);
    }
    reading_order.extend(ordered.iter().copied());
    let catalog_numbers: Vec<_> = ordered
        .iter()
        .filter_map(|line| catalog_number(&line.text))
        .collect();
    let catalog = catalog_numbers.len() >= 3
        || catalog_numbers
            .windows(2)
            .any(|pair| pair[0].checked_add(1) == Some(pair[1]));
    let bibliography = ordered.iter().any(|line| {
        matches!(
            line.text.trim().to_lowercase().as_str(),
            "bibliography" | "references" | "works cited"
        )
    });
    let mut paragraph = Vec::new();
    let mut items = Vec::new();
    let mut previous: Option<&Line> = None;
    for (index, &line) in ordered.iter().enumerate() {
        if section_break(&line.text) {
            flush_paragraph(&mut paragraph, blocks);
            if !items.is_empty() {
                blocks.push(ReadingBlock::List(std::mem::take(&mut items)));
            }
            blocks.push(ReadingBlock::SectionBreak);
            previous = None;
            continue;
        }
        if let Some(item) = bullet(&line.text) {
            flush_paragraph(&mut paragraph, blocks);
            items.push(item.to_owned());
            previous = Some(line);
            continue;
        }
        if !items.is_empty()
            && previous.is_some_and(|old| {
                let a = old.layout_bounds;
                let b = line.layout_bounds;
                (b[1] - a[3]).abs() <= unit
                    && if rtl {
                        b[2] < a[2] - unit * 0.5
                    } else {
                        b[0] > a[0] + unit * 0.5
                    }
            })
        {
            if let Some(item) = items.last_mut() {
                item.push(' ');
                item.push_str(&line.text);
            }
            previous = Some(line);
            continue;
        }
        if !items.is_empty() {
            blocks.push(ReadingBlock::List(std::mem::take(&mut items)));
        }
        let above = &ordered[..index];
        let continues_heading = paragraph.is_empty()
            && above
                .last()
                .is_some_and(|old| continues_display_heading(old, line, unit));
        if continues_heading {
            if let Some(ReadingBlock::Heading { text, .. }) = blocks.last_mut() {
                text.push(' ');
                text.push_str(&line.text);
                previous = None;
                continue;
            }
        }
        if let Some(figure) = figure(line, above, unit, raster, covered) {
            flush_paragraph(&mut paragraph, blocks);
            blocks.push(figure);
            previous = None;
        } else if let Some(secondary) = (!catalog || catalog_number(&line.text).is_none())
            .then(|| heading(line, unit, above, ordered.get(index + 1).copied()))
            .flatten()
        {
            flush_paragraph(&mut paragraph, blocks);
            blocks.push(ReadingBlock::Heading {
                text: line.text.clone(),
                secondary,
            });
            previous = None;
        } else {
            let starts_entry = catalog && catalog_number(&line.text).is_some();
            let starts_note =
                native_note_number(line, unit, raster.map(|(_, _, height)| height)).is_some();
            let paragraph_break = previous.is_some_and(|old| {
                if same_row(old, line, 0.5) {
                    return false;
                }
                let a = old.layout_bounds;
                let b = line.layout_bounds;
                let overlap = a[2].min(b[2]) - a[0].max(b[0]);
                let indent = if rtl { a[2] - b[2] } else { b[0] - a[0] };
                let previous_ends = old.text.trim_end().ends_with(['.', '!', '?', '。', '؟']);
                let new_column = overlap <= 0.0 || b[1] < a[1];
                let extra_spacing = b[1] - a[3] > 0.95 * unit;
                // In a hanging index, a deeper line continues the previous
                // label. The leading edge is on the right for RTL columns.
                let continuation = index_page && indent > 0.8 * unit;
                let indented_sentence = !index_page && indent > 0.8 * unit && previous_ends;
                let new_subject = index_page
                    && !continuation
                    && index_entry_complete(&old.text)
                    && line.text.starts_with(char::is_alphabetic);
                let hanging_indent = indent < -0.8 * unit && (index_page || bibliography);
                new_column || extra_spacing || indented_sentence || new_subject || hanging_indent
            });
            if starts_entry || starts_note || paragraph_break {
                flush_paragraph(&mut paragraph, blocks);
            }
            paragraph.push(line.text.clone());
            previous = Some(line);
        }
    }
    if !items.is_empty() {
        blocks.push(ReadingBlock::List(items));
    }
    flush_paragraph(&mut paragraph, blocks);
}

fn flush_paragraph(paragraph: &mut Vec<String>, blocks: &mut Vec<ReadingBlock>) {
    if !paragraph.is_empty() {
        blocks.push(ReadingBlock::Paragraph(std::mem::take(paragraph)));
    }
}

/// A standalone ornament can start with the same marker as a list item.
fn section_break(text: &str) -> bool {
    text.trim() == "⁂"
        || text
            .chars()
            .filter(|c| !c.is_whitespace())
            .eq("***".chars())
}

fn bullet(text: &str) -> Option<&str> {
    let text = text
        .strip_prefix(['•', '◦', '▪', '‣'])
        .or_else(|| text.strip_prefix("* "))?
        .trim_start();
    (!text.is_empty()).then_some(text)
}

fn is_bold(line: &Line) -> bool {
    line.styles
        .iter()
        .filter(|run| run.flags & STYLE_BOLD != 0)
        .map(|run| run.end - run.start)
        .sum::<usize>()
        * 5
        >= line.text.len() * 4
}

fn is_uppercase(line: &Line) -> bool {
    let letters = line.text.chars().filter(|c| c.is_alphabetic());
    letters.clone().count() > 0 && letters.clone().all(|c| c.is_uppercase())
}

fn heading(line: &Line, unit: f32, above: &[&Line], below: Option<&Line>) -> Option<bool> {
    if line.low_contrast && predominantly_arabic(line.text.chars()) {
        return None;
    }
    let bold = is_bold(line);
    let uppercase =
        is_uppercase(line) && line.text.chars().filter(|c| c.is_alphabetic()).count() >= 8;
    let looks_like_prose = line.text.split_whitespace().count() > 10
        || line.text.ends_with(['.', ';', '?', '!', '؟', '؛']);
    let display_style = uppercase && bold;
    if (looks_like_prose && !display_style)
        || line.text.starts_with(char::is_lowercase)
        || !line.text.chars().any(char::is_alphabetic)
    {
        return None;
    }
    if height(line) >= 1.25 * unit || uppercase {
        return Some(false);
    }
    let gap_above = above
        .iter()
        .filter(|other| horizontal_overlap(line, other) > 0.0)
        .map(|other| line.layout_bounds[1] - other.layout_bounds[3])
        .filter(|gap| *gap >= 0.0)
        .min_by(f32::total_cmp)
        .unwrap_or(f32::INFINITY);
    let gap_below = below.map_or(0.0, |other| other.layout_bounds[1] - line.layout_bounds[3]);
    let centered = below.is_some_and(|other| {
        let a = line.layout_bounds;
        let b = other.layout_bounds;
        (a[0] + a[2] - b[0] - b[2]).abs() < 1.5 * unit && a[2] - a[0] < (b[2] - b[0]) * 0.92
    });
    ((height(line) >= 1.08 * unit || centered) && gap_above >= 1.1 * unit && gap_below >= unit)
        .then_some(true)
}

fn figure(
    caption: &Line,
    above: &[&Line],
    unit: f32,
    raster: Option<(&DynamicImage, f32, f32)>,
    covered: &mut Vec<[f32; 4]>,
) -> Option<ReadingBlock> {
    let (image, width, height) = raster?;
    let mut words = caption.text.split_whitespace();
    let label = words.next()?.to_ascii_lowercase();
    if !matches!(label.as_str(), "figure" | "fig." | "figura" | "abbildung")
        || !words.next()?.starts_with(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    // shortcut: recover captioned inline figures above the caption. Use PDF
    // object geometry if coverage of floating or uncaptioned graphics is needed.
    let bottom = caption.bounds[1] - unit * 0.35;
    let top = above
        .iter()
        .map(|line| line.bounds[3])
        .filter(|&end| end <= bottom)
        .max_by(f32::total_cmp)
        .map_or(0.0, |end| end + unit * 0.5);
    if bottom - top < unit * 3.0 {
        return None;
    }
    let sy = image.height() as f32 / height;
    let y0 = (top * sy).clamp(0.0, image.height() as f32) as u32;
    let y1 = (bottom * sy).clamp(0.0, image.height() as f32) as u32;
    let mut bounds = (image.width(), y1, 0, y0);
    for y in y0..y1 {
        for x in 0..image.width() {
            let pixel = image.get_pixel(x, y).0;
            if pixel[..3].iter().any(|&channel| channel < 155) {
                bounds = (
                    bounds.0.min(x),
                    bounds.1.min(y),
                    bounds.2.max(x + 1),
                    bounds.3.max(y + 1),
                );
            }
        }
    }
    let (left, top, right, bottom) = bounds;
    if right.saturating_sub(left) < (unit * 3.0 * image.width() as f32 / width) as u32
        || bottom.saturating_sub(top) < (unit * 2.0 * sy) as u32
    {
        return None;
    }
    let crop = image.crop_imm(left, top, right - left, bottom - top);
    let figure = cropped_figure(caption.text.clone(), &crop, image.width())?;
    let sx = image.width() as f32 / width;
    covered.push([
        left as f32 / sx,
        top as f32 / sy,
        right as f32 / sx,
        bottom as f32 / sy,
    ]);
    Some(figure)
}

fn cropped_figure(caption: String, crop: &DynamicImage, page_width: u32) -> Option<ReadingBlock> {
    Some(ReadingBlock::Figure {
        caption,
        jpeg: preview_jpeg(crop)?,
        page_width_percent: Some(
            (100.0 * crop.width() as f32 / page_width as f32)
                .round()
                .clamp(1.0, 100.0) as u8,
        ),
    })
}

/// PDF masks and artwork can paint the same area in several passes. The
/// raster already contains their composite, so crop each area just once.
/// Compare positions on this page only. Repeated logos elsewhere are valid.
fn overlaps([left, top, right, bottom]: [f32; 4], [l, t, r, b]: [f32; 4]) -> bool {
    let overlap_x = (right.min(r) - left.max(l)).max(0.0);
    let overlap_y = (bottom.min(b) - top.max(t)).max(0.0);
    let smaller = ((right - left) * (bottom - top)).min((r - l) * (b - t));
    overlap_x * overlap_y >= 0.9 * smaller
}

fn image_crops(regions: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let mut crops: Vec<[f32; 4]> = Vec::new();
    for &[x, y, width, height] in regions {
        if width <= 0.0 || height <= 0.0 {
            continue;
        }
        let mut rect = [x, y, x + width, y + height];
        // At most 16 regions. Recheck after a merge that expands the bounds.
        while let Some(index) = crops.iter().position(|&other| overlaps(rect, other)) {
            let [l, t, r, b] = crops.remove(index);
            rect = [
                l.min(rect[0]),
                t.min(rect[1]),
                r.max(rect[2]),
                b.max(rect[3]),
            ];
        }
        crops.push(rect);
    }
    crops
}

/// Preserve painted image objects from a visible native page, including
/// small illustrations that fall below the general raster coverage threshold.
pub(super) fn insert_native_images(
    blocks: &mut Vec<ReadingBlock>,
    lines: &[Line],
    raster: &DynamicImage,
    width: f32,
    height: f32,
    regions: &[[f32; 4]],
    covered: &mut Vec<[f32; 4]>,
) -> bool {
    if regions.len() > 16
        || regions
            .iter()
            .any(|region| region.iter().any(|v| !v.is_finite()))
    {
        return false;
    }
    let sx = raster.width() as f32 / width;
    let sy = raster.height() as f32 / height;
    let crops = image_crops(regions);
    let body = ReadingBlock::has_body_text(blocks);
    let mut complete = !crops.is_empty();
    for rect @ [x, y, x_end, y_end] in crops {
        if covered.iter().any(|&existing| overlaps(rect, existing)) {
            continue;
        }
        // A small native mask inside an existing line duplicates the printed
        // glyphs. Compare in source coordinates, independent of reading direction.
        if body
            && x_end - x <= width * 0.15
            && lines.iter().any(|line| {
                let [l, t, r, b] = line.bounds;
                let pad = (b - t) * 0.2;
                x >= l - pad
                    && x_end <= r + pad
                    && y >= t - pad
                    && y_end <= b + pad
                    && ((line.source == "text" && line.text.chars().count() >= 4)
                        || page_number(line.text.trim()).is_some())
            })
        {
            continue;
        }
        let left = (x * sx).floor().clamp(0.0, raster.width() as f32) as u32;
        let top = (y * sy).floor().clamp(0.0, raster.height() as f32) as u32;
        let right = (x_end * sx).ceil().clamp(0.0, raster.width() as f32) as u32;
        let bottom = (y_end * sy).ceil().clamp(0.0, raster.height() as f32) as u32;
        if right <= left || bottom <= top {
            complete = false;
            continue;
        }
        let image = raster.crop_imm(left, top, right - left, bottom - top);
        let Some(figure) = cropped_figure(String::new(), &image, raster.width()) else {
            complete = false;
            continue;
        };
        let position = blocks
            .iter()
            .position(|block| {
                let first = match block {
                    ReadingBlock::Paragraph(lines) => lines.first().map(String::as_str),
                    ReadingBlock::Heading { text, .. } => Some(text.as_str()),
                    _ => None,
                };
                first.is_some_and(|text| {
                    lines
                        .iter()
                        .any(|line| line.text == text && line.bounds[1] >= y_end)
                })
            })
            .unwrap_or(blocks.len());
        blocks.insert(position, figure);
        covered.push(rect);
    }
    complete
}

/// Detect substantial dark regions outside all recognized line boxes.
pub(super) fn has_unrepresented_art(
    image: &DynamicImage,
    lines: &[Line],
    width: f32,
    height: f32,
    covered: &[[f32; 4]],
) -> bool {
    let image = image.thumbnail(96, 96).to_luma8();
    let (w, h) = image.dimensions();
    let mut unrepresented = 0;
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel[0] >= 155 {
            continue;
        }
        let px = (x as f32 + 0.5) * width / w as f32;
        let py = (y as f32 + 0.5) * height / h as f32;
        if covered
            .iter()
            .any(|&[l, t, r, b]| px >= l && px <= r && py >= t && py <= b)
        {
            continue;
        }
        if !lines.iter().any(|line| {
            let [x0, y0, x1, y1] = line.bounds;
            let pad = (y1 - y0) * 0.35;
            px >= x0 - pad && px <= x1 + pad && py >= y0 - pad && py <= y1 + pad
        }) {
            unrepresented += 1;
        }
    }
    unrepresented > w * h / 20
}

pub(super) fn preview_jpeg(image: &DynamicImage) -> Option<String> {
    bounded_jpeg(image, 640)
}

pub(super) fn full_page_jpeg(image: &DynamicImage) -> Option<String> {
    bounded_jpeg(image, 1280).or_else(|| preview_jpeg(image))
}

fn bounded_jpeg(image: &DynamicImage, max_side: u32) -> Option<String> {
    let crop = if image.width().max(image.height()) > max_side {
        image.thumbnail(max_side, max_side).into_rgb8()
    } else {
        image.to_rgb8()
    };
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80)
        .encode_image(&crop)
        .ok()?;
    let encoded = STANDARD.encode(jpeg);
    (encoded.len() <= 250_000).then_some(encoded)
}

/// Reference lists need a page-length gutter, even when individual rows are
/// sparse or a running heading intrudes into that gutter.
fn order_reference_columns<'a>(
    lines: &[&'a Line],
    unit: f32,
    rtl: bool,
    out: &mut Vec<&'a Line>,
) -> bool {
    let top = lines
        .iter()
        .map(|line| line.layout_bounds[1])
        .fold(f32::INFINITY, f32::min);
    let (mut header, body): (Vec<_>, Vec<_>) = lines
        .iter()
        .copied()
        .partition(|line| line.layout_bounds[1] <= top + unit * 0.65);
    let header_bottom = header
        .iter()
        .map(|line| line.layout_bounds[3])
        .fold(f32::NEG_INFINITY, f32::max);
    let body_top = body
        .iter()
        .map(|line| line.layout_bounds[1])
        .fold(f32::INFINITY, f32::min);
    let lines = if header.len() <= 3
        && header.iter().any(|line| !navigation_entry(&line.text))
        && body_top - header_bottom >= unit * 0.45
    {
        body.as_slice()
    } else {
        header.clear();
        lines
    };
    let left = lines
        .iter()
        .map(|line| line.layout_bounds[0])
        .fold(f32::INFINITY, f32::min);
    let right = lines
        .iter()
        .map(|line| line.layout_bounds[2])
        .fold(f32::NEG_INFINITY, f32::max);
    let middle = (left + right) * 0.5;
    let mut best = None;
    for step in -8_i32..=8 {
        let cut = middle + step as f32 * unit * 0.25;
        let (left, right): (Vec<_>, Vec<_>) = lines
            .iter()
            .copied()
            .partition(|line| line.layout_bounds[0] < cut);
        let crossings = left
            .iter()
            .filter(|line| line.layout_bounds[2] > cut)
            .count();
        let enough_lines = left.len() >= 5 && right.len() >= 5;
        let clear_gutter = crossings <= lines.len() / 16;
        // Prefer fewer split lines, then the cut closest to the page center.
        let score = (crossings, step.abs());
        let better_cut = best
            .as_ref()
            .is_none_or(|(previous, _, _)| score < *previous);
        if enough_lines && clear_gutter && better_cut && overlapping_columns(&left, &right, unit) {
            best = Some((score, left, right));
        }
    }
    let Some((_, mut left, mut right)) = best else {
        return false;
    };
    order_rows(&mut header, rtl, 0.5);
    out.extend(header);
    order_rows(&mut left, rtl, 0.5);
    order_rows(&mut right, rtl, 0.5);
    if rtl {
        out.extend(right);
        out.extend(left);
    } else {
        out.extend(left);
        out.extend(right);
    }
    true
}

// Bound recursion for adversarial sequences of single-line whitespace cuts.
fn order_columns<'a>(
    lines: &mut [&'a Line],
    unit: f32,
    rtl: bool,
    depth: u8,
    out: &mut Vec<&'a Line>,
) {
    if lines.len() < 2 || depth >= 16 {
        out.extend_from_slice(lines);
        return;
    }
    let mut best = (0.0_f32, 1, 0.0);
    for axis in [1, 0] {
        lines.sort_by(|a, b| a.layout_bounds[axis].total_cmp(&b.layout_bounds[axis]));
        let mut end = lines[0].layout_bounds[axis + 2];
        for (index, line) in lines[1..].iter().enumerate() {
            let start = line.layout_bounds[axis];
            let gap = start - end;
            let minimum = if axis == 0 { 1.25 * unit } else { 0.6 * unit };
            // Separate distant furniture first, then favor a consistent
            // gutter over paragraph spacing. Peel off a spanning title band.
            let score = if axis == 1 && gap >= 4.0 * unit {
                gap + 8.0 * unit
            } else if axis == 0 {
                gap.min(4.0 * unit) + 4.0 * unit
            } else if index == 0 && gap >= 1.2 * unit {
                gap + 2.0 * unit
            } else {
                gap
            };
            if gap >= minimum
                && score > best.0
                && (axis == 1
                    || overlapping_columns(&lines[..index + 1], &lines[index + 1..], unit))
            {
                best = (score, axis, (start + end) * 0.5);
            }
            end = end.max(line.layout_bounds[axis + 2]);
        }
    }
    if best.0 == 0.0 {
        order_rows(lines, rtl, 0.5);
        out.extend_from_slice(lines);
    } else {
        let (_, axis, position) = best;
        lines.sort_by(|a, b| a.layout_bounds[axis].total_cmp(&b.layout_bounds[axis]));
        let split = lines.partition_point(|line| line.layout_bounds[axis] < position);
        let (first, second) = lines.split_at_mut(split);
        let (first, second) = if axis == 0 && rtl {
            (second, first)
        } else {
            (first, second)
        };
        order_columns(first, unit, rtl, depth + 1, out);
        order_columns(second, unit, rtl, depth + 1, out);
    }
}

fn overlapping_columns(left: &[&Line], right: &[&Line], unit: f32) -> bool {
    let extent = |column: &[&Line]| {
        column.iter().map(|line| line.layout_bounds).fold(
            (f32::INFINITY, f32::NEG_INFINITY),
            |(top, bottom), bounds| (top.min(bounds[1]), bottom.max(bounds[3])),
        )
    };
    if left.len() < 2 || right.len() < 2 {
        return false;
    }
    let (top_left, bottom_left) = extent(left);
    let (top_right, bottom_right) = extent(right);
    bottom_left.min(bottom_right) - top_left.max(top_right) >= 2.0 * unit
}

fn order_rows(lines: &mut [&Line], rtl: bool, overlap: f32) {
    lines.sort_by(|a, b| midpoint(a).total_cmp(&midpoint(b)));
    let mut start = 0;
    while start < lines.len() {
        let end = start
            + 1
            + lines[start + 1..]
                .iter()
                .take_while(|line| same_row(lines[start], line, overlap))
                .count();
        sort_inline(&mut lines[start..end], rtl);
        start = end;
    }
}

fn sort_inline(lines: &mut [&Line], rtl: bool) {
    if rtl {
        lines.sort_by(|a, b| b.layout_bounds[2].total_cmp(&a.layout_bounds[2]));
    } else {
        lines.sort_by(|a, b| a.layout_bounds[0].total_cmp(&b.layout_bounds[0]));
    }
}

fn horizontal_overlap(a: &Line, b: &Line) -> f32 {
    a.layout_bounds[2].min(b.layout_bounds[2]) - a.layout_bounds[0].max(b.layout_bounds[0])
}

fn same_row(a: &Line, b: &Line, overlap: f32) -> bool {
    if horizontal_overlap(a, b) > 0.0 {
        return false;
    }
    let a = a.layout_bounds;
    let b = b.layout_bounds;
    a[3].min(b[3]) - a[1].max(b[1]) >= (a[3] - a[1]).min(b[3] - b[1]) * overlap
}

fn height(line: &Line) -> f32 {
    line.layout_bounds[3] - line.layout_bounds[1]
}

fn midpoint(line: &Line) -> f32 {
    (line.layout_bounds[1] + line.layout_bounds[3]) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, bounds: [f32; 4]) -> Line {
        Line {
            text: text.into(),
            bounds,
            layout_bounds: bounds,
            source: "ocr",
            styles: Vec::new(),
            number_confirmed: true,
            low_contrast: false,
        }
    }

    #[test]
    fn ornaments_separate_lists_without_consuming_real_bullets() {
        for ornament in ["* * *", "***", "⁂"] {
            let lines = [
                line("* First", [10., 10., 55., 20.]),
                line(ornament, [30., 25., 60., 35.]),
                line("• Second", [10., 40., 65., 50.]),
            ];
            let (_, blocks, _) = analyze(&lines, false, None);
            assert!(
                matches!(blocks.as_slice(), [ReadingBlock::List(first), ReadingBlock::SectionBreak, ReadingBlock::List(second)]
                if first == &["First"] && second == &["Second"]),
                "{blocks:?}"
            );
        }
    }

    #[test]
    fn overlapping_layers_share_a_crop_but_repeated_art_keeps_its_position() {
        let regions = [
            [0., 0., 100., 100.],
            [2., 1., 100., 100.],
            [20., 20., 40., 40.],
            [20., 20., 40., 40.],
            [110., 20., 40., 40.],
        ];
        assert_eq!(
            image_crops(&regions),
            [[0., 0., 102., 101.], [110., 20., 150., 60.]]
        );
    }

    #[test]
    fn recovered_arabic_body_text_does_not_become_a_heading() {
        let mut recovered = line("نص عربي في صفحة ملونة", [20., 20., 110., 36.]);
        assert_eq!(heading(&recovered, 10.0, &[], None), Some(false));
        recovered.low_contrast = true;
        assert_eq!(heading(&recovered, 10.0, &[], None), None);
        let sentence = line("هل هذه جملة؟", [20., 20., 110., 36.]);
        assert_eq!(heading(&sentence, 10.0, &[], None), None);
    }

    #[test]
    fn contents_pairs_numbers_and_joins_indented_wrapped_titles() {
        let lines = [
            line("Contents", [100., 10., 160., 20.]),
            line("Introduction", [20., 40., 100., 50.]),
            line("1", [240., 40., 250., 50.]),
            line("A long chapter", [20., 60., 140., 70.]),
            line("title", [35., 72., 60., 82.]),
            line("5", [240., 72., 250., 82.]),
            line("Conclusion", [20., 90., 100., 100.]),
            line("12", [240., 90., 250., 100.]),
        ];
        let (order, blocks, _) = analyze(&lines, false, None);
        assert_eq!(order.len(), lines.len());
        assert!(blocks.contains(&ReadingBlock::Contents(vec![
            ("Introduction".into(), ContentsPage::Number(1)),
            ("A long chapter title".into(), ContentsPage::Number(5)),
            ("Conclusion".into(), ContentsPage::Number(12)),
        ])));
    }

    #[test]
    fn arabic_contents_pairs_wrapped_titles_with_left_column_destinations() {
        let lines = [
            line("مقدمة في تاريخ العلوم", [70., 10., 220., 20.]),
            line("الحديثة", [145., 30., 220., 40.]),
            line("١٢", [10., 30., 30., 40.]),
            line("دراسة في الطبيعة", [70., 60., 220., 70.]),
            line("۱۸", [10., 60., 30., 70.]),
            line("أساليب البحث العلمي", [70., 90., 220., 100.]),
            line("والتجارب", [150., 110., 220., 120.]),
            line("YV", [10., 110., 30., 120.]),
            line("النتائج النهائية للدراسة", [70., 140., 220., 150.]),
            line("٣٢", [10., 140., 30., 150.]),
            line("مراجع الدراسة العلمية", [70., 170., 220., 180.]),
            line("٤٠", [10., 170., 30., 180.]),
        ];
        let (ordered, blocks, _) = analyze(&lines, false, None);
        assert_eq!(ordered.len(), lines.len());
        let entries: Vec<_> = blocks
            .iter()
            .filter_map(|block| {
                if let ReadingBlock::Contents(entries) = block {
                    Some(entries)
                } else {
                    None
                }
            })
            .flatten()
            .collect();
        assert_eq!(entries.len(), 5);
        assert_eq!(
            entries[0],
            &(
                "مقدمة في تاريخ العلوم الحديثة".into(),
                ContentsPage::Number(12)
            )
        );
        assert_eq!(entries[1].1, ContentsPage::Number(18));
        assert_eq!(
            entries[2],
            &(
                "أساليب البحث العلمي والتجارب".into(),
                ContentsPage::Uncertain("YV".into())
            )
        );
        assert_eq!(entries[4].1, ContentsPage::Number(40));
    }

    #[test]
    fn wide_grids_require_repeated_numeric_rows_and_respect_direction() {
        for (width, dense, expected) in [
            (9, true, true),
            (16, true, true),
            (17, true, false),
            (12, false, false),
        ] {
            let mut lines = vec![];
            for j in 0..4 {
                for i in 0..width {
                    let x = i as f32 * 40.;
                    let y = j as f32 * 16.;
                    let label = if i == width - 1 {
                        "عدن"
                    } else if i == 0 || dense {
                        "١٢٫٤"
                    } else {
                        "نص"
                    };
                    lines.push(line(label, [x, y, x + 20., y + 10.]));
                }
            }
            let (_, blocks, _) = analyze(&lines, false, None);
            assert_eq!(
                matches!(blocks.as_slice(), [ReadingBlock::Table{rows,..}]
                if rows[0].len()==width && rows[0][0].as_deref()==Some("عدن")),
                expected
            );
        }
    }

    #[test]
    fn wide_table_stops_before_a_numbered_footer() {
        let mut lines = vec![];
        for i in 0..27 {
            let x = (i % 9) as f32 * 40.;
            let y = (i / 9) as f32 * 14.;
            lines.push(line("17", [x, y, x + 15., y + 10.]));
        }
        lines.push(line("Report", [0., 42., 15., 52.]));
        lines.push(line("151", [40., 42., 55., 52.]));
        let (_, blocks, _) = analyze(&lines, false, None);
        assert!(matches!(&blocks[0], ReadingBlock::Table{rows,..} if rows.len()==3));
        assert!(blocks.len() > 1);
    }

    #[test]
    fn chart_ticks_keep_their_labels_without_table_semantics() {
        let mut lines = Vec::new();
        for (i, tick) in ["١٠", "٨", "٦", "٤", "٢"].iter().enumerate() {
            let y = i as f32 * 15.;
            lines.push(line(tick, [10., y, 20., y + 10.]));
            if i == 1 {
                lines.push(line("س", [100., y, 110., y + 10.]));
            }
            lines.push(line(&(75 - i * 5).to_string(), [200., y, 210., y + 10.]));
        }
        let (ordered, blocks, _) = analyze(&lines, false, None);
        assert_eq!(ordered.len(), lines.len());
        assert!(
            matches!(blocks.as_slice(), [ReadingBlock::Paragraph(labels)]
            if labels.len() == 5 && labels[1].contains("س") && labels[1].contains("٨")),
            "{blocks:?}"
        );
        lines.last_mut().unwrap().text = "51".into();
        assert!(matches!(
            analyze(&lines, false, None).1.as_slice(),
            [ReadingBlock::Table { .. }]
        ));
    }

    #[test]
    fn table_order_is_local_to_the_grid() {
        for (rtl, intro, label) in [
            (
                true,
                "The following table compares stations along the coast.",
                "عدن",
            ),
            (
                false,
                "يقارن الجدول التالي بين المحطات المختلفة على طول الساحل",
                "Aden",
            ),
        ] {
            for width in [2, 9] {
                let mut lines = vec![line(intro, [0., 0., 350., 10.])];
                for row in 0..4 {
                    let y = 100. + row as f32 * 15.;
                    for col in 0..width {
                        let x = col as f32 * 45.;
                        let text = if col == (if rtl { width - 1 } else { 0 }) {
                            label
                        } else {
                            "١٢"
                        };
                        lines.push(line(text, [x, y, x + 20., y + 10.]));
                    }
                }
                let (ordered, layout, _) = analyze(&lines, false, None);
                assert_eq!(ordered[1].text, label);
                assert!(
                    matches!(layout.last(), Some(ReadingBlock::Table {rows, rtl: Some(direction), ..})
                    if *direction == rtl && rows.len()==4 && rows[0][0].as_deref()==Some(label))
                );
            }
        }
    }

    #[test]
    fn arabic_numeric_table_is_not_a_contents_page() {
        let mut lines = Vec::new();
        for (i, text) in [
            "كمية الماء اليوم",
            "كمية الماء أمس",
            "كمية الماء غدا",
            "عدد السكان اليوم",
            "عدد السكان أمس",
        ]
        .into_iter()
        .enumerate()
        {
            let y = i as f32 * 15.;
            lines.push(line(text, [70., y, 200., y + 10.]));
            lines.push(line("١٢", [10., y, 30., y + 10.]));
        }
        let (_, blocks, _) = analyze(&lines, false, None);
        assert!(blocks
            .iter()
            .any(|block| matches!(block, ReadingBlock::Table { .. })));
        assert!(!blocks
            .iter()
            .any(|block| matches!(block, ReadingBlock::Contents(_))));
    }

    #[test]
    fn spanning_headings_separate_successive_two_column_sections() {
        let mut lines = Vec::new();
        for (band, top) in [(0, 0.), (1, 110.)] {
            lines.push(line(
                &format!("Section {band}"),
                [10., top, 190., top + 10.],
            ));
            for row in 0..3 {
                let y = top + 30. + 14. * row as f32;
                lines.push(line(&format!("Left {band}: {row}"), [10., y, 85., y + 10.]));
                lines.push(line(
                    &format!("Right {band}: {row}"),
                    [115., y, 190., y + 10.],
                ));
            }
        }
        let mut input: Vec<_> = lines.iter().rev().collect();
        let mut ordered = Vec::new();
        order_columns(&mut input, 10., false, 0, &mut ordered);
        let expected: Vec<_> = (0..2)
            .flat_map(|band| {
                std::iter::once(format!("Section {band}"))
                    .chain((0..3).map(move |row| format!("Left {band}: {row}")))
                    .chain((0..3).map(move |row| format!("Right {band}: {row}")))
            })
            .collect();
        assert_eq!(
            ordered.iter().map(|line| &line.text).collect::<Vec<_>>(),
            expected.iter().collect::<Vec<_>>()
        );
    }

    #[test]
    fn hanging_rows_stay_with_their_index_entry() {
        for rtl in [false, true] {
            let mut lines = Vec::new();
            for (row, text) in [
                "Author, 11",
                "later works, 23",
                "Bridge, 29",
                "Cedar, 36",
                "Delta, 44",
            ]
            .iter()
            .enumerate()
            {
                let y = 20. + row as f32 * 14.;
                let indent = if row == 1 { 15. } else { 0. };
                let bounds = if rtl {
                    [10., y, 190. - indent, y + 10.]
                } else {
                    [10. + indent, y, 190., y + 10.]
                };
                lines.push(line(text, bounds));
            }
            let mut blocks = Vec::new();
            text_blocks(
                lines.iter().collect(),
                10.,
                rtl,
                None,
                &mut Vec::new(),
                &mut blocks,
                &mut Vec::new(),
            );
            assert_eq!(blocks.len(), 4, "{blocks:?}");
            assert!(matches!(&blocks[0],ReadingBlock::Paragraph(lines) if lines.len()==2));
        }
    }

    #[test]
    fn reference_columns_keep_the_left_column_before_the_right() {
        let mut lines = Vec::new();
        for (index, y) in [20., 35., 50., 130., 145., 160.].into_iter().enumerate() {
            lines.push(line(
                &format!("Left entry {}", index + 1),
                [20., y, 100., y + 10.],
            ));
            lines.push(line(
                &format!("Right entry {}", index + 7),
                [130., y, 210., y + 10.],
            ));
        }
        let (ordered, blocks, _) = analyze(&lines, false, None);
        assert!(ordered[..6]
            .iter()
            .all(|line| line.text.starts_with("Left")));
        assert!(ordered[6..]
            .iter()
            .all(|line| line.text.starts_with("Right")));
        assert_eq!(blocks.len(), 12);
    }

    #[test]
    fn separates_native_notes_from_the_preceding_paragraph() {
        use crate::document_uploads::pdf::TextStyleRun;
        let mut body = line("A reference7", [10., 50., 80., 60.]);
        body.styles.push(TextStyleRun {
            start: 11,
            end: 12,
            flags: STYLE_SUPERSCRIPT,
        });
        let continuation = line("More body.", [10., 65., 80., 75.]);
        let mut note = line("7 The note.", [10., 82., 80., 90.]);
        note.styles.push(TextStyleRun {
            start: 0,
            end: 1,
            flags: STYLE_SUPERSCRIPT,
        });
        let mut second = line("8 Another note.", [10., 92., 80., 100.]);
        second.styles.push(TextStyleRun {
            start: 0,
            end: 1,
            flags: STYLE_SUPERSCRIPT,
        });
        let image = DynamicImage::new_rgb8(100, 100);
        let (_, blocks, _) = analyze(
            &[body, continuation, note, second],
            false,
            Some((&image, 100., 100.)),
        );
        assert!(blocks
            .iter()
            .any(|block| matches!(block, ReadingBlock::Footnote { number: 7, .. })));
        assert!(blocks
            .iter()
            .any(|block| matches!(block, ReadingBlock::Footnote { number: 8, .. })));
    }

    #[test]
    fn adjacent_numbered_outline_entries_stay_separate() {
        let lines = [
            line("TITLE OF THE", [40., 10., 160., 20.]),
            line("DOCUMENT", [55., 24., 145., 34.]),
            line("I. FIRST SECTION", [20., 60., 130., 70.]),
            line("II. SECOND SECTION", [20., 74., 140., 84.]),
            line("III. THIRD SECTION", [20., 88., 140., 98.]),
        ];
        let (_, blocks, _) = analyze(&lines, false, None);
        let headings: Vec<_> = blocks
            .iter()
            .filter_map(|block| match block {
                ReadingBlock::Heading { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            headings,
            [
                "TITLE OF THE DOCUMENT",
                "I. FIRST SECTION",
                "II. SECOND SECTION",
                "III. THIRD SECTION"
            ]
        );
    }

    #[test]
    fn splits_catalog_entries_and_keeps_a_small_native_image() {
        let lines = [
            line("Book 1 First Title", [10., 10., 90., 20.]),
            line("Author One", [10., 22., 80., 32.]),
            line("Book 2 Second Title", [10., 34., 90., 44.]),
            line("Author Two", [10., 46., 80., 56.]),
            line("Book 3 Third Title", [10., 58., 90., 68.]),
            line("Author Three", [10., 70., 80., 80.]),
        ];
        let (_, mut blocks, _) = analyze(&lines, false, None);
        assert_eq!(blocks.len(), 3);
        assert!(blocks
            .iter()
            .all(|block| matches!(block, ReadingBlock::Paragraph(lines) if lines.len() == 2)));
        let image = DynamicImage::new_rgb8(100, 100);
        assert!(insert_native_images(
            &mut blocks,
            &lines,
            &image,
            100.,
            100.,
            &[[5., 85., 10., 10.]],
            &mut Vec::new()
        ));
        let Some(ReadingBlock::Figure {
            caption,
            jpeg,
            page_width_percent: Some(10),
        }) = blocks.last()
        else {
            panic!("expected a figure at one tenth of the PDF page width");
        };
        assert!(caption.is_empty());
        let decoded = image::load_from_memory(&STANDARD.decode(jpeg).unwrap()).unwrap();
        assert_eq!(decoded.dimensions(), (10, 10));
    }

    #[test]
    fn skips_text_masks_without_losing_a_neighboring_icon() {
        let mut body = line(
            "هذا نص عربي طويل لاختبار الصور داخل السطر وخارجه",
            [10., 10., 90., 20.],
        );
        body.source = "text";
        let mut blocks = vec![ReadingBlock::Paragraph(vec![body.text.clone()])];
        let mut covered = vec![];
        assert!(insert_native_images(
            &mut blocks,
            &[body, line("٣٢", [42., 90., 56., 99.])],
            &DynamicImage::new_rgb8(100, 100),
            100.,
            100.,
            &[
                [76., 10., 10., 10.],
                [42., 90., 14., 9.],
                [76., 40., 10., 10.]
            ],
            &mut covered
        ));
        assert_eq!(covered, [[76., 40., 86., 50.]]);
        assert_eq!(blocks.len(), 2);
    }

    #[test]
    fn keeps_independent_images_beside_a_captioned_figure() {
        let raster = DynamicImage::new_rgb8(100, 100);
        let mut covered = vec![[0., 0., 40., 40.]];
        let mut blocks =
            vec![cropped_figure("Figure 1".into(), &raster.crop_imm(0, 0, 40, 40), 100).unwrap()];
        assert!(insert_native_images(
            &mut blocks,
            &[],
            &raster,
            100.,
            100.,
            &[[0., 0., 40., 40.], [60., 60., 20., 20.]],
            &mut covered
        ));
        assert_eq!(blocks.len(), 2);
        assert_eq!(covered[1], [60., 60., 80., 80.]);
        assert!(has_unrepresented_art(&raster, &[], 100., 100., &covered));
        assert!(!has_unrepresented_art(
            &raster,
            &[],
            100.,
            100.,
            &[[0., 0., 100., 100.]]
        ));
    }

    #[test]
    fn a_dark_illustration_outside_text_boxes_is_detected() {
        let raster = DynamicImage::new_luma8(100, 100);
        let lines = [line("A caption", [10., 80., 90., 90.])];
        assert!(has_unrepresented_art(&raster, &lines, 100., 100., &[]));
        assert!(preview_jpeg(&raster).unwrap().starts_with("/9j/"));
    }
}
