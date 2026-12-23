use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, ImageFormat, ImageReader};
use std::io::Cursor;

/// A flagged scan may have been read down columns instead of across rows.
/// Keep the numbers visible in their original context without inferring any
/// values or changing the searchable text. Re-export can reuse a saved JPEG.
pub(super) fn prefer_grid_preview(
    page: &mut super::page_text::PageTextLayer,
    render: impl FnOnce() -> Option<String>,
) {
    use super::{page_text::PageOcr, ReadingBlock};
    let Some(PageOcr::Myna {
        needs_review: true,
        reading_layout: Some(layout),
        text_rotation,
        block_rotations,
        ..
    }) = &mut page.ocr
    else {
        return;
    };
    if !block_rotations.is_empty()
        || page.blocks.len() < 12
        || layout.iter().any(|b| {
            !matches!(
                b,
                ReadingBlock::Heading { .. }
                    | ReadingBlock::Paragraph(_)
                    | ReadingBlock::List(_)
                    | ReadingBlock::PagePreview { .. }
            )
        })
    {
        return;
    }
    // Reject prose before testing geometry. Allow labels and misread digits
    // among short cells, but require numeric evidence in at least one fifth.
    let short: Vec<_> = page
        .blocks
        .iter()
        .filter(|b| b.text.trim().chars().count() <= 12)
        .collect();
    let numeric = short
        .iter()
        .filter(|b| b.text.chars().any(char::is_numeric))
        .count();
    let total = page.blocks.len();
    let mostly_short = short.len() * 5 >= total * 4;
    let numeric_grid = numeric * 5 >= total;
    if !mostly_short || !numeric_grid {
        return;
    }
    // Only relative positions matter. Map vertical baselines back to reading order.
    let mut points: Vec<_> = short
        .iter()
        .map(|block| {
            let [x, y, w, h] = block.bounds;
            let (x, y) = (x + w / 2., y + h / 2.);
            match *text_rotation {
                90 => (y, -x, w),
                180 => (-x, -y, h),
                270 => (-y, x, w),
                _ => (x, y, h),
            }
        })
        .collect();
    let mut heights: Vec<_> = points.iter().map(|p| p.2).collect();
    let mid = heights.len() / 2;
    let unit = heights
        .select_nth_unstable_by(mid, f32::total_cmp)
        .1
        .max(1.);
    if !column_runs(&points, unit, total) {
        // Interleaved columns still jump back up the page. A normal
        // row-by-row list must never qualify just because it aligns.
        let resets = points
            .windows(2)
            .filter(|p| p[0].1 - p[1].1 >= unit * 2.)
            .take(2)
            .count();
        if resets < 2 {
            return;
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        for col in points.chunk_by_mut(|a, b| (a.0 - b.0).abs() <= unit * 1.5) {
            col.sort_by(|a, b| a.1.total_cmp(&b.1));
        }
        if !column_runs(&points, unit, total) {
            return;
        }
    }
    if let Some(ReadingBlock::PagePreview { art, .. }) = layout.first_mut() {
        *art = true;
    } else if let Some(jpeg) = render() {
        layout.insert(
            0,
            ReadingBlock::PagePreview {
                jpeg,
                art: true,
                uncovered: true,
            },
        );
    }
}

fn column_runs(points: &[(f32, f32, f32)], unit: f32, total: usize) -> bool {
    let mut columns = 0;
    let mut cells = 0;
    let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
    // Require three sustained vertical runs, covering most of the page.
    for col in points.chunk_by(|a, b| (a.0 - b.0).abs() <= unit * 1.5 && b.1 - a.1 >= unit) {
        if col.len() >= 3 {
            columns += 1;
            cells += col.len();
            left = left.min(col[0].0);
            right = right.max(col[0].0);
        }
    }
    // Short lists can align by accident. Require half the page and a
    // spread wider than six line heights before promoting the scan.
    let covers_half = cells * 2 >= total;
    let spans_grid = right - left > unit * 6.;
    columns >= 3 && covers_half && spans_grid
}

// Layouts can predate the current image classifier. Bound legacy JPEGs before
// decoding and leave unfamiliar formats untouched.
fn saved_image(jpeg: &str) -> Option<DynamicImage> {
    if jpeg.len() > 250_000 {
        return None;
    }
    let bytes = STANDARD.decode(jpeg).ok()?;
    let reader = || ImageReader::with_format(Cursor::new(&bytes), ImageFormat::Jpeg);
    let (w, h) = reader().into_dimensions().ok()?;
    (w.max(h) <= 1280).then(|| reader().decode().ok()).flatten()
}

// Maps and trees can be mostly white after masking their labels. Look for
// long strokes in both directions so an isolated running rule isn't enough.
pub(crate) fn diagram(image: &DynamicImage) -> bool {
    let gray = image.thumbnail(512, 512).to_luma8();
    let (w, h) = gray.dimensions();
    if w.min(h) < 96
        || gray.as_raw().iter().filter(|&&px| px < 237).count() > gray.as_raw().len() / 3
    {
        return false;
    }
    let stroke = |rows: u32, cols: u32, transpose: bool| {
        (0..rows).any(|y| {
            let mut run = 0;
            for x in 0..cols {
                let pixel = if transpose {
                    gray.get_pixel(y, x)
                } else {
                    gray.get_pixel(x, y)
                };
                if pixel[0] < 237 {
                    run += 1;
                    if run >= cols / 8 {
                        return true;
                    }
                } else {
                    run = 0;
                }
            }
            false
        })
    };
    stroke(h, w, false) && stroke(w, h, true)
}

/// Older layers saved diagrams without an artwork flag. Apply the same
/// classification before exporting or reporting what a retry would discard.
pub(crate) fn prepare_saved_visuals(blocks: &mut Vec<super::ReadingBlock>, printed: Option<u32>) {
    use super::ReadingBlock;
    remove_crop_noise(blocks, printed);
    let body = ReadingBlock::has_body_text(blocks);
    blocks.retain_mut(|block| {
        if let ReadingBlock::PagePreview {
            jpeg,
            art: false,
            uncovered,
        } = block
        {
            if !*uncovered {
                *uncovered = saved_image(jpeg).is_some_and(|image| diagram(&image));
            }
            return !body || *uncovered;
        }
        true
    });
}

// A mask can contain a rule, flecks of ink or isolated type. Use the same
// evidence for old layouts and new ones so retry protection agrees with export.
pub(crate) fn remove_crop_noise(blocks: &mut Vec<super::ReadingBlock>, printed: Option<u32>) {
    use super::ReadingBlock;
    if !ReadingBlock::has_body_text(blocks) {
        return;
    }
    blocks.retain(|block| {
        let ReadingBlock::Figure {
            caption,
            jpeg,
            page_width_percent: Some(width),
        } = block
        else {
            return true;
        };
        !caption.is_empty()
            || !saved_image(jpeg).is_some_and(|image| crop_noise(&image, *width, printed))
    });
}

fn crop_noise(image: &DynamicImage, percent: u8, printed: Option<u32>) -> bool {
    let gray = image.to_luma8();
    let (w, h) = gray.dimensions();
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || h > 100 {
        return false;
    }
    // Preserve colored icons even when they resemble two printed characters.
    if image
        .to_rgb8()
        .pixels()
        .any(|p| p.0.iter().max().unwrap() - p.0.iter().min().unwrap() > 48)
    {
        return false;
    }
    let mut ink = 0;
    let mut widest = 0;
    let mut rows = Vec::with_capacity(h);
    let mut columns = vec![0usize; w];
    for row in gray.as_raw().chunks_exact(w) {
        let mut count = 0;
        for (column, &pixel) in columns.iter_mut().zip(row) {
            if pixel < 160 {
                *column += 1;
                count += 1;
            }
        }
        rows.push(count);
        ink += count;
        widest = widest.max(count);
    }
    // A long crop could contain an illustration. Only remove a rule
    // when a single row of ink spans at least 90% of its width.
    let printed_rule = w >= 12 * h && widest * 10 >= w * 9;
    if printed_rule {
        return true;
    }
    if percent > 40 || ink * 2 > w * h {
        return false;
    }
    let glyphs = columns
        .split(|&ink| ink == 0)
        .filter(|run| run.len() >= 2)
        .count();
    let sparse_ink = ink * 100 < w * h && percent <= 15;
    let tiny_fragment = percent <= 12 && h <= 14 && ink * 5 < w * h;
    let narrow_type = h <= 38 && w >= h && glyphs >= 2 && (percent <= 6 || glyphs >= 5);
    // Ignore padding around a short printed line. Repeated, equally tall
    // clipped lines are another sign of a mask crossing body text.
    let bands: Vec<_> = rows
        .split(|&row| row == 0)
        .map(|band| band.len())
        .filter(|&n| n >= 8)
        .collect();
    let word = percent <= 15 && glyphs >= 5 && matches!(bands.as_slice(), [8..=32]);
    let clipped = percent <= 8
        && (columns[0] > 0 || columns[w - 1] > 0)
        && matches!(bands.as_slice(),[a,b] if a.abs_diff(*b)<=2 && *a<=28 && h>=3*a);
    // Touching digits may have a few antialiased pixels bridging the gap.
    // Require a corroborated folio, matching digit count and narrow glyphs.
    let folio = printed.is_some_and(|number| {
        if percent > 5 || h > 38 || !(10..=9999).contains(&number) {
            return false;
        }
        let count = number.ilog10() as usize + 1;
        let mut glyphs = columns.split(|&ink| ink <= 2).filter(|run| run.len() >= 3);
        glyphs.clone().count() == count
            && glyphs.all(|run| run.len() * 4 >= h && run.len() * 5 <= h * 4)
    });
    sparse_ink || tiny_fragment || narrow_type || word || clipped || folio
}
#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, Luma};

    #[test]
    fn grid_preview_requires_both_coverage_and_column_separation() {
        let grid = |step: f32| {
            (0..9)
                .map(|i| ((i / 3) as f32 * step, (i % 3) as f32, 1.))
                .collect::<Vec<_>>()
        };
        assert!(!column_runs(&grid(3.), 1., 18));
        assert!(column_runs(&grid(3.1), 1., 18));
        assert!(!column_runs(&grid(3.1), 1., 19));
    }

    #[test]
    fn only_flagged_column_runs_promote_a_source_preview() {
        use super::super::{page_text::PageOcr, ReadingBlock};
        let blocks: Vec<_> = (0..16)
            .map(|i| {
                // Right-to-left columns on a page displayed a quarter turn clockwise.
                let x = 400 - 100 * (i / 4);
                let y = 50 + 40 * (i % 4);
                serde_json::json!({"order":i,"text":"١٢٫٥","bounds":[490-y,x,10,10]})
            })
            .collect();
        let mut page: super::super::page_text::PageTextLayer =
            serde_json::from_value(serde_json::json!({
                "schemaVersion":2,"pageIndex":0,"width":500,"height":500,"blocks":blocks,
                "ocr":{"engine":"myna","modelRevision":"a".repeat(40),"textRotation":90,
                    "needsReview":true,"readingLayout":[{"kind":"paragraph","value":["١٢٫٥"]}]}
            }))
            .unwrap();
        let original = page.clone();
        for (count, numbers, expected) in [
            (11, 11, false),
            (12, 2, false),
            (12, 3, true),
            (16, 16, true),
        ] {
            let mut interleaved = original.clone();
            interleaved.blocks.truncate(count);
            // Read two rows at a time across columns, breaking every vertical run.
            interleaved
                .blocks
                .sort_by_key(|b| (b.order % 4 / 2, b.order / 4, b.order % 2));
            for (i, block) in interleaved.blocks.iter_mut().enumerate() {
                block.order = i as u32;
                if i >= numbers {
                    block.text = "بيانات".into();
                }
            }
            let before = interleaved.clone();
            prefer_grid_preview(&mut interleaved, || Some("preview".into()));
            assert_eq!(interleaved != before, expected);
            assert_eq!(interleaved.blocks, before.blocks);
        }
        prefer_grid_preview(&mut page, || None);
        assert_eq!(page, original);
        prefer_grid_preview(&mut page, || Some("source".into()));
        assert_eq!(page.blocks, original.blocks);
        let Some(PageOcr::Myna {
            reading_layout: Some(layout),
            ..
        }) = &mut page.ocr
        else {
            panic!()
        };
        assert_eq!(layout.len(), 2);
        let ReadingBlock::PagePreview { art, .. } = &mut layout[0] else {
            panic!()
        };
        assert!(*art);
        *art = false;
        prefer_grid_preview(&mut page, || panic!("reuse the saved preview"));
        let Some(PageOcr::Myna {
            reading_layout: Some(layout),
            ..
        }) = &page.ocr
        else {
            panic!()
        };
        assert!(matches!(
            layout.as_slice(),
            [
                ReadingBlock::PagePreview { art: true, .. },
                ReadingBlock::Paragraph(_)
            ]
        ));
        for case in ["clean", "prose", "row order", "structured", "mixed"] {
            let mut page = original.clone();
            let Some(PageOcr::Myna {
                needs_review,
                reading_layout,
                block_rotations,
                ..
            }) = &mut page.ocr
            else {
                panic!()
            };
            match case {
                "clean" => *needs_review = false,
                "prose" => {
                    for b in &mut page.blocks {
                        b.text = "A sentence with 12 words".into()
                    }
                }
                "row order" => page
                    .blocks
                    .sort_by(|a, b| b.bounds[0].total_cmp(&a.bounds[0])),
                "structured" => {
                    *reading_layout = Some(vec![ReadingBlock::Table {
                        rtl: None,
                        rows: vec![vec![Some("١".into()); 4]; 4],
                        headers: 0,
                    }])
                }
                _ => *block_rotations = vec![90; 16],
            }
            prefer_grid_preview(&mut page, || panic!("{case}"));
        }
    }

    #[test]
    fn sparse_connectors_survive_rotation_and_saved_previews() {
        let mut page = GrayImage::from_pixel(500, 700, Luma([255]));
        for x in 80..420 {
            page.put_pixel(x, 250, Luma([0]));
        }
        assert!(!diagram(&DynamicImage::ImageLuma8(page.clone())));
        for y in 110..330 {
            page.put_pixel(175, y, Luma([0]));
        }
        let page = DynamicImage::ImageLuma8(page);
        assert!(diagram(&page));
        assert!(diagram(&page.rotate90()));
        let mut bytes = Cursor::new(Vec::new());
        page.write_to(&mut bytes, ImageFormat::Jpeg).unwrap();
        assert!(diagram(
            &saved_image(&STANDARD.encode(bytes.get_ref())).unwrap()
        ));
        use super::super::ReadingBlock;
        let mut blocks = vec![
            ReadingBlock::PagePreview {
                jpeg: STANDARD.encode(bytes.into_inner()),
                art: false,
                uncovered: false,
            },
            ReadingBlock::Paragraph(vec![
                "Enough body text to hide an ordinary redundant preview.".into(),
            ]),
        ];
        prepare_saved_visuals(&mut blocks, None);
        assert!(matches!(
            blocks[0],
            ReadingBlock::PagePreview {
                uncovered: true,
                ..
            }
        ));
        assert!(!diagram(&DynamicImage::new_luma8(200, 300)));
    }
    #[test]
    fn suppresses_print_fragments_only_beside_body_text() {
        use super::super::ReadingBlock;
        let mut image = GrayImage::from_pixel(45, 28, Luma([255]));
        for y in 4..24 {
            for x in [6, 7, 18, 19, 32, 33] {
                image.put_pixel(x, y, Luma([10]));
            }
        }
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::ImageLuma8(image)
            .write_to(&mut bytes, ImageFormat::Jpeg)
            .unwrap();
        let figure = |caption: &str| ReadingBlock::Figure {
            caption: caption.into(),
            jpeg: STANDARD.encode(bytes.get_ref()),
            page_width_percent: Some(5),
        };
        let mut blocks = vec![figure("")];
        remove_crop_noise(&mut blocks, None);
        assert_eq!(blocks.len(), 1);
        blocks.push(ReadingBlock::Paragraph(vec![
            "هذا نص طويل بما يكفي لاختبار الفقرة مع رقم الصفحة".into(),
        ]));
        blocks.push(figure("رسم"));
        remove_crop_noise(&mut blocks, None);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[1], figure("رسم"));
    }
    #[test]
    fn distinguishes_separator_from_small_illustration() {
        let mut image = GrayImage::from_pixel(400, 14, Luma([255]));
        for x in 0..400 {
            image.put_pixel(x, 7, Luma([0]));
        }
        assert!(crop_noise(&DynamicImage::ImageLuma8(image), 60, None));
        assert!(!crop_noise(&DynamicImage::new_rgb8(36, 36), 4, None));
    }
}

#[test]
fn touching_type_requires_matching_printed_number() {
    let mut image = image::GrayImage::from_pixel(31, 26, image::Luma([255]));
    for x in 2..29 {
        for y in 4..22 {
            if x == 15 && y > 5 {
                continue;
            }
            if y <= 6 || y >= 19 || x % 6 == 0 {
                image.put_pixel(x, y, image::Luma([0]));
            }
        }
    }
    let image = DynamicImage::ImageLuma8(image);
    assert!(crop_noise(&image, 3, Some(23)));
    assert!(!crop_noise(&image, 3, None));
    assert!(!crop_noise(&image, 3, Some(123)));
}

#[test]
fn padded_type_and_repeated_clipped_rows_preserve_colored_art() {
    let mut image = image::RgbImage::from_pixel(100, 75, image::Rgb([255; 3]));
    for y in 6..26 {
        for x in 0..100 {
            if x % 15 < 6 {
                image.put_pixel(x, y, image::Rgb([0; 3]));
            }
        }
    }
    assert!(crop_noise(
        &DynamicImage::ImageRgb8(image.clone()),
        12,
        None
    ));
    for y in 40..60 {
        for x in 0..45 {
            image.put_pixel(x, y, image::Rgb([0; 3]));
        }
    }
    assert!(crop_noise(&DynamicImage::ImageRgb8(image.clone()), 7, None));
    image.put_pixel(0, 0, image::Rgb([255, 0, 0]));
    assert!(!crop_noise(&DynamicImage::ImageRgb8(image), 7, None));
}
