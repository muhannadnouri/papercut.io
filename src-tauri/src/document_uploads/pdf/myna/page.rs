// SPDX-License-Identifier: Apache-2.0
//! Compose the native detector and readers over the raster and PDF text layer
//! prepared by the shared recognition job.

use super::super::{page_number, predominantly_arabic, PageTextLayer};
use super::{
    cpu_session, crop, detector, Detector, LineCrop, LineReader, NativeResult, MAX_DETECTOR_PIXELS,
};
use icu_properties::{props::BidiClass, CodePointMapData};
use image::{imageops, GrayImage};
use ort::{session::Session, value::Tensor};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

const ROUTER_WIDTH: usize = 320;
const MAX_DETECTED_LINES: usize = 2_000;
type Detection = (Vec<detector::DetectedLine>, f32);

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum TextVisibility {
    None,
    Visible,
    Hidden,
    Mixed,
}

#[derive(Serialize)]
pub(super) struct Line {
    pub(super) text: String,
    pub(super) bounds: [f32; 4],
    #[serde(skip)]
    pub(super) layout_bounds: [f32; 4],
    pub(super) source: &'static str,
    #[serde(skip)]
    pub(super) styles: Vec<super::super::page_text::TextStyleRun>,
    #[serde(skip)]
    pub(super) number_confirmed: bool,
    #[serde(skip)]
    pub(super) low_contrast: bool,
}

pub(super) struct PageReader {
    detector: Detector,
    orientation: Session,
    refiner: Session,
    router: Session,
    experts: Session,
    models: PathBuf,
    readers: HashMap<&'static str, (LineReader, Vec<char>)>,
}

impl PageReader {
    pub(super) fn new(models: &Path) -> NativeResult<Self> {
        Ok(Self {
            detector: Detector::load(models)?,
            orientation: cpu_session(&models.join("orient.onnx"))?,
            refiner: cpu_session(&models.join("refine.onnx"))?,
            router: cpu_session(&models.join("router.onnx"))?,
            experts: cpu_session(&models.join("router6.onnx"))?,
            models: models.to_owned(),
            readers: HashMap::new(),
        })
    }

    pub(super) fn verify_models(&mut self) -> NativeResult<()> {
        self.detector.infer(64, 64, vec![0.0; 64 * 64])?;
        for stem in ["", "_C", "_W_wina", "_W_winb", "_W_woth", "_W_wsea"] {
            load_reader(&mut self.readers, &self.models, stem)?;
            self.readers.clear();
        }
        Ok(())
    }

    pub(super) fn recognize(
        &mut self,
        gray: &GrayImage,
        native: &PageTextLayer,
        visibility: TextVisibility,
        check: impl Fn() -> Result<(), String>,
    ) -> NativeResult<(Vec<Line>, u16, bool, bool)> {
        if gray.is_empty() || gray.len() > MAX_DETECTOR_PIXELS {
            return Err("invalid Myna page raster size".into());
        }
        // PDF.js text extraction includes suppressed drawing operations. A
        // mixed page needs per-run mapping before any native run can be trusted.
        let mut recovered = match visibility {
            TextVisibility::None | TextVisibility::Visible => ordered_native_lines(native),
            TextVisibility::Hidden => Vec::new(),
            TextVisibility::Mixed => {
                return Err("Mixed PDF text must be mapped to visible runs first".into())
            }
        };
        let masked = (!recovered.is_empty()).then(|| {
            let mut masked = mask_native_runs(gray, native);
            recover_wrap_hyphens(
                gray,
                &mut masked,
                &mut recovered,
                native.width,
                native.height,
            );
            masked
        });
        let gray = masked.as_ref().unwrap_or(gray);
        check()?;
        let initial = self.detect(gray)?;
        check()?;
        let (rotation, rotated, (lines, scale)) = if recovered.is_empty() {
            self.orient(gray, initial)?
        } else {
            (0, None, initial)
        };
        let sx = native.width / gray.width() as f32;
        let sy = native.height / gray.height() as f32;
        let original = (gray.width() as f32, gray.height() as f32);
        let gray = rotated.as_ref().unwrap_or(gray);
        // Level photographed text for layout only. OCR crops and source boxes
        // still use the original coordinates.
        let slope = if recovered.is_empty() {
            page_slope(&lines, gray.width() as f32 * scale)
        } else {
            0.0
        };
        let bright = (recovered.is_empty() && lines.len() <= 16)
            .then(|| bright_text_raster(gray))
            .flatten();
        let mut lines: Vec<_> = lines
            .into_iter()
            .map(|line| (scale_line(line, scale), gray, false))
            .collect();
        if let Some(bright) = &bright {
            check()?;
            // The optional highlight pass must not discard a usable dark-ink detection.
            if let Ok((extra, scale)) = self.detect(bright) {
                if (3..=40).contains(&extra.len()) {
                    for line in extra {
                        let line = scale_line(line, scale);
                        lines.push((line, bright, true));
                    }
                }
            }
        }
        lines.sort_by(|a, b| {
            let a = line_bounds(&a.0, 0.0);
            let b = line_bounds(&b.0, 0.0);
            a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0]))
        });
        // Read full lines first so isolated glyphs can use the page's script.
        let mut lines: Vec<_> = lines.into_iter().enumerate().collect();
        lines.sort_by_key(|(_, (line, _, _))| short_line(line));
        let mut new = Vec::new();
        let mut bright_lines = Vec::new();
        let mut arabic_page = None;
        let mut needs_review = false;
        for (index, (mut line, gray, bright)) in lines {
            check()?;
            let short = short_line(&line);
            let arabic_page = short
                && *arabic_page.get_or_insert_with(|| {
                    predominantly_arabic(
                        recovered
                            .iter()
                            .chain(new.iter().map(|(_, line): &(usize, Line)| line))
                            .flat_map(|line| line.text.chars()),
                    )
                });
            let upright = line_bounds(&line, 0.0);
            let layout = if slope == 0.0 {
                upright
            } else {
                line_bounds(&line, slope)
            };
            let layout_bounds = [
                layout[0] * sx,
                layout[1] * sy,
                layout[2] * sx,
                layout[3] * sy,
            ];
            let mut bounds = restore_bounds(upright, rotation, original);
            bounds[0] = (bounds[0] * sx).clamp(0.0, native.width);
            bounds[2] = (bounds[2] * sx).clamp(0.0, native.width);
            bounds[1] = (bounds[1] * sy).clamp(0.0, native.height);
            bounds[3] = (bounds[3] * sy).clamp(0.0, native.height);
            if bounds[2] <= bounds[0] || bounds[3] <= bounds[1] {
                continue;
            }
            refine(&mut self.refiner, gray, &mut line)?;
            let strip = crop::line_ink(gray, &line.centre, line.height)?;
            let mut result = self.read_strip(strip)?;
            let mut number_confirmed = false;
            // Page numbers near the edges need independent confirmation before
            // they can become destinations for Arabic contents links.
            let near_margin = layout_bounds[0] < native.width * 0.22
                || layout_bounds[2] > native.width * 0.78
                || layout_bounds[1] < native.height * 0.13
                || layout_bounds[3] > native.height * 0.87;
            if predominantly_arabic(result.0.chars())
                && result.1 < 0.9
                && (arabic_page || (!short && result.0.split_whitespace().count() >= 3))
            {
                // Wider vertical context retains small dots and accents cut by the refiner.
                if let Some(alternate) = self.arabic_crop(gray, &line, 1.3)? {
                    if predominantly_arabic(alternate.0.chars()) && alternate.1 > result.1 + 0.015 {
                        result = alternate;
                    }
                }
            } else if arabic_page && !predominantly_arabic(result.0.chars()) && near_margin {
                let variants = [
                    self.arabic_crop(gray, &line, 1.3)?,
                    self.arabic_crop(gray, &line, 1.6)?,
                ];
                (result, number_confirmed) = select_arabic_number(result, variants);
            }
            let (text, confidence) = result;
            if bright
                && (confidence < 0.55 || text.chars().filter(|c| c.is_alphabetic()).count() < 5)
            {
                continue;
            }
            if !text.trim().is_empty() && confidence >= 0.3 {
                let target = if bright { &mut bright_lines } else { &mut new };
                target.push((
                    index,
                    Line {
                        text: text.trim().into(),
                        bounds,
                        layout_bounds,
                        source: "ocr",
                        styles: Vec::new(),
                        number_confirmed,
                        low_contrast: bright,
                    },
                ));
            } else {
                needs_review = true;
            }
        }
        bright_lines.retain(|(_, line)| {
            !new.iter().any(|(_, old)| {
                old.text.chars().filter(|c| c.is_alphabetic()).count() >= 4
                    && overlapping(line.layout_bounds, old.layout_bounds)
            })
        });
        if bright_lines.len() >= 3 {
            needs_review = true;
            new.retain(|(_, old)| {
                !bright_lines
                    .iter()
                    .any(|(_, line)| overlapping(line.layout_bounds, old.layout_bounds))
            });
            new.extend(bright_lines);
        }
        new.sort_by_key(|(index, _)| *index);
        let new = remove_contained_ltr_fragments(new.into_iter().map(|(_, line)| line).collect());
        // Preserve the original ordering of native text. Insert recovered OCR
        // before the next native line vertically following its source region.
        let mut output = Vec::with_capacity(recovered.len() + new.len());
        let mut new = new.into_iter().peekable();
        for line in recovered {
            while new
                .peek()
                .is_some_and(|other| other.bounds[1] < line.bounds[1])
            {
                output.push(new.next().unwrap());
            }
            output.push(line);
        }
        output.extend(new);
        check()?;
        Ok((
            output,
            u16::from((4 - rotation) % 4) * 90,
            slope != 0.0,
            needs_review,
        ))
    }

    pub(super) fn read_strip(&mut self, strip: crop::InkStrip) -> NativeResult<(String, f32)> {
        let low = strip.resize(32);
        let probabilities = classify::<3>(&mut self.router, &low, ROUTER_WIDTH, true)?;
        let mut groups = [0, 1, 2];
        groups.sort_by(|&a, &b| probabilities[b].total_cmp(&probabilities[a]));
        let mut stems = ["", "_C", "_W_woth"];
        if groups[0] == 2 || (groups[1] == 2 && probabilities[groups[0]] < 0.9) {
            let experts = classify::<6>(&mut self.experts, &low, ROUTER_WIDTH, true)?;
            let options = ["_W_wina", "_W_winb", "_W_woth", "_W_wsea"];
            let expert = (2..6)
                .max_by(|&a, &b| experts[a].total_cmp(&experts[b]))
                .unwrap();
            stems[2] = options[expert - 2];
        }
        let mut result = self.read_line(stems[groups[0]], &low, &strip)?;
        if probabilities[groups[0]] < 0.9 {
            let alternate = self.read_line(stems[groups[1]], &low, &strip)?;
            if alternate.1 > result.1 {
                result = alternate;
            }
        }
        Ok(result)
    }

    fn read_line(
        &mut self,
        stem: &'static str,
        low: &LineCrop,
        strip: &crop::InkStrip,
    ) -> NativeResult<(String, f32)> {
        let (reader, alphabet) = load_reader(&mut self.readers, &self.models, stem)?;
        let high = (reader.height == 48).then(|| strip.resize(48));
        let crop = high.as_ref().unwrap_or(low);
        let glyphs = reader
            .infer(std::slice::from_ref(crop), &[])?
            .pop()
            .ok_or("Missing Myna reading")?;
        let logical: String = glyphs
            .iter()
            .map(|glyph| {
                alphabet
                    .get(glyph.class_id as usize - 1)
                    .copied()
                    .ok_or("Myna class outside vocabulary")
            })
            .collect::<Result<String, _>>()?;
        let confidence =
            glyphs.iter().map(|glyph| glyph.confidence).sum::<f32>() / glyphs.len().max(1) as f32;
        Ok((logical_text(&logical), confidence))
    }

    pub(super) fn arabic_crop(
        &mut self,
        gray: &GrayImage,
        line: &detector::DetectedLine,
        factor: f32,
    ) -> NativeResult<Option<(String, f32)>> {
        let Ok(strip) = crop::line_ink(gray, &line.centre, line.height * factor) else {
            return Ok(None);
        };
        self.read_line("_W_woth", &strip.resize(32), &strip)
            .map(Some)
    }

    fn orient(
        &mut self,
        gray: &GrayImage,
        initial: Detection,
    ) -> NativeResult<(u8, Option<GrayImage>, Detection)> {
        let original = orientation_score(&mut self.orientation, gray, &initial)?;
        if original >= 0.5 || gray.pixels().all(|pixel| pixel[0] == 255) {
            return Ok((0, None, initial));
        }
        let mut best = (0, None, initial);
        let mut confidence = (original + 0.15).max(0.5);
        for (quarter, rotate) in [
            (
                1,
                imageops::rotate90::<GrayImage> as fn(&GrayImage) -> GrayImage,
            ),
            (2, imageops::rotate180::<GrayImage>),
            (3, imageops::rotate270::<GrayImage>),
        ] {
            let candidate = rotate(gray);
            let detections = self.detect(&candidate)?;
            let upright = orientation_score(&mut self.orientation, &candidate, &detections)?;
            if upright > confidence {
                best = (quarter, Some(candidate), detections);
                confidence = upright;
            }
        }
        Ok(best)
    }

    fn detect(&mut self, gray: &GrayImage) -> NativeResult<Detection> {
        let raster = crop::InkStrip {
            width: gray.width() as usize,
            pixels: gray.pixels().map(|pixel| f32::from(pixel[0])).collect(),
        };
        let mut at = |size| -> NativeResult<_> {
            let scale = size as f64 / f64::from(gray.width().max(gray.height()));
            let width = (f64::from(gray.width()) * scale).round_ties_even().max(1.0) as usize;
            let height = (f64::from(gray.height()) * scale)
                .round_ties_even()
                .max(1.0) as usize;
            let (padded_w, padded_h) = (width.next_multiple_of(32), height.next_multiple_of(32));
            let mut ink = vec![0.0; padded_w * padded_h];
            let resized = raster.resample(width, height);
            for (row, output) in resized
                .chunks_exact(width)
                .zip(ink.chunks_exact_mut(padded_w))
            {
                for (&gray, pixel) in row.iter().zip(output) {
                    *pixel = 1.0 - gray.round_ties_even().clamp(0.0, 255.0) / 255.0;
                }
            }
            let maps = self.detector.infer(padded_h, padded_w, ink)?;
            let lines = detector::decode(&maps, padded_h / 2, padded_w / 2)?;
            if lines.len() > MAX_DETECTED_LINES {
                return Err("Myna page exceeds the line count limit".into());
            }
            Ok((lines, scale as f32))
        };
        let (lines, scale) = at(1024)?;
        let mut heights: Vec<_> = lines.iter().map(|line| line.height).collect();
        if heights.len() >= 8 {
            heights.sort_by(f32::total_cmp);
            let median = (heights[(heights.len() - 1) / 2] + heights[heights.len() / 2]) * 0.5;
            let longer = ((1024.0 * 16.0 / median.max(1.0)).min(2048.0) as usize) / 32 * 32;
            if median < 9.0 && longer > 1024 {
                return at(longer);
            }
        }
        Ok((lines, scale))
    }
}

fn scale_line(mut line: detector::DetectedLine, scale: f32) -> detector::DetectedLine {
    line.height /= scale;
    for point in &mut line.centre {
        point[0] /= scale;
        point[1] /= scale;
    }
    line
}

fn short_line(line: &detector::DetectedLine) -> bool {
    let bounds = line_bounds(line, 0.0);
    bounds[2] - bounds[0] <= 4.0 * line.height
}

/// The flag records agreement on the numeric value across readings.
/// A plausible isolated glyph can be retained for review without granting
/// it the same weight as a corroborated page number.
fn select_arabic_number(
    original: (String, f32),
    variants: [Option<(String, f32)>; 2],
) -> ((String, f32), bool) {
    let candidate = |reading: &(String, f32)| {
        page_number(&reading.0).filter(|&number| number > 0 && reading.1 >= 0.45)
    };
    let arabic_digits = |reading: &(String, f32)| {
        reading
            .0
            .chars()
            .any(|c| matches!(c, '٠'..='٩' | '۰'..='۹'))
    };
    let original_number = candidate(&original);
    let mut readings: Vec<_> = variants
        .into_iter()
        .flatten()
        .filter(|reading| candidate(reading).is_some())
        .collect();
    readings.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (index, reading) in readings.iter().enumerate() {
        let number = candidate(reading);
        let agrees = number == original_number
            || readings
                .iter()
                .enumerate()
                .any(|(other, reading)| other != index && candidate(reading) == number);
        if agrees && arabic_digits(reading) {
            return (
                if number == original_number && original.1 > reading.1 {
                    original
                } else {
                    reading.clone()
                },
                true,
            );
        }
    }
    // A single strong reading may still be useful as text. Page labels need
    // neighboring numbering evidence, and contents retain uncertain tokens.
    if original_number.is_none() {
        if let Some(reading) = readings
            .into_iter()
            .find(|reading| arabic_digits(reading) && reading.1 >= 0.65)
        {
            return (reading, false);
        }
    }
    (original, false)
}

fn overlapping(a: [f32; 4], b: [f32; 4]) -> bool {
    a[2].min(b[2]) - a[0].max(b[0]) > 0.5 * (a[2] - a[0]).min(b[2] - b[0])
        && a[3].min(b[3]) - a[1].max(b[1]) > 0.5 * (a[3] - a[1]).min(b[3] - b[1])
}

/// A raised paper tone with sparse highlights can contain light-on-dark text.
fn bright_text_raster(gray: &GrayImage) -> Option<GrayImage> {
    let mut histogram = [0usize; 256];
    for pixel in gray.pixels() {
        histogram[pixel[0] as usize] += 1;
    }
    let percentile = |rank| {
        let mut count = 0;
        histogram
            .iter()
            .position(|n| {
                count += n;
                count > rank
            })
            .unwrap_or(255)
    };
    let paper = percentile(gray.len() / 2);
    let white = percentile(gray.len() * 99 / 100);
    if paper >= 235 || white < paper + 15 {
        return None;
    }
    let floor = paper + 8;
    let range = (white - floor).max(8);
    Some(GrayImage::from_fn(gray.width(), gray.height(), |x, y| {
        let ink = (gray.get_pixel(x, y)[0] as usize).saturating_sub(floor);
        image::Luma([255 - (ink * 255 / range).min(255) as u8])
    }))
}

#[test]
fn script_retry_requires_a_plausible_arabic_number() {
    let original = ("Y9".into(), 0.9);
    let number = ("١٩".into(), 0.7);
    assert_eq!(
        select_arabic_number(
            original.clone(),
            [Some(number.clone()), Some(("۱۹".into(), 0.6))]
        ),
        (number.clone(), true)
    );
    assert_eq!(
        select_arabic_number(original.clone(), [Some(number.clone()), None]),
        (number, false)
    );
    assert_eq!(
        select_arabic_number(
            original.clone(),
            [Some(("١٩".into(), 0.4)), Some(("١٩A".into(), 0.9))]
        ),
        (original, false)
    );
    assert_eq!(
        select_arabic_number(("١٩".into(), 0.8), [Some(("١٨".into(), 0.82)), None]),
        (("١٩".into(), 0.8), false)
    );
}

#[test]
fn bright_text_raster_ignores_white_paper_and_preserves_highlights() {
    assert!(bright_text_raster(&GrayImage::from_pixel(10, 10, image::Luma([255]))).is_none());
    let mut paper = GrayImage::from_pixel(10, 10, image::Luma([200]));
    for x in 0..3 {
        paper.put_pixel(x, 0, image::Luma([230]));
    }
    paper.put_pixel(5, 5, image::Luma([40]));
    let ink = bright_text_raster(&paper).unwrap();
    assert_eq!(ink.get_pixel(0, 0)[0], 0);
    assert_eq!(ink.get_pixel(5, 5)[0], 255);
    assert_eq!(ink.get_pixel(9, 9)[0], 255);
}

#[test]
fn quarter_turns_keep_boxes_in_the_original_pdf_coordinates() {
    let dimensions = (140.0, 200.0);
    assert_eq!(
        restore_bounds([160.0, 10.0, 180.0, 30.0], 1, dimensions),
        [10.0, 20.0, 30.0, 40.0]
    );
    assert_eq!(
        restore_bounds([110.0, 160.0, 130.0, 180.0], 2, dimensions),
        [10.0, 20.0, 30.0, 40.0]
    );
    assert_eq!(
        restore_bounds([20.0, 110.0, 40.0, 130.0], 3, dimensions),
        [10.0, 20.0, 30.0, 40.0]
    );
}

fn load_reader<'a>(
    readers: &'a mut HashMap<&'static str, (LineReader, Vec<char>)>,
    models: &Path,
    stem: &'static str,
) -> NativeResult<&'a mut (LineReader, Vec<char>)> {
    use std::collections::hash_map::Entry;
    #[derive(Deserialize)]
    struct Metadata {
        vocab: serde_json::Value,
    }
    #[derive(Deserialize)]
    struct Vocabulary {
        chars: Vec<char>,
        blank: i64,
    }
    Ok(match readers.entry(stem) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => {
            let metadata: Metadata =
                serde_json::from_slice(&fs::read(models.join(format!("meta{stem}.json")))?)?;
            let vocab: Vocabulary = match metadata.vocab {
                serde_json::Value::String(json) => serde_json::from_str(&json)?,
                value => serde_json::from_value(value)?,
            };
            if vocab.blank != 0 || vocab.chars.is_empty() {
                return Err("unsupported Myna alphabet".into());
            }
            let reader = LineReader::load(models, &format!("rec_topk{stem}.onnx"))?;
            entry.insert((reader, vocab.chars))
        }
    })
}

fn refine(
    session: &mut Session,
    gray: &GrayImage,
    line: &mut detector::DetectedLine,
) -> NativeResult<()> {
    let strip = crop::line_ink(gray, &line.centre, line.height * 1.6)?;
    let patch = strip.resize(48);
    let width = patch.width.min(320);
    let start = (patch.width - width) / 2;
    let input: Vec<_> = patch
        .ink
        .chunks_exact(patch.width)
        .flat_map(|row| {
            row[start..start + width]
                .iter()
                .map(|value| (value.clamp(0.0, 1.0) * 255.0).round_ties_even() / 255.0)
        })
        .collect();
    let out = session.run(ort::inputs![
        "x" => Tensor::from_array(([1, 1, 48, width], input))?,
        "w" => Tensor::from_array(([1], vec![width as i64]))?,
    ])?;
    let (shape, values) = out
        .get("out")
        .ok_or("Missing Myna font geometry")?
        .try_extract_tensor::<f32>()?;
    if shape.as_ref() != [1, 2] || !values.iter().all(|value| value.is_finite()) {
        return Err("Invalid Myna font geometry".into());
    }
    let dy = values[1].clamp(-0.5, 0.5) * line.height;
    for point in &mut line.centre {
        point[1] += dy;
    }
    line.height *= values[0].clamp(-0.7, 0.7).exp();
    Ok(())
}

fn classify<const N: usize>(
    session: &mut Session,
    line: &LineCrop,
    max_width: usize,
    multiple_windows: bool,
) -> NativeResult<[f32; N]> {
    let starts = if multiple_windows && line.width > max_width * 3 / 2 {
        [0, line.width / 2 - max_width / 2]
    } else {
        [0, 0]
    };
    let windows = &starts[..if starts[1] == 0 { 1 } else { 2 }];
    let width = line.width.min(max_width);
    let padded_w = width.next_multiple_of(8);
    let mut padded = vec![0.0; windows.len() * 32 * padded_w];
    for (&start, window) in windows.iter().zip(padded.chunks_exact_mut(32 * padded_w)) {
        for (src, dst) in line
            .ink
            .chunks_exact(line.width)
            .zip(window.chunks_exact_mut(padded_w))
        {
            dst[..width].copy_from_slice(&src[start..start + width]);
        }
    }
    let output = session.run(ort::inputs![
        "x" => Tensor::from_array(([windows.len(), 1, 32, padded_w], padded))?,
        "widths" => Tensor::from_array(([windows.len()], vec![width as i64; windows.len()]))?,
    ])?;
    let (shape, logits) = output
        .get("logits")
        .ok_or("Myna router returned no logits")?
        .try_extract_tensor::<f32>()?;
    if shape.as_ref() != [windows.len() as i64, N as i64]
        || !logits.iter().all(|value| value.is_finite())
    {
        return Err("invalid Myna router output".into());
    }
    let mut combined = [0.0; N];
    for window in logits.chunks_exact(N) {
        let max = window.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let sum = window.iter().map(|&value| (value - max).exp()).sum::<f32>();
        for (result, &value) in combined.iter_mut().zip(window) {
            *result += (value - max).exp() / (sum * windows.len() as f32);
        }
    }
    Ok(combined)
}

fn orientation_score(
    session: &mut Session,
    gray: &GrayImage,
    detection: &Detection,
) -> NativeResult<f32> {
    let (lines, scale) = detection;
    let width = |line: &detector::DetectedLine| line.centre.last().unwrap()[0] - line.centre[0][0];
    let mut longest: Vec<_> = lines.iter().collect();
    longest.sort_by(|a, b| width(b).total_cmp(&width(a)));
    let mut sum = 0.0;
    let mut weights = 0.0;
    for line in longest.into_iter().take(8) {
        let points: Vec<_> = line
            .centre
            .iter()
            .map(|&[x, y]| [x / scale, y / scale])
            .collect();
        let crop = crop::line_ink(gray, &points, line.height / scale)?.resize(32);
        let probability = classify::<3>(session, &crop, 384, false)?[0];
        sum += probability * crop.width as f32;
        weights += crop.width as f32;
    }
    Ok(sum / weights.max(1.0))
}

fn restore_bounds(
    [x0, y0, x1, y1]: [f32; 4],
    rotation: u8,
    (width, height): (f32, f32),
) -> [f32; 4] {
    match rotation {
        1 => [y0, height - x1, y1, height - x0],
        2 => [width - x1, height - y1, width - x0, height - y0],
        3 => [width - y1, x0, width - y0, x1],
        _ => [x0, y0, x1, y1],
    }
}

fn page_slope(lines: &[detector::DetectedLine], width: f32) -> f32 {
    let mut slopes: Vec<_> = lines
        .iter()
        .filter_map(|line| {
            let [x0, y0] = *line.centre.first()?;
            let [x1, y1] = *line.centre.last()?;
            let span = x1 - x0;
            (span >= width * 0.2).then(|| (y1 - y0) / span)
        })
        .collect();
    if slopes.len() < 3 {
        return 0.0;
    }
    slopes.sort_by(f32::total_cmp);
    let median = slopes[slopes.len() / 2];
    let agreeing = slopes
        .iter()
        .filter(|&&slope| (slope - median).abs() <= 0.02);
    if (0.02..=0.25).contains(&median.abs()) && agreeing.count() * 3 >= slopes.len() * 2 {
        median
    } else {
        0.0
    }
}

fn line_bounds(line: &detector::DetectedLine, slope: f32) -> [f32; 4] {
    let mut result = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for &[x, y] in &line.centre {
        let y = y - x * slope;
        result[0] = result[0].min(x);
        result[1] = result[1].min(y - line.height * 0.5);
        result[2] = result[2].max(x);
        result[3] = result[3].max(y + line.height * 0.5);
    }
    result
}

// Mask each painted text run before detection. A merged PDF.js line can span
// image text between its native runs, so its enclosing box is too broad.
fn mask_native_runs(gray: &GrayImage, page: &PageTextLayer) -> GrayImage {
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
fn recover_wrap_hyphens(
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

fn remove_contained_ltr_fragments(lines: Vec<Line>) -> Vec<Line> {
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
fn ordered_native_lines(page: &PageTextLayer) -> Vec<Line> {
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

// Myna's class labels emit RTL in drawing order. Reorder runs while
// preserving digit order, then compose syllables and combining characters.
fn logical_text(text: &str) -> String {
    let bidi = CodePointMapData::<BidiClass>::new();
    let chars: Vec<_> = text.chars().collect();
    let mut dir: Vec<_> = chars
        .iter()
        .map(|&c| match bidi.get(c) {
            BidiClass::RightToLeft | BidiClass::ArabicLetter => 1,
            BidiClass::LeftToRight | BidiClass::EuropeanNumber | BidiClass::ArabicNumber => -1,
            _ => 0,
        })
        .collect();
    let text = if !dir.contains(&1) {
        text.to_owned()
    } else {
        let mut start = 0;
        while start < dir.len() {
            if dir[start] != 0 {
                start += 1;
                continue;
            }
            let end = start + dir[start..].iter().take_while(|&&v| v == 0).count();
            let d = if start > 0 && dir[start - 1] == -1 && dir.get(end) == Some(&-1) {
                -1
            } else {
                1
            };
            dir[start..end].fill(d);
            start = end;
        }
        let mut output = String::new();
        let mut end = chars.len();
        while end > 0 {
            let d = dir[end - 1];
            let start = end - dir[..end].iter().rev().take_while(|&&v| v == d).count();
            if d == 1 {
                output.extend(chars[start..end].iter().rev());
            } else {
                output.extend(chars[start..end].iter());
            }
            end = start;
        }
        output
    };
    icu_normalizer::ComposingNormalizer::new_nfc()
        .normalize(&text)
        .into_owned()
}
