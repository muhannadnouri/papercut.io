// SPDX-License-Identifier: Apache-2.0
//! LineNet2 map decoding. Geometry follows Myna 1.0.0's fallback detector
//! (`myna_ocr/detect.py`), with four-connected centre bands and row hysteresis.

#[derive(Debug, serde::Deserialize)]
pub(super) struct DetectedLine {
    pub(super) centre: Vec<[f32; 2]>,
    pub(super) height: f32,
    pub(super) score: f32,
}

pub(super) fn decode(
    maps: &[f32],
    height: usize,
    width: usize,
) -> Result<Vec<DetectedLine>, &'static str> {
    let points = height * width;
    let (logits, geometry) = maps.split_at(points);
    let (offset, log_height) = geometry.split_at(points);
    // The upstream uses sigmoid(logit) > threshold. A row run continues
    // below 0.5 when the run contains a seed and stays above 0.3.
    let prob: Vec<_> = logits
        .iter()
        .map(|logit| 1.0 / (1.0 + (-logit).exp()))
        .collect();
    let mut mask = vec![false; points];
    for (row, mask) in prob.chunks_exact(width).zip(mask.chunks_exact_mut(width)) {
        let mut start = 0;
        for run in row.split(|&p| p <= 0.3) {
            if run.iter().any(|&p| p > 0.5) {
                mask[start..start + run.len()].fill(true);
            }
            start += run.len() + 1;
        }
    }

    let mut region = Vec::new();
    let mut lines = Vec::new();
    for start in 0..points {
        if !mask[start] {
            continue;
        }
        region.clear();
        visit(start, &mut mask, &mut region);
        let mut i = 0;
        while i < region.len() {
            let pixel = region[i];
            let x = pixel % width;
            if x > 0 {
                visit(pixel - 1, &mut mask, &mut region);
            }
            if x + 1 < width {
                visit(pixel + 1, &mut mask, &mut region);
            }
            if pixel >= width {
                visit(pixel - width, &mut mask, &mut region);
            }
            if pixel + width < points {
                visit(pixel + width, &mut mask, &mut region);
            }
            i += 1;
        }
        if region.len() >= 3 {
            lines.push(interpolate(&region, &prob, offset, log_height, width)?);
        }
    }
    Ok(join_fragments(lines))
}

fn visit(pixel: usize, mask: &mut [bool], region: &mut Vec<usize>) {
    if std::mem::take(&mut mask[pixel]) {
        region.push(pixel);
    }
}

fn interpolate(
    region: &[usize],
    probability: &[f32],
    offset: &[f32],
    log_height: &[f32],
    width: usize,
) -> Result<DetectedLine, &'static str> {
    let mut heights: Vec<_> = region.iter().map(|&i| log_height[i].exp()).collect();
    heights.sort_unstable_by(f32::total_cmp);
    let rank = (heights.len() - 1) as f32 * 0.6;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    let height = heights[lo] + (heights[hi] - heights[lo]) * rank.fract();
    let x_of = |i| (i % width) as f64 * 2.0 + 1.0;
    let x_min = region
        .iter()
        .map(|&i| x_of(i))
        .fold(f64::INFINITY, f64::min);
    let x_max = region
        .iter()
        .map(|&i| x_of(i))
        .fold(f64::NEG_INFINITY, f64::max);
    let span = x_max - x_min;
    let count = (span / (height as f64 * 0.5).max(4.0))
        .round_ties_even()
        .max(1.0) as usize;
    let mut bins = vec![(Vec::new(), Vec::new()); count];
    for &i in region {
        let x = x_of(i);
        let y = (i / width) as f64 * 2.0 + 1.0 + (offset[i] * log_height[i].exp()) as f64;
        if !y.is_finite() || !height.is_finite() || height <= 0.0 {
            return Err("invalid Myna detector geometry");
        }
        let bin = (((x - x_min) / span.max(0.001) * count as f64) as usize).min(count - 1);
        bins[bin].0.push(x);
        bins[bin].1.push(y);
    }
    let points: Vec<_> = bins
        .into_iter()
        .filter_map(|(mut x, mut y)| {
            (!x.is_empty()).then(|| [median(&mut x) as f32, median(&mut y) as f32])
        })
        .collect();
    let extend = height as f64 * 0.15 + 1.0;
    let mut centre = Vec::with_capacity(points.len() + 2);
    centre.push([(x_min - extend) as f32, points[0][1]]);
    centre.extend(points.iter().copied());
    for (i, window) in points.windows(3).enumerate() {
        let [a, b, c] = [window[0], window[1], window[2]];
        centre[i + 2][1] = a[1].min(b[1]).max(a[1].max(b[1]).min(c[1]));
    }
    centre.push([(x_max + extend) as f32, points.last().unwrap()[1]]);
    let score = region.iter().map(|&i| probability[i] as f64).sum::<f64>() / region.len() as f64;
    Ok(DetectedLine {
        centre,
        height,
        score: score as f32,
    })
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    (values[(values.len() - 1) / 2] + values[values.len() / 2]) * 0.5
}

fn join_fragments(mut lines: Vec<DetectedLine>) -> Vec<DetectedLine> {
    lines.sort_by(|a, b| a.centre[0][0].total_cmp(&b.centre[0][0]));
    let mut suffix_height = vec![0.0; lines.len() + 1];
    for (i, line) in lines.iter().enumerate().rev() {
        suffix_height[i] = line.height.max(suffix_height[i + 1]);
    }
    let mut lines: Vec<_> = lines.into_iter().map(Some).collect();
    let mut joined = Vec::new();
    for i in 0..lines.len() {
        let Some(mut line) = lines[i].take() else {
            continue;
        };
        loop {
            let [end_x, end_y] = *line.centre.last().unwrap();
            let mut closest = None;
            for (j, other) in lines.iter().enumerate().skip(i + 1) {
                let Some(other) = other else { continue };
                let [start_x, start_y] = other.centre[0];
                let gap = start_x - end_x;
                if gap > line.height.max(suffix_height[j]) * (1.0 + 1e-6) + 1e-6 {
                    break;
                }
                let height = line.height.max(other.height);
                if (-0.5 * height..=height).contains(&gap)
                    && (line.height - other.height).abs() <= 0.35 * height
                    && (start_y - end_y).abs() <= 0.3 * height
                    && closest.is_none_or(|(best_gap, _)| gap < best_gap)
                {
                    closest = Some((gap, j));
                }
            }
            let Some((_, index)) = closest else { break };
            let other = lines[index].take().unwrap();
            let left_width = end_x - line.centre[0][0];
            let right_width = other.centre.last().unwrap()[0] - other.centre[0][0];
            let span = (left_width + right_width).max(0.001);
            line.height = (line.height * left_width + other.height * right_width) / span;
            line.score = (line.score * left_width + other.score * right_width) / span;
            line.centre.extend(other.centre);
        }
        joined.push(line);
    }
    joined
}
