// SPDX-License-Identifier: Apache-2.0
//! Reading order uses whitespace cuts in the upright page. Tables require
//! repeated cell alignment and numeric rows before they receive table semantics.

use super::page::Line;
use crate::document_export::pdf::ReadingBlock;
use icu_properties::{props::BidiClass, CodePointMapData};

pub(super) fn blocks(lines: &[Line]) -> Vec<ReadingBlock<'_>> {
    let mut sizes: Vec<_> = lines.iter().map(height).collect();
    sizes.sort_by(f32::total_cmp);
    let Some(&unit) = sizes.get(sizes.len() / 2) else {
        return Vec::new();
    };
    let unit = unit.max(1.0);
    let rtl = right_to_left(lines);
    let mut ordered: Vec<_> = lines.iter().collect();
    order_rows(&mut ordered, rtl);
    let mut rows: Vec<Vec<&Line>> = Vec::new();
    for line in ordered {
        if let Some(row) = rows.last_mut().filter(|row| same_row(row[0], line)) {
            row.push(line);
        } else {
            rows.push(vec![line]);
        }
    }

    let mut result = Vec::new();
    let mut pending = Vec::new();
    let mut index = 0;
    while index < rows.len() {
        if let Some((count, table)) = table_at(&rows[index..], unit, rtl) {
            text_blocks(std::mem::take(&mut pending), unit, rtl, &mut result);
            result.push(table);
            index += count;
        } else {
            pending.extend(rows[index].iter().copied());
            index += 1;
        }
    }
    text_blocks(pending, unit, rtl, &mut result);
    mark_footnotes(&mut result);
    result
}

fn mark_footnotes(blocks: &mut [ReadingBlock<'_>]) {
    let mut earlier = Vec::new();
    let mut assigned = std::collections::HashSet::new();
    for block in blocks {
        let ReadingBlock::Paragraph(lines) = block else {
            continue;
        };
        if let [text] = lines.as_slice() {
            let text = *text;
            if let Some((label, rest)) = text
                .strip_prefix('[')
                .and_then(|value| value.split_once(']'))
            {
                if (1..=3).contains(&label.len())
                    && label.bytes().all(|c| c.is_ascii_digit())
                    && rest.starts_with(char::is_whitespace)
                    && earlier
                        .iter()
                        .any(|line: &&str| line.contains(&format!("[{label}]")))
                {
                    let number = label.parse().expect("at most three ASCII digits");
                    if assigned.insert(number) {
                        *block = ReadingBlock::Footnote { number, text };
                        continue;
                    }
                }
            }
        }
        earlier.extend(lines.iter().copied());
    }
}

fn table_at<'a>(rows: &[Vec<&'a Line>], unit: f32, rtl: bool) -> Option<(usize, ReadingBlock<'a>)> {
    let mut length = 0;
    for row in rows {
        if row.len() < 2
            || row.len() > 8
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
    let mut columns = template.clone();
    sort_inline(&mut columns, rtl);
    if columns.windows(2).any(|pair| {
        let left = pair[0].layout_bounds;
        let right = pair[1].layout_bounds;
        (right[0] - left[2]).max(left[0] - right[2]) < unit
    }) {
        return None;
    }
    let mut mapped = Vec::new();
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
            if distance > 1.2 * unit || cells[index].replace(line.text.as_str()).is_some() {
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
        } else if numeric_rows == 0 {
            headers += 1;
        } else {
            return None;
        }
        mapped.push(cells);
    }
    (numeric_rows >= 2).then_some((
        length,
        ReadingBlock::Table {
            rows: mapped,
            headers,
        },
    ))
}

fn number_cell(text: &str) -> bool {
    text.chars().any(char::is_numeric)
        && text
            .chars()
            .all(|c| c.is_numeric() || c.is_whitespace() || ".,+-−%[]()٫٬:/".contains(c))
}

fn text_blocks<'a>(
    mut lines: Vec<&'a Line>,
    unit: f32,
    rtl: bool,
    blocks: &mut Vec<ReadingBlock<'a>>,
) {
    let mut ordered = Vec::new();
    order_columns(&mut lines, unit, rtl, 0, &mut ordered);
    let mut paragraph: Vec<&str> = Vec::new();
    let mut items = Vec::new();
    let mut previous: Option<&Line> = None;
    for line in ordered {
        if let Some(item) = bullet(&line.text) {
            flush_paragraph(&mut paragraph, blocks);
            items.push(item);
            previous = None;
            continue;
        }
        if !items.is_empty() {
            blocks.push(ReadingBlock::List(std::mem::take(&mut items)));
        }
        if heading(line, unit) {
            flush_paragraph(&mut paragraph, blocks);
            blocks.push(ReadingBlock::Heading(&line.text));
            previous = None;
        } else {
            if previous.is_some_and(|old| {
                let a = old.layout_bounds;
                let b = line.layout_bounds;
                let overlap = a[2].min(b[2]) - a[0].max(b[0]);
                !same_row(old, line) && (b[1] - a[3] > 0.95 * unit || overlap <= 0.0 || b[1] < a[1])
            }) {
                flush_paragraph(&mut paragraph, blocks);
            }
            paragraph.push(&line.text);
            previous = Some(line);
        }
    }
    if !items.is_empty() {
        blocks.push(ReadingBlock::List(items));
    }
    flush_paragraph(&mut paragraph, blocks);
}

fn flush_paragraph<'a>(paragraph: &mut Vec<&'a str>, blocks: &mut Vec<ReadingBlock<'a>>) {
    if !paragraph.is_empty() {
        blocks.push(ReadingBlock::Paragraph(std::mem::take(paragraph)));
    }
}

fn bullet(text: &str) -> Option<&str> {
    let text = text.strip_prefix(['•', '◦', '▪', '‣'])?.trim_start();
    (!text.is_empty()).then_some(text)
}

fn heading(line: &Line, unit: f32) -> bool {
    if line.text.split_whitespace().count() > 10 || line.text.ends_with(['.', ';', '?', '!']) {
        return false;
    }
    height(line) >= 1.25 * unit || {
        let mut letters = line.text.chars().filter(|c| c.is_alphabetic()).peekable();
        letters.clone().count() >= 8 && letters.all(|c| c.is_uppercase())
    }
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
        for line in &lines[1..] {
            let start = line.layout_bounds[axis];
            let gap = start - end;
            let minimum = if axis == 0 { 2.0 * unit } else { 0.6 * unit };
            if gap >= minimum && gap > best.0 {
                best = (gap, axis, (start + end) * 0.5);
            }
            end = end.max(line.layout_bounds[axis + 2]);
        }
    }
    if best.0 == 0.0 {
        order_rows(lines, rtl);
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

fn order_rows(lines: &mut [&Line], rtl: bool) {
    lines.sort_by(|a, b| midpoint(a).total_cmp(&midpoint(b)));
    let mut start = 0;
    while start < lines.len() {
        let end = start
            + 1
            + lines[start + 1..]
                .iter()
                .take_while(|line| same_row(lines[start], line))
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

fn same_row(a: &Line, b: &Line) -> bool {
    let a = a.layout_bounds;
    let b = b.layout_bounds;
    a[3].min(b[3]) - a[1].max(b[1]) >= (a[3] - a[1]).min(b[3] - b[1]) * 0.5
}

fn height(line: &Line) -> f32 {
    line.layout_bounds[3] - line.layout_bounds[1]
}

fn midpoint(line: &Line) -> f32 {
    (line.layout_bounds[1] + line.layout_bounds[3]) * 0.5
}

fn right_to_left(lines: &[Line]) -> bool {
    let bidi = CodePointMapData::<BidiClass>::new();
    let (left, right) = lines
        .iter()
        .flat_map(|line| line.text.chars())
        .filter(|c| c.is_alphabetic())
        .fold((0, 0), |(left, right), c| match bidi.get(c) {
            BidiClass::RightToLeft | BidiClass::ArabicLetter => (left, right + 1),
            _ => (left + 1, right),
        });
    right > left
}
