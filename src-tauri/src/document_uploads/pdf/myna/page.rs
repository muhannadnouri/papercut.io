// SPDX-License-Identifier: Apache-2.0
//! Compose the native detector and readers over the same raster and PDF text
//! that the app already prepares. Keep this path behind the parity test until
//! its end-to-end quality can be compared with the full upstream worker.

use super::super::PageTextLayer;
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
        let recovered = match visibility {
            TextVisibility::None | TextVisibility::Visible => ordered_native_lines(native),
            TextVisibility::Hidden => Vec::new(),
            TextVisibility::Mixed => {
                return Err("Mixed PDF text must be mapped to visible runs first".into())
            }
        };
        let masked = (!recovered.is_empty()).then(|| mask_native_runs(gray, native));
        let gray = masked.as_ref().unwrap_or(gray);
        check()?;
        let initial = self.detect(gray)?;
        check()?;
        let (rotation, rotated, (mut lines, scale)) = if recovered.is_empty() {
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
        lines.sort_by(|a, b| {
            let a = line_bounds(a, 0.0);
            let b = line_bounds(b, 0.0);
            a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0]))
        });
        let mut new = Vec::new();
        let mut needs_review = false;
        for mut line in lines {
            check()?;
            line.height /= scale;
            for point in &mut line.centre {
                point[0] /= scale;
                point[1] /= scale;
            }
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
            let (text, confidence) = result;
            if !text.trim().is_empty() && confidence >= 0.3 {
                new.push(Line {
                    text: text.trim().into(),
                    bounds,
                    layout_bounds,
                    source: "ocr",
                    styles: Vec::new(),
                });
            } else {
                needs_review = true;
            }
        }
        let new = remove_contained_ltr_fragments(new);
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
        let x0 = (x * sx).floor().clamp(0.0, gray.width() as f32) as usize;
        let x1 = ((x + w) * sx).ceil().clamp(0.0, gray.width() as f32) as usize;
        let y0 = (y * sy).floor().clamp(0.0, gray.height() as f32) as usize;
        let y1 = ((y + 1.2 * h) * sy).ceil().clamp(0.0, gray.height() as f32) as usize;
        for row in masked.chunks_exact_mut(stride).take(y1).skip(y0) {
            row[x0..x1].fill(255);
        }
    }
    masked
}

#[test]
fn preserves_pixels_between_painted_runs_on_the_same_line() {
    use crate::document_uploads::pdf::page_text::PageTextBlock;
    let native = PageTextLayer {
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

fn ordered_native_lines(page: &PageTextLayer) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut continues = false;
    for block in &page.blocks {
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
        if let Some(last) = lines.last_mut().filter(|_| continues) {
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
            });
        }
        continues = !block.text.ends_with('\n');
    }
    lines.retain_mut(|line| {
        super::super::page_text::trim_text_styles(&line.text, &mut line.styles);
        line.text = line.text.trim().into();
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
