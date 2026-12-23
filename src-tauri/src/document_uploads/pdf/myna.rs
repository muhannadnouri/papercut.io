//! Myna's pinned native OCR, using the app's ONNX Runtime and PDF text layer.

use ort::{session::Session, value::Tensor};
use std::{error::Error, path::Path};

mod commands;
mod crop;
mod detector;
mod layout;
mod models;
mod native_lines;
mod page;

pub(crate) use commands::*;
pub(super) use native_lines::recover_saved_grid;

type NativeResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

const MAX_DETECTOR_PIXELS: usize = 9_000_000;
const MAX_LINE_WIDTH: usize = 6_144;

fn cpu_session(model: &Path) -> NativeResult<Session> {
    crate::onnx_runtime::initialize()?;
    Ok(Session::builder()?
        .with_intra_threads(1)
        .map_err(|error| error.to_string())?
        .with_deterministic_compute(true)
        .map_err(|error| error.to_string())?
        .commit_from_file(model)?)
}

struct Detector(Session);

impl Detector {
    fn load(models: &Path) -> NativeResult<Self> {
        Ok(Self(cpu_session(&models.join("det.onnx"))?))
    }

    fn infer(&mut self, height: usize, width: usize, ink: Vec<f32>) -> NativeResult<Vec<f32>> {
        if height == 0
            || width == 0
            || height % 32 != 0
            || width % 32 != 0
            || height.checked_mul(width) != Some(ink.len())
            || ink.len() > MAX_DETECTOR_PIXELS
            || !valid_ink(&ink)
        {
            return Err("invalid Myna detector input".into());
        }
        let output = self.0.run(ort::inputs![
            "x" => Tensor::from_array(([1, 1, height, width], ink))?,
        ])?;
        let (shape, maps) = output
            .get("out")
            .ok_or("missing Myna detector maps")?
            .try_extract_tensor::<f32>()?;
        if shape.len() != 4
            || shape[0] != 1
            || shape[1] != 3
            || shape[2] != (height / 2) as i64
            || shape[3] != (width / 2) as i64
            || !maps.iter().all(|value| value.is_finite())
        {
            return Err("invalid Myna detector output".into());
        }
        Ok(maps.to_vec())
    }
}

/// A class emitted by CTC in crop coordinates. Script-specific conversion to
/// logical text uses these positions to keep glyphs aligned.
#[derive(Debug, serde::Deserialize)]
struct Glyph {
    class_id: i64,
    confidence: f32,
    #[cfg(test)]
    x: f64,
}

struct LineCrop {
    width: usize,
    ink: Vec<f32>,
}

struct LineReader {
    session: Session,
    height: usize,
    has_style: bool,
}

impl LineReader {
    fn load(models: &Path, graph: &str) -> NativeResult<Self> {
        let (height, has_style) = match graph {
            "rec_topk.onnx" => (32, false),
            "rec_topk_H.onnx" => (32, true),
            "rec_topk_C.onnx"
            | "rec_topk_C_k.onnx"
            | "rec_topk_W_wina.onnx"
            | "rec_topk_W_winb.onnx"
            | "rec_topk_W_woth.onnx"
            | "rec_topk_W_wsea.onnx" => (48, false),
            _ => return Err("unknown Myna line reader".into()),
        };
        Ok(Self {
            session: cpu_session(&models.join(graph))?,
            height,
            has_style,
        })
    }

    // Upstream groups crops by width in batches of at most eight. Use zero ink
    // padding and pass original widths to the reader for its valid frame counts.
    fn infer(&mut self, crops: &[LineCrop], styles: &[f32]) -> NativeResult<Vec<Vec<Glyph>>> {
        if crops.is_empty()
            || crops.len() > 8
            || crops.iter().any(|crop| {
                crop.width == 0
                    || crop.width > MAX_LINE_WIDTH
                    || crop.ink.len() != self.height * crop.width
                    // OpenCV interpolation can overshoot 1 by a few ulps.
                    || !crop.ink.iter().all(|value| (-1e-6..=1.0 + 1e-6).contains(value))
            })
            || self.has_style != !styles.is_empty()
            || (self.has_style && (styles.len() != crops.len() || !valid_ink(styles)))
        {
            return Err("invalid Myna reader batch".into());
        }
        let width = crops
            .iter()
            .map(|crop| crop.width)
            .max()
            .unwrap()
            .next_multiple_of(8);
        let mut padded = vec![0.0; crops.len() * self.height * width];
        for (crop, batch) in crops
            .iter()
            .zip(padded.chunks_exact_mut(self.height * width))
        {
            for (src, dst) in crop
                .ink
                .chunks_exact(crop.width)
                .zip(batch.chunks_exact_mut(width))
            {
                dst[..crop.width].copy_from_slice(src);
            }
        }
        let tensor = Tensor::from_array(([crops.len(), 1, self.height, width], padded))?;
        let widths = Tensor::from_array((
            [crops.len()],
            crops
                .iter()
                .map(|crop| crop.width as i64)
                .collect::<Vec<_>>(),
        ))?;
        let output = if self.has_style {
            self.session.run(ort::inputs![
                "x" => tensor,
                "widths" => widths,
                "style" => Tensor::from_array(([styles.len()], styles.to_vec()))?,
            ])?
        } else {
            self.session
                .run(ort::inputs!["x" => tensor, "widths" => widths])?
        };
        let (shape, ids) = output
            .get("ids")
            .ok_or("missing Myna class IDs")?
            .try_extract_tensor::<i64>()?;
        let (conf_shape, confidence) = output
            .get("conf")
            .ok_or("missing Myna confidences")?
            .try_extract_tensor::<f32>()?;
        let (length_shape, lengths) = output
            .get("lengths")
            .ok_or("missing Myna lengths")?
            .try_extract_tensor::<i64>()?;
        if shape.len() != 2
            || shape[0] != crops.len() as i64
            || shape[1] <= 0
            || shape != conf_shape
            || length_shape.as_ref() != [crops.len() as i64]
            || !valid_ink(confidence)
        {
            return Err("invalid Myna reader output".into());
        }
        let frames = shape[1] as usize;
        let frame_width = width as f64 / frames as f64;
        ids.chunks_exact(frames)
            .zip(confidence.chunks_exact(frames))
            .zip(lengths)
            .map(|((ids, confidence), &length)| {
                let length = usize::try_from(length)?;
                if length > frames || ids[..length].iter().any(|&class_id| class_id < 0) {
                    return Err("invalid Myna frame sequence".into());
                }
                Ok(collapse(&ids[..length], confidence, frame_width))
            })
            .collect()
    }
}

fn valid_ink(values: &[f32]) -> bool {
    values.iter().all(|value| (0.0..=1.0).contains(value))
}

fn collapse(ids: &[i64], confidence: &[f32], _frame_width: f64) -> Vec<Glyph> {
    ids.iter()
        .enumerate()
        .filter_map(|(frame, &class_id)| {
            // Blank (class zero) separates consecutive occurrences of a glyph.
            (class_id != 0 && (frame == 0 || ids[frame - 1] != class_id)).then(|| Glyph {
                class_id,
                confidence: confidence[frame],
                #[cfg(test)]
                x: (frame as f64 + 0.5) * _frame_width,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod reread;
