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

    if let Some((ordered, contents)) = contents_page(&rows, unit) {
        return (ordered, contents);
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

/// Pair separately detected page numbers with titles on their original rows.
fn contents_page<'a>(
    rows: &[Vec<&'a Line>],
    unit: f32,
) -> Option<(Vec<&'a Line>, Vec<ReadingBlock>)> {
    let heading = rows.iter().position(|row| {
        row.len() == 1
            && matches!(
                row[0].text.trim().to_lowercase().as_str(),
                "contents"
                    | "table of contents"
                    | "sommaire"
                    | "table des matières"
                    | "contenido"
                    | "índice de contenidos"
                    | "inhaltsverzeichnis"
            )
    })?;
    let row_text = |row: &[&Line]| {
        row.iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let entry = |text: &str| {
        let (label, number) = text.trim().rsplit_once(char::is_whitespace)?;
        let number = number.parse::<u32>().ok()?;
        let label = label.trim_end_matches(['.', ' ', '…']).trim();
        (!label.is_empty() && label.chars().any(char::is_alphabetic))
            .then(|| (label.to_owned(), number))
    };
    let mut blocks = Vec::new();
    let mut entries = Vec::new();
    let mut paired = 0;
    let mut index = 0;
    while index < rows.len() {
        let row = &rows[index];
        let mut text = row_text(row);
        let mut parsed = (index > heading).then(|| entry(&text)).flatten();
        if index > heading && parsed.is_none() && text.split_whitespace().count() > 1 {
            if let Some(next) = rows.get(index + 1) {
                let a = row[0].layout_bounds;
                let b = next[0].layout_bounds;
                if b[0] - a[0] >= unit * 0.4 && b[1] - a[3] <= unit {
                    if let Some((label, number)) = entry(&row_text(next)) {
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
                let indent = if rtl { a[2] - b[2] } else { b[0] - a[0] };
                let previous_ends = old.text.trim_end().ends_with(['.', '!', '?', '。', '؟']);
                !same_row(old, line, 0.5)
                    && (b[1] - a[3] > 0.95 * unit
                        || overlap <= 0.0
                        || b[1] < a[1]
                        || (indent > 0.8 * unit && previous_ends)
                        || (index_page
                            && navigation_entry(&old.text)
                            && line.text.starts_with(char::is_alphabetic))
                        || (indent < -0.8 * unit && (index_page || bibliography)))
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

fn navigation_entry(text: &str) -> bool {
    let Some((label, last)) = text.trim().rsplit_once(char::is_whitespace) else {
        return false;
    };
    label.split_whitespace().count() <= 9
        && label.chars().any(char::is_alphabetic)
        && last.chars().any(|c| c.is_ascii_digit())
        && last
            .chars()
            .all(|c| c.is_ascii_digit() || ",–-f.".contains(c))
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
    let crop = image.crop_imm(left, top, right - left, bottom - top);
    preview_jpeg(&crop)
}

/// Detect substantial dark regions outside all recognized line boxes.
pub(super) fn has_unrepresented_art(
    image: &DynamicImage,
    lines: &[Line],
    width: f32,
    height: f32,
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
    let crop = image.thumbnail(640, 640).to_rgb8();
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
        if left.len() >= 5
            && right.len() >= 5
            && crossings <= lines.len() / 16
            && overlapping_columns(&left, &right, unit)
            && best
                .as_ref()
                .is_none_or(|(score, _, _)| (crossings, step.abs()) < *score)
        {
            best = Some(((crossings, step.abs()), left, right));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, bounds: [f32; 4]) -> Line {
        Line {
            text: text.into(),
            bounds,
            layout_bounds: bounds,
            source: "ocr",
        }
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
        let (order, blocks) = analyze(&lines, false, None);
        assert_eq!(order.len(), lines.len());
        assert!(blocks.contains(&ReadingBlock::Contents(vec![
            ("Introduction".into(), 1),
            ("A long chapter title".into(), 5),
            ("Conclusion".into(), 12),
        ])));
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
        let (ordered, blocks) = analyze(&lines, false, None);
        assert!(ordered[..6]
            .iter()
            .all(|line| line.text.starts_with("Left")));
        assert!(ordered[6..]
            .iter()
            .all(|line| line.text.starts_with("Right")));
        assert_eq!(blocks.len(), 12);
    }

    #[test]
    fn a_dark_illustration_outside_text_boxes_is_detected() {
        let raster = DynamicImage::new_luma8(100, 100);
        let lines = [line("A caption", [10., 80., 90., 90.])];
        assert!(has_unrepresented_art(&raster, &lines, 100., 100.));
        assert!(preview_jpeg(&raster).unwrap().starts_with("/9j/"));
    }
}
