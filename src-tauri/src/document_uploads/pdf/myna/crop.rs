// SPDX-License-Identifier: Apache-2.0
//! Straighten and normalize a grayscale line strip using Myna's trained
//! sampling and ink conventions (see Myna 1.0.0, `myna_ocr/crop.py`).

use image::GrayImage;

pub(super) struct InkStrip {
    pub(super) width: usize,
    pub(super) pixels: Vec<f32>,
}

pub(super) fn line_ink(
    gray: &GrayImage,
    centre: &[[f32; 2]],
    height: f32,
) -> Result<InkStrip, &'static str> {
    let (Some(first), Some(last)) = (centre.first(), centre.last()) else {
        return Err("empty Myna line centre");
    };
    if !height.is_finite() || height <= 0.0 || centre.iter().flatten().any(|v| !v.is_finite()) {
        return Err("invalid Myna line geometry");
    }
    let height = f64::from(height.max(2.0));
    let half = (height * 0.75).round_ties_even();
    let left = (f64::from(first[0]) - height * 0.25).floor();
    let right = (f64::from(last[0]) + height * 0.25).ceil();
    let rows = (2.0 * half + 1.0) as usize;
    let width = (right - left + 1.0) as usize;
    if width == 0 || rows.saturating_mul(width) > super::MAX_DETECTOR_PIXELS {
        return Err("invalid Myna line strip size");
    }
    let mut gray_strip = Vec::with_capacity(rows * width);
    let mut histogram = [0; 256];
    let centres: Vec<_> = (0..width)
        .map(|column| {
            let x = (left + column as f64) as f32;
            (x as i32, centre_y(centre, x))
        })
        .collect();
    for row in -(half as i32)..=half as i32 {
        for &(x, y) in &centres {
            // Source x is integral. OpenCV remap uses 5 fractional bits for y.
            let y = ((y + row as f32) * 32.0).round_ties_even() as i32;
            let row = y.div_euclid(32);
            let weight = y.rem_euclid(32);
            let a = pixel(gray, x, row);
            let b = pixel(gray, x, row + 1);
            let sample = ((a * (32 - weight) + b * weight + 16) / 32) as u8;
            gray_strip.push(sample);
            histogram[sample as usize] += 1;
        }
    }
    let count = gray_strip.len();
    let middle = rank(&histogram, count / 2 - 1);
    let light_on_mid = count >= 64
        && middle >= 100
        && histogram[..middle - 40].iter().sum::<usize>() as f64 / (count as f64) < 0.005
        && histogram[(middle + 41).min(256)..].iter().sum::<usize>() as f64 / count as f64 >= 0.03;
    let invert = light_on_mid || percentile(&histogram, count, 0.5) < 100.0;
    if invert {
        histogram.reverse();
    }
    let paper = percentile(&histogram, count, 0.9) as f32;
    let ink = (percentile(&histogram, count, 0.03) as f32).min(paper - 40.0);
    let pixels = gray_strip
        .into_iter()
        .map(|sample| {
            let sample = if invert { 255 - sample } else { sample };
            ((paper - f32::from(sample)) / (paper - ink)).clamp(0.0, 1.0)
        })
        .collect();
    Ok(InkStrip { width, pixels })
}

fn centre_y(centre: &[[f32; 2]], x: f32) -> f32 {
    if x < centre[0][0] {
        return centre[0][1];
    }
    let end = centre.partition_point(|p| p[0] <= x);
    if end == centre.len() {
        return centre[end - 1][1];
    }
    let [ax, ay] = centre[end - 1].map(f64::from);
    let [bx, by] = centre[end].map(f64::from);
    (ay + (f64::from(x) - ax) * ((by - ay) / (bx - ax))) as f32
}

fn pixel(image: &GrayImage, x: i32, y: i32) -> i32 {
    image
        .get_pixel_checked(x as u32, y as u32)
        .map_or(255, |p| i32::from(p[0]))
}

fn percentile(histogram: &[usize; 256], count: usize, q: f64) -> f64 {
    let point = (count - 1) as f64 * q;
    let lo = rank(histogram, point.floor() as usize);
    let hi = rank(histogram, point.ceil() as usize);
    lo as f64 + (hi - lo) as f64 * point.fract()
}

fn rank(histogram: &[usize; 256], index: usize) -> usize {
    let mut cumulative = 0;
    histogram
        .iter()
        .position(|count| {
            cumulative += count;
            cumulative > index
        })
        .unwrap()
}

impl InkStrip {
    pub(super) fn resize(&self, height: usize) -> super::LineCrop {
        let rows = self.pixels.len() / self.width;
        let width = ((self.width as f64 * height as f64 / rows as f64).round_ties_even() as usize)
            .clamp(8, 4096 * height / 32);
        super::LineCrop {
            width,
            ink: self.resample(width, height),
        }
    }

    pub(super) fn resample(&self, width: usize, height: usize) -> Vec<f32> {
        let rows = self.pixels.len() / self.width;
        let x_scale = self.width as f64 / width as f64;
        let y_scale = rows as f64 / height as f64;
        let mut ink = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let sample = if rows > height {
                    self.area(x as f64 * x_scale, y as f64 * y_scale, x_scale, y_scale)
                } else {
                    self.bilinear(
                        (x as f64 + 0.5) * x_scale - 0.5,
                        (y as f64 + 0.5) * y_scale - 0.5,
                        rows,
                    )
                };
                ink.push(sample);
            }
        }
        ink
    }

    fn bilinear(&self, x: f64, y: f64, rows: usize) -> f32 {
        let x = x.clamp(0.0, (self.width - 1) as f64);
        let y = y.clamp(0.0, (rows - 1) as f64);
        let left = x.floor() as usize;
        let top = y.floor() as usize;
        let right = (left + 1).min(self.width - 1);
        let bottom = (top + 1).min(rows - 1);
        let a = f64::from(self.pixels[top * self.width + left]);
        let b = f64::from(self.pixels[top * self.width + right]);
        let c = f64::from(self.pixels[bottom * self.width + left]);
        let d = f64::from(self.pixels[bottom * self.width + right]);
        let first = a + (b - a) * x.fract();
        let second = c + (d - c) * x.fract();
        (first + (second - first) * y.fract()) as f32
    }

    fn area(&self, x: f64, y: f64, dx: f64, dy: f64) -> f32 {
        let end_x = x + dx;
        let end_y = y + dy;
        let rows = self.pixels.len() / self.width;
        let mut value = 0.0;
        for row in (y.floor() as usize)..(end_y.ceil() as usize).min(rows) {
            let weight_y = end_y.min(row as f64 + 1.0) - y.max(row as f64);
            // Match OpenCV's area table, which skips tiny edge contributions.
            if weight_y <= 0.001 {
                continue;
            }
            for col in (x.floor() as usize)..(end_x.ceil() as usize).min(self.width) {
                let weight_x = end_x.min(col as f64 + 1.0) - x.max(col as f64);
                if weight_x > 0.001 {
                    value += f64::from(self.pixels[row * self.width + col]) * weight_x * weight_y;
                }
            }
        }
        (value / (dx * dy)) as f32
    }
}
