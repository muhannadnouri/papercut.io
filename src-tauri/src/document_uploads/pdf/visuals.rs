use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, ImageFormat, ImageReader};
use std::io::Cursor;

// Layouts can predate the current image classifier. Bound legacy JPEGs before
// decoding and leave unfamiliar formats untouched.
pub(crate) fn saved_image(jpeg: &str) -> Option<DynamicImage> {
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
    // Printed separator, not a panoramic illustration.
    if w >= 12 * h && widest * 10 >= w * 9 {
        return true;
    }
    if percent > 40 || ink * 2 > w * h {
        return false;
    }
    let glyphs = columns
        .split(|&ink| ink == 0)
        .filter(|run| run.len() >= 2)
        .count();
    let specks =
        ink * 100 < w * h && percent <= 15 || (percent <= 12 && h <= 14 && ink * 5 < w * h);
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
    specks || narrow_type || word || clipped || folio
}
#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, Luma};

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
            &saved_image(&STANDARD.encode(bytes.into_inner())).unwrap()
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
