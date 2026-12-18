// SPDX-License-Identifier: Apache-2.0
//! Reading order uses whitespace cuts in the upright page. Tables require
//! repeated cell alignment and numeric rows before they receive table semantics.

use super::page::Line;
use crate::document_uploads::pdf::ReadingBlock;
use base64::{engine::general_purpose::STANDARD, Engine};
use icu_properties::{props::BidiClass, CodePointMapData};
use image::{DynamicImage, GenericImageView};

pub(super) fn analyze<'a>(
    lines: &'a [Line],
    deskewed: bool,
    raster: Option<(&DynamicImage, f32, f32)>,
) -> (Vec<&'a Line>, Vec<ReadingBlock>) {
    let mut sizes: Vec<_> = lines.iter().map(height).collect();
    sizes.sort_by(f32::total_cmp);
    let Some(&unit) = sizes.get(sizes.len() / 2) else {
        return (Vec::new(), Vec::new());
    };
    let unit = unit.max(1.0);
    let rtl = right_to_left(lines);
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

    let mut result = Vec::new();
    let mut pending = Vec::new();
    let mut ordered = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < rows.len() {
        if let Some((count, table)) = table_at(&rows[index..], unit, rtl) {
            text_blocks(
                std::mem::take(&mut pending),
                unit,
                rtl,
                raster,
                &mut ordered,
                &mut result,
            );
            ordered.extend(rows[index..index + count].iter().flatten().copied());
            result.push(table);
            index += count;
        } else {
            pending.extend(rows[index].iter().copied());
            index += 1;
        }
    }
    text_blocks(pending, unit, rtl, raster, &mut ordered, &mut result);
    mark_footnotes(&mut result);
    (ordered, result)
}

fn mark_footnotes(blocks: &mut [ReadingBlock]) {
    let mut earlier = Vec::new();
    let mut assigned = std::collections::HashSet::new();
    for block in blocks {
        let ReadingBlock::Paragraph(lines) = block else {
            continue;
        };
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
    raster: Option<(&DynamicImage, f32, f32)>,
    reading_order: &mut Vec<&'a Line>,
    blocks: &mut Vec<ReadingBlock>,
) {
    let mut ordered = Vec::new();
    order_columns(&mut lines, unit, rtl, 0, &mut ordered);
    reading_order.extend(ordered.iter().copied());
    let mut paragraph = Vec::new();
    let mut items = Vec::new();
    let mut previous: Option<&Line> = None;
    for (index, &line) in ordered.iter().enumerate() {
        if let Some(item) = bullet(&line.text) {
            flush_paragraph(&mut paragraph, blocks);
            items.push(item.to_owned());
            previous = None;
            continue;
        }
        if !items.is_empty() {
            blocks.push(ReadingBlock::List(std::mem::take(&mut items)));
        }
        let above = &ordered[..index];
        if let Some(jpeg) = figure(line, above, unit, raster) {
            flush_paragraph(&mut paragraph, blocks);
            blocks.push(ReadingBlock::Figure {
                caption: line.text.clone(),
                jpeg,
            });
            previous = None;
        } else if let Some(secondary) = heading(line, unit, above, ordered.get(index + 1).copied())
        {
            flush_paragraph(&mut paragraph, blocks);
            blocks.push(ReadingBlock::Heading {
                text: line.text.clone(),
                secondary,
            });
            previous = None;
        } else {
            if previous.is_some_and(|old| {
                let a = old.layout_bounds;
                let b = line.layout_bounds;
                let overlap = a[2].min(b[2]) - a[0].max(b[0]);
                !same_row(old, line, 0.5)
                    && (b[1] - a[3] > 0.95 * unit || overlap <= 0.0 || b[1] < a[1])
            }) {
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

fn bullet(text: &str) -> Option<&str> {
    let text = text.strip_prefix(['•', '◦', '▪', '‣'])?.trim_start();
    (!text.is_empty()).then_some(text)
}

fn heading(line: &Line, unit: f32, above: &[&Line], below: Option<&Line>) -> Option<bool> {
    if line.text.split_whitespace().count() > 10
        || line.text.starts_with(char::is_lowercase)
        || line.text.ends_with(['.', ';', '?', '!'])
        || !line.text.chars().any(char::is_alphabetic)
    {
        return None;
    }
    let letters = line.text.chars().filter(|c| c.is_alphabetic());
    if height(line) >= 1.25 * unit
        || (letters.clone().count() >= 8 && letters.clone().all(|c| c.is_uppercase()))
    {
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
    (height(line) >= 1.08 * unit && gap_above >= 1.1 * unit && gap_below >= unit).then_some(true)
}

fn figure(
    caption: &Line,
    above: &[&Line],
    unit: f32,
    raster: Option<(&DynamicImage, f32, f32)>,
) -> Option<String> {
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
    let crop = image
        .crop_imm(left, top, right - left, bottom - top)
        .thumbnail(640, 480)
        .to_rgb8();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80)
        .encode_image(&crop)
        .ok()?;
    let encoded = STANDARD.encode(jpeg);
    (encoded.len() <= 250_000).then_some(encoded)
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
