use super::{Candidate, MAX_RESULTS};

pub(super) struct Distances {
    count: usize,
    // Row-major upper triangle without the diagonal.
    values: Vec<f64>,
}

impl Distances {
    pub(super) fn new(candidates: &[Candidate<'_>]) -> Option<Self> {
        let count = candidates.len();
        let dimensions = candidates.first()?.vector.len();
        if count > MAX_RESULTS || !(1..=4096).contains(&dimensions) {
            return None;
        }
        let mut norms = Vec::with_capacity(count);
        for candidate in candidates {
            if candidate.vector.len() != dimensions {
                return None;
            }
            let norm = dot(candidate.vector, candidate.vector).sqrt();
            if !norm.is_finite() || (norm - 1.0).abs() > 1e-4 {
                return None;
            }
            norms.push(norm);
        }
        let mut values = Vec::with_capacity(count * (count - 1) / 2);
        for (i, left) in candidates.iter().enumerate() {
            for (j, right) in candidates.iter().enumerate().skip(i + 1) {
                let cosine = dot(left.vector, right.vector) / (norms[i] * norms[j]);
                values.push(1.0 - cosine.clamp(-1.0, 1.0));
            }
        }
        Some(Self { count, values })
    }

    pub(super) fn get(&self, left: usize, right: usize) -> f64 {
        if left == right {
            return 0.0;
        }
        let (i, j) = (left.min(right), left.max(right));
        self.values[i * (2 * self.count - i - 1) / 2 + j - i - 1]
    }
}

fn dot(left: &[f32], right: &[f32]) -> f64 {
    left.iter()
        .zip(right)
        .map(|(&a, &b)| f64::from(a) * f64::from(b))
        .sum()
}
