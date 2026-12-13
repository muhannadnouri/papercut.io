use super::{Candidate, MAX_RESULTS, MAX_TOPICS};
use kodama::{linkage, Method};

pub(super) struct Distances {
    count: usize,
    // Row-major upper triangle without the diagonal, as required by Kodama.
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

/// Prefer a well-separated cut that explains much of the ranked result set.
/// Score each member against its closest other non-singleton topic. Charging
/// zero for singletons prevents a tidy split of only a few results from winning.
pub(super) fn select(distances: &Distances) -> Option<Vec<Vec<usize>>> {
    let count = distances.count;
    let mut buffer = distances.values.clone();
    let dendrogram = linkage(&mut buffer, count, Method::Average);
    let mut members: Vec<_> = (0..count).map(|index| vec![index]).collect();
    let mut best: Option<(f64, Vec<Vec<usize>>)> = None;

    for steps in dendrogram.steps().windows(2) {
        let merge = &steps[0];
        let mut merged = std::mem::take(&mut members[merge.cluster1]);
        merged.append(&mut members[merge.cluster2]);
        members.push(merged);
        // Splitting a plateau can turn equal-distance or duplicate observations
        // into arbitrary topics based only on merge order.
        if steps[1].dissimilarity - merge.dissimilarity <= 1e-12 {
            continue;
        }
        let topics: Vec<_> = members
            .iter()
            .filter(|topic| topic.len() >= 2)
            .map(Vec::as_slice)
            .collect();
        let coverage: usize = topics.iter().map(|topic| topic.len()).sum();
        if !(2..=MAX_TOPICS).contains(&topics.len()) || coverage * 2 < count {
            continue;
        }
        let Some(score) = cut_score(distances, &topics) else {
            continue;
        };
        if best.as_ref().is_none_or(|(top, previous)| {
            score > *top || (score == *top && topics.len() < previous.len())
        }) {
            let mut sorted: Vec<_> = topics.into_iter().map(<[usize]>::to_vec).collect();
            sorted.iter_mut().for_each(|topic| topic.sort_unstable());
            sorted.sort_unstable_by_key(|topic| topic[0]);
            best = Some((score, sorted));
        }
    }
    best.map(|(_, groups)| groups)
}

fn cut_score(distances: &Distances, topics: &[&[usize]]) -> Option<f64> {
    // Provisional relative cohesion floor for the controlled fixtures. Calibrate
    // on development queries before interpreting any score as useful to readers.
    const MIN_MEAN_SILHOUETTE: f64 = 0.35;
    let mut total = 0.0;
    for (index, topic) in topics.iter().enumerate() {
        let mut sum = 0.0;
        for &member in *topic {
            let within = topic
                .iter()
                .map(|&other| distances.get(member, other))
                .sum::<f64>()
                / (topic.len() - 1) as f64;
            let nearest = topics
                .iter()
                .enumerate()
                .filter(|&(other, _)| other != index)
                .map(|(_, other)| {
                    other
                        .iter()
                        .map(|&id| distances.get(member, id))
                        .sum::<f64>()
                        / other.len() as f64
                })
                .fold(f64::INFINITY, f64::min);
            let scale = within.max(nearest);
            if scale > 0.0 {
                sum += (nearest - within) / scale;
            }
        }
        if sum / (topic.len() as f64) < MIN_MEAN_SILHOUETTE {
            return None;
        }
        total += sum;
    }
    Some(total / distances.count as f64)
}

#[cfg(test)]
#[test]
fn average_linkage_weights_merges_by_member_count() {
    // Distances: AB=.1, AC=.3, AD=.8, BC=.5, BD=1, CD=1.4.
    // After AB, average linkage joins C at .4 and recomputes D against
    // all three leaves. Giving AB and C equal weight would instead give 1.15.
    let mut values = [0.1f64, 0.3, 0.8, 0.5, 1.0, 1.4];
    let dendrogram = linkage(&mut values, 4, Method::Average);
    let expected = [(0, 1, 0.1, 2), (2, 4, 0.4, 3), (3, 5, 3.2 / 3.0, 4)];
    assert_eq!(dendrogram.len(), expected.len());
    for (step, (left, right, distance, size)) in dendrogram.steps().iter().zip(expected) {
        assert_eq!(
            (step.cluster1, step.cluster2, step.size),
            (left, right, size)
        );
        assert!((step.dissimilarity - distance).abs() < 1e-12);
    }
}
