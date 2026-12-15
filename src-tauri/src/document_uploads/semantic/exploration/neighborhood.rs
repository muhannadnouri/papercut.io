use super::{clustering::Distances, Candidate};

pub(in crate::document_uploads::semantic) const MIN_NEIGHBORHOOD_RESULTS: usize = 3;
const MAX_NEIGHBORS: usize = 5;
// A pair must be closer than a typical match for either passage. This
// provisional cutoff is relative to this result set's distance distribution.
const DISTANCE_FRACTION: f64 = 0.8;

pub(in crate::document_uploads::semantic) fn neighborhoods(
    candidates: &[Candidate<'_>],
) -> Option<Vec<Vec<usize>>> {
    let count = candidates.len();
    if count < MIN_NEIGHBORHOOD_RESULTS {
        return None;
    }
    let distances = Distances::new(candidates)?;
    let ordered: Vec<Vec<_>> = (0..count)
        .map(|anchor| {
            let mut neighbors: Vec<_> = (0..count)
                .filter(|&other| anchor != other)
                .map(|other| (distances.get(anchor, other), other))
                .collect();
            neighbors.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            neighbors
        })
        .collect();
    let typical: Vec<_> = ordered.iter().map(|row| row[row.len() / 2].0).collect();
    let map: Vec<Vec<usize>> = ordered
        .into_iter()
        .enumerate()
        .map(|(anchor, neighbors)| {
            neighbors
                .into_iter()
                .filter(|&(distance, other)| {
                    distance + 1e-9 < DISTANCE_FRACTION * typical[anchor].min(typical[other])
                        && candidates[anchor].text.trim() != candidates[other].text.trim()
                })
                .take(MAX_NEIGHBORS)
                .map(|(_, index)| index)
                .collect()
        })
        .collect();
    map.iter().any(|row| !row.is_empty()).then_some(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate<'a>(vector: &'a [f32], text: &'a str) -> Candidate<'a> {
        Candidate {
            vector,
            text,
            heading: None,
        }
    }

    #[test]
    fn links_distinct_passages_without_requiring_a_shared_label() {
        let data = [
            candidate(&[1.0, 0.0], "The server checks whether its copy changed."),
            candidate(&[0.96, 0.28], "Un code 304 autorise la réutilisation."),
            candidate(&[-1.0, 0.0], "Plant seeds after the last frost."),
        ];
        assert_eq!(neighborhoods(&data), Some(vec![vec![1], vec![0], vec![]]));
        assert_eq!(neighborhoods(&data[..2]), None);
    }

    #[test]
    fn rejects_duplicate_text_and_indistinguishable_or_invalid_vectors() {
        let a = candidate(&[1.0, 0.0], "Copied text");
        let b = candidate(&[1.0, 0.0], " Copied text ");
        let c = candidate(&[0.0, 1.0], "Another subject");
        assert_eq!(neighborhoods(&[a, b, c]), None);
        let e = candidate(&[1.0, 0.0], "Different text");
        let f = candidate(&[1.0, 0.0], "Third text");
        let g = candidate(&[1.0, 0.0], "Fourth text");
        assert_eq!(neighborhoods(&[e, f, g]), None);
        let h = candidate(&[f32::NAN, 0.0], "Invalid");
        assert_eq!(
            neighborhoods(&[h, candidate(&[1.0], "A"), candidate(&[1.0], "B")]),
            None
        );
    }

    #[test]
    fn bounds_links_and_resolves_equal_distances_by_rank() {
        let texts: Vec<_> = (0..50).map(|index| index.to_string()).collect();
        let data: Vec<_> = texts
            .iter()
            .enumerate()
            .map(|(index, text)| candidate(if index < 8 { &[1.0, 0.0] } else { &[0.0, 1.0] }, text))
            .collect();
        let result = neighborhoods(&data).unwrap();
        assert_eq!(result.len(), 50);
        assert_eq!(result[0], [1, 2, 3, 4, 5]);
        assert_eq!(result[1], [0, 2, 3, 4, 5]);
        assert!(result[8..].iter().all(Vec::is_empty));
    }
}
