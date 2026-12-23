// SPDX-License-Identifier: Apache-2.0
//! Preserve PDF text runs and coordinates while preparing the raster for Myna.
//! A temporary merged line must never mask ink between the original runs.

use super::super::{predominantly_arabic, PageTextLayer};
use super::page::{Line, MAX_DETECTED_LINES};
use icu_properties::{props::BidiClass, CodePointMapData};
use image::GrayImage;

// Mask each painted text run before detection. A merged PDF.js line can span
// image text between its native runs, so its enclosing box is too broad.
pub(super) fn mask_native_runs(gray: &GrayImage, page: &PageTextLayer) -> GrayImage {
    let mut masked = gray.clone();
    let sx = gray.width() as f32 / page.width;
    let sy = gray.height() as f32 / page.height;
    let stride = gray.width() as usize;
    for block in &page.blocks {
        let [x, y, w, h] = block.bounds;
        if block.text.trim().is_empty() || w <= 0.0 || h <= 0.0 {
            continue;
        }
        // PDF.js font boxes can leave accents and descenders outside the
        // reported run; cover these without filling the gap between runs.
        let x0 = ((x - 0.12 * h) * sx)
            .floor()
            .clamp(0.0, gray.width() as f32) as usize;
        let x1 = ((x + w + 0.12 * h) * sx)
            .ceil()
            .clamp(0.0, gray.width() as f32) as usize;
        let y0 = ((y - 0.4 * h) * sy)
            .floor()
            .clamp(0.0, gray.height() as f32) as usize;
        let y1 = ((y + 1.45 * h) * sy)
            .ceil()
            .clamp(0.0, gray.height() as f32) as usize;
        for row in masked.chunks_exact_mut(stride).take(y1).skip(y0) {
            row[x0..x1].fill(255);
        }
    }
    masked
}

#[test]
fn preserves_pixels_between_painted_runs_on_the_same_line() {
    use crate::document_uploads::pdf::page_text::PageTextBlock;
    let mut native = PageTextLayer {
        schema_version: 1,
        page_index: 0,
        width: 10.0,
        height: 10.0,
        ocr: None,
        blocks: [0.0, 7.0]
            .into_iter()
            .enumerate()
            .map(|(index, x)| PageTextBlock {
                text: "Painted".into(),
                bounds: [x, 2.0, 3.0, 3.0],
                order: index as u32,
                confidence: None,
                styles: Vec::new(),
            })
            .collect(),
    };
    let original = GrayImage::from_pixel(20, 20, image::Luma([0]));
    let masked = mask_native_runs(&original, &native);
    assert_eq!(masked.get_pixel(0, 4).0, [255]);
    assert_eq!(masked.get_pixel(9, 4).0, [0]);
    assert_eq!(masked.get_pixel(18, 4).0, [255]);
    assert_eq!(masked.get_pixel(2, 2).0, [255]);
    assert_eq!(masked.get_pixel(2, 12).0, [255]);
    assert_eq!(masked.get_pixel(10, 2).0, [0]);
    assert_eq!(ordered_native_lines(&native).len(), 1);
    native.blocks[1].bounds[1] = 6.;
    assert_eq!(ordered_native_lines(&native).len(), 2);
}

/// A PDF can omit a discretionary hyphen from its text runs but still paint
/// it. Confirm the ink before masking it; never discard a script by name.
pub(super) fn recover_wrap_hyphens(
    original: &GrayImage,
    masked: &mut GrayImage,
    lines: &mut [Line],
    width: f32,
    height: f32,
) {
    let sx = original.width() as f32 / width;
    let sy = original.height() as f32 / height;
    for i in 1..lines.len() {
        let (previous, next) = lines.split_at_mut(i);
        let line = previous.last_mut().unwrap();
        let next = &next[0];
        let [l, t, r, b] = line.bounds;
        let h = b - t;
        let [left, top, _, bottom] = next.bounds;
        if h <= 0.
            || r - l < h * 8.
            || (left - l).abs() > h * 3.
            || !(0.65..=2.1).contains(&((top - t) / h))
            || !(0.6..=1.6).contains(&((bottom - top) / h))
            || !line.text.ends_with(char::is_lowercase)
            || !next.text.starts_with(char::is_lowercase)
            || predominantly_arabic(line.text.chars())
            || predominantly_arabic(next.text.chars())
        {
            continue;
        }
        let x = (r * sx).round() as u32;
        let y = (t * sy).max(0.).round() as u32;
        let size = (h * sy).round() as u32;
        if !(10..=96).contains(&size)
            || x.saturating_add(size) > original.width()
            || y.saturating_add(size) > original.height()
        {
            continue;
        }
        if let Some([x0, y0, x1, y1]) = printed_hyphen(original, x, y, size) {
            line.text.push('-');
            line.bounds[2] = x1 as f32 / sx;
            line.layout_bounds[2] = line.bounds[2];
            for row in y0..y1 {
                for col in x0..x1 {
                    masked.put_pixel(col, row, image::Luma([255]));
                }
            }
        }
    }
}

fn printed_hyphen(image: &GrayImage, x: u32, y: u32, size: u32) -> Option<[u32; 4]> {
    let (mut left, mut top, mut right, mut bottom) = (size, size, 0, 0);
    let mut ink = 0;
    for row in size / 4..size {
        for col in 0..size {
            if image.get_pixel(x + col, y + row)[0] < 145 {
                ink += 1;
                left = left.min(col);
                top = top.min(row);
                right = right.max(col + 1);
                bottom = bottom.max(row + 1);
            }
        }
    }
    if ink == 0 {
        return None;
    }
    let w = right - left;
    let h = bottom - top;
    let is_dash = left * 5 <= size
        && top * 2 >= size
        && bottom * 10 <= size * 9
        && w * 4 >= size
        && w * 5 <= size * 3
        && w * 5 >= h * 8
        && ink * 2 >= w * h;
    is_dash.then_some([
        x + left.saturating_sub(1),
        y + top - 1,
        x + right + 1,
        y + bottom + 1,
    ])
}

#[test]
fn recovers_only_printed_wrap_hyphens_between_aligned_native_lines() {
    let line = |text: &str, bounds| Line {
        text: text.into(),
        bounds,
        layout_bounds: bounds,
        source: "text",
        styles: vec![],
        number_confirmed: true,
        low_contrast: false,
    };
    for (first, second, left, mark_width, expected) in [
        ("inter", "national", 10., 8, true),
        ("inter", "national", 10., 0, false),
        ("inter", "national", 10., 3, false),
        ("inter-", "national", 10., 8, false),
        ("inter", "National", 10., 8, false),
        ("inter", "national", 110., 8, false),
        ("الكتاب a", "b الصفحة", 10., 8, false),
        ("שלום", "עולם", 10., 8, false),
    ] {
        let mut image = GrayImage::from_pixel(260, 100, image::Luma([255]));
        image.put_pixel(215, 12, image::Luma([0]));
        for x in 211..211 + mark_width {
            for y in 22..25 {
                image.put_pixel(x, y, image::Luma([0]));
            }
        }
        let mut masked = image.clone();
        let mut lines = [
            line(first, [10., 10., 210., 30.]),
            line(second, [left, 38., 220., 58.]),
        ];
        recover_wrap_hyphens(&image, &mut masked, &mut lines, 260., 100.);
        assert_eq!(masked.get_pixel(215, 12)[0], 0);
        if expected {
            assert_eq!(lines[0].text, "inter-");
            assert_eq!(masked.get_pixel(215, 23)[0], 255);
        } else {
            assert_eq!(lines[0].text, first);
            assert_eq!(masked, image);
        }
    }
}

pub(super) fn remove_contained_ltr_fragments(lines: Vec<Line>) -> Vec<Line> {
    let bidi = CodePointMapData::<BidiClass>::new();
    let rtl: Vec<_> = lines
        .iter()
        .map(|line| {
            line.text
                .chars()
                .filter(|&c| {
                    matches!(
                        bidi.get(c),
                        BidiClass::RightToLeft | BidiClass::ArabicLetter
                    )
                })
                .count()
        })
        .collect();
    let keep: Vec<_> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            if rtl[index] != 0
                || line.text.chars().count() > 8
                || line.text.chars().any(char::is_numeric)
            {
                return true;
            }
            let [x0, y0, x1, y1] = line.layout_bounds;
            !lines.iter().zip(&rtl).any(|(other, &letters)| {
                let [a, b, c, d] = other.layout_bounds;
                letters >= 4
                    && c - a >= 3.0 * (x1 - x0)
                    && a <= x0
                    && c >= x1
                    && d.min(y1) - b.max(y0) >= 0.8 * (y1 - y0)
            })
        })
        .collect();
    lines
        .into_iter()
        .zip(keep)
        .filter_map(|(line, keep)| keep.then_some(line))
        .collect()
}

#[test]
fn isolated_native_glyphs_keep_their_anchor_inside_the_page() {
    use crate::document_uploads::pdf::page_text::PageTextBlock;
    let page = PageTextLayer {
        schema_version: 1,
        page_index: 0,
        width: 100.,
        height: 100.,
        ocr: None,
        blocks: [[42., 10., 0., 12.], [100., 100., 0., 0.], [5., 2., 0.3, 4.]]
            .into_iter()
            .enumerate()
            .map(|(i, bounds)| PageTextBlock {
                text: "ي\n".into(),
                bounds,
                order: i as u32,
                confidence: None,
                styles: vec![],
            })
            .collect(),
    };
    let lines = ordered_native_lines(&page);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].bounds, [42., 10., 43., 22.]);
    assert_eq!(lines[1].bounds, [99., 99., 100., 100.]);
    assert_eq!(lines[2].bounds, [5., 2., 5.3, 6.]);
    assert!(lines
        .iter()
        .all(|line| line.text == "ي" && line.bounds == line.layout_bounds));
}

/// Older Myna versions stored wide grids in column order. Rebuild only
/// an entire upright grid when every saved line still has its own box.
/// Never replace corrections, mixed layouts or the persisted search layer.
pub(in crate::document_uploads::pdf) fn recover_saved_grid(page: &mut PageTextLayer) {
    use super::super::page_text::{PageOcr, ReadingBlock};
    let Some(PageOcr::Myna {
        text_rotation: 0,
        block_rotations,
        reading_layout: Some(layout),
        ..
    }) = &page.ocr
    else {
        return;
    };
    if !block_rotations.is_empty() || !(27..=MAX_DETECTED_LINES).contains(&page.blocks.len()) {
        return;
    }
    let skip = usize::from(matches!(
        layout.first(),
        Some(ReadingBlock::PagePreview { .. })
    ));
    let saved = &layout[skip..];
    if saved.len() != page.blocks.len()
        || !saved.iter().zip(&page.blocks).all(|(entry, block)| {
            let text = match entry {
                ReadingBlock::Heading { text, .. } => text,
                ReadingBlock::Paragraph(lines) if lines.len() == 1 => &lines[0],
                _ => return false,
            };
            text == block.text.trim() && block.text.ends_with('\n')
        })
    {
        return;
    }
    let lines = ordered_native_lines(page);
    let (_, mut rebuilt, _) = super::layout::analyze(&lines, false, None);
    if !matches!(rebuilt.as_slice(), [ReadingBlock::Table { rows, .. }] if rows[0].len() > 8
        && rows.iter().flatten().flatten().count() == page.blocks.len())
    {
        return;
    }
    if let Some(PageOcr::Myna {
        reading_layout: Some(layout),
        ..
    }) = &mut page.ocr
    {
        layout.truncate(skip);
        layout.append(&mut rebuilt);
    }
}

#[test]
fn saved_wide_grid_requires_unchanged_text_and_boxes() {
    use super::super::page_text::{PageOcr, PageTextBlock, ReadingBlock};
    let blocks: Vec<_> = (0..27)
        .map(|i| PageTextBlock {
            text: format!("{i}\n"),
            order: i,
            styles: vec![],
            confidence: None,
            bounds: [(i / 3) as f32 * 30., (i % 3) as f32 * 14., 12., 10.],
        })
        .collect();
    let layout = blocks
        .iter()
        .map(|b| ReadingBlock::Paragraph(vec![b.text.trim().into()]))
        .collect();
    let mut page = PageTextLayer {
        schema_version: 1,
        width: 300.,
        height: 60.,
        page_index: 0,
        blocks,
        ocr: Some(PageOcr::Myna {
            model_revision: "old".into(),
            text_rotation: 0,
            block_rotations: Vec::new(),
            layout_version: super::commands::LAYOUT_VERSION,
            needs_review: false,
            blank_page: false,
            reading_layout: Some(layout),
        }),
    };
    let mut changed = page.clone();
    changed.blocks[2].text = "edited\n".into();
    let snapshot = changed.clone();
    recover_saved_grid(&mut changed);
    assert_eq!(changed, snapshot);
    recover_saved_grid(&mut page);
    assert!(
        matches!(page.ocr,Some(PageOcr::Myna {reading_layout:Some(ref layout),..})
        if matches!(layout.as_slice(),[ReadingBlock::Table{rows,..}] if rows[0][1].as_deref()==Some("3")))
    );
}

#[test]
fn tight_native_decimals_retain_their_boxes_in_both_directions() {
    use super::super::page_text::{PageTextBlock, ReadingBlock};
    for rtl in [false, true] {
        let values = if rtl {
            ["عدن", "١٠٫٥٠", "۲", "٢١٫٠٠"]
        } else {
            ["City", "10.50", "2", "21.00"]
        };
        let mut page = PageTextLayer {
            schema_version: 1,
            page_index: 0,
            width: 200.,
            height: 100.,
            ocr: None,
            blocks: vec![],
        };
        for i in 0..3 {
            for (column, value) in values.iter().enumerate() {
                let x = if rtl {
                    120. - column as f32 * 35.
                } else {
                    5. + column as f32 * 35.
                };
                let y = 5. + i as f32 * 15.;
                let mut push = |text: String, left, width| {
                    page.blocks.push(PageTextBlock {
                        text,
                        order: page.blocks.len() as u32,
                        bounds: [left, y, width, 10.],
                        confidence: None,
                        styles: vec![],
                    })
                };
                let end = column == 0 || column == 3;
                push(
                    if end {
                        format!("{value}\n")
                    } else {
                        value.to_string()
                    },
                    x,
                    28.,
                );
                if !rtl && !end {
                    push(" ".into(), x + 28., 7.);
                }
            }
        }
        let lines = ordered_native_lines(&page);
        assert_eq!(lines.len(), 12);
        assert_eq!(lines[1].bounds[2] - lines[1].bounds[0], 28.);
        let (_, layout, _) = super::layout::analyze(&lines, false, None);
        let [ReadingBlock::Table { rows, .. }] = layout.as_slice() else {
            panic!("{layout:?}")
        };
        assert_eq!(rows[0], values.map(|v| Some(v.to_owned())));
        page.blocks.retain(|block| block.bounds[1] < 10.);
        assert_eq!(ordered_native_lines(&page).len(), 2);
    }
}

/// PDF.js sometimes emits a narrow space between cells, sometimes no
/// separator at all. Only break at repeated numeric columns on nearby
/// baselines. A single string, including a decimal, is never split.
fn numeric_cell_breaks(page: &PageTextLayer) -> Vec<bool> {
    use super::super::number_cell;
    let mut breaks = vec![false; page.blocks.len()];
    let mut rows: Vec<Vec<usize>> = vec![];
    for (i, block) in page.blocks.iter().enumerate() {
        let [_, y, w, h] = block.bounds;
        if w <= 0. || h <= 0. || !number_cell(&block.text) {
            continue;
        }
        if rows
            .last()
            .is_none_or(|row| (page.blocks[row[0]].bounds[1] - y).abs() > h * 0.4)
        {
            rows.push(Vec::new());
        }
        rows.last_mut().unwrap().push(i);
    }
    for pair in rows.windows(2) {
        let [_, y, _, h] = page.blocks[pair[0][0]].bounds;
        if (page.blocks[pair[1][0]].bounds[1] - y).abs() > 4. * h {
            continue;
        }
        // Bound the comparison even for a PDF painted one glyph at a time.
        if pair.iter().any(|row| !(3..=64).contains(&row.len())) {
            continue;
        }
        for (row, other) in [(&pair[0], &pair[1]), (&pair[1], &pair[0])] {
            for cells in row.windows(2) {
                let (a, b) = (cells[0], cells[1]);
                let prev = &page.blocks[a];
                if prev.text.ends_with('\n')
                    || page.blocks[a + 1..b]
                        .iter()
                        .any(|v| !v.text.trim().is_empty())
                {
                    continue;
                }
                let [x, _, w, _] = prev.bounds;
                let [u, _, v, _] = page.blocks[b].bounds;
                let gap = (u - x - w).max(x - u - v);
                if gap < h * 0.5 {
                    continue;
                }
                let aligned = other.iter().any(|&i| {
                    let [left, _, width, _] = page.blocks[i].bounds;
                    (left - u).abs().min((left + width - u - v).abs()) < 0.5 * h
                });
                if aligned {
                    breaks[a + 1] = true;
                }
            }
        }
    }
    breaks
}

/// PDF.js may emit one run per glyph. Preserve native run order and byte
/// offsets for styles. The OCR decoder's visual-order conversion is specific
/// to its model and would corrupt already logical native Arabic text.
pub(super) fn ordered_native_lines(page: &PageTextLayer) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut continues = false;
    let breaks = numeric_cell_breaks(page);
    for (block, separate) in page.blocks.iter().zip(breaks) {
        if separate {
            continues = false;
        }
        let [x, y, w, h] = block.bounds;
        if block.text.trim().is_empty() && (block.text.contains('\n') || w > 1.5 * h) {
            // PDF.js supplies wide blank runs between positioned table cells.
            continues = false;
            continue;
        }
        let bounds = [x, y, x + w, y + h];
        if block.text.trim().is_empty() && !continues {
            continue;
        }
        if let Some(last) = lines.last_mut().filter(|line| {
            // PDF.js can omit EOL between separately positioned entries.
            let [_, top, _, bottom] = line.bounds;
            let separated = h > 0. && bottom > top && (y >= bottom || y + h <= top);
            continues && !separated
        }) {
            let offset = last.text.len();
            last.styles
                .extend(block.styles.iter().cloned().map(|mut run| {
                    run.start += offset;
                    run.end += offset;
                    run
                }));
            last.text.push_str(&block.text);
            if w > 0.0 && h > 0.0 {
                last.bounds = [
                    last.bounds[0].min(x),
                    last.bounds[1].min(y),
                    last.bounds[2].max(x + w),
                    last.bounds[3].max(y + h),
                ];
                last.layout_bounds = last.bounds;
            }
        } else {
            lines.push(Line {
                text: block.text.clone(),
                bounds,
                layout_bounds: bounds,
                source: "text",
                styles: block.styles.clone(),
                number_confirmed: true,
                low_contrast: false,
            });
        }
        continues = !block.text.ends_with('\n');
    }
    lines.retain_mut(|line| {
        super::super::page_text::trim_text_styles(&line.text, &mut line.styles);
        line.text = line.text.trim().into();
        // PDF.js can give a painted glyph zero advance. Only after joining
        // runs, give isolated anchors one point for selection. Never enlarge
        // the native mask or turn off-page coordinates into valid OCR.
        for (axis, limit) in [page.width, page.height].into_iter().enumerate() {
            let anchor = line.bounds[axis];
            if line.bounds[axis + 2] == anchor && (0.0..=limit).contains(&anchor) {
                let end = (anchor + 1.).min(limit);
                line.bounds[axis] = (end - 1.).max(0.);
                line.bounds[axis + 2] = end;
            }
        }
        line.layout_bounds = line.bounds;
        !line.text.is_empty()
    });
    lines
}
