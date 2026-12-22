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
}
