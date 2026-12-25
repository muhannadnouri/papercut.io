use super::{distances::Distances, Candidate};

pub(in crate::document_uploads::semantic) const MIN_NEIGHBORHOOD_RESULTS: usize = 3;
const MAX_NEIGHBORS: usize = 5;
// A pair must be closer than a typical match for either passage. This
// provisional cutoff is relative to this result set's distance distribution.
const DISTANCE_FRACTION: f64 = 0.8;

pub(in crate::document_uploads::semantic) struct Neighborhoods {
    pub rows: Vec<Vec<usize>>,
    pub excluded: Vec<usize>,
}

pub(in crate::document_uploads::semantic) fn neighborhoods(
    candidates: &[Candidate<'_>],
) -> Option<Neighborhoods> {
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
    let auxiliary: Vec<_> = candidates
        .iter()
        .map(|passage| {
            !passage.main_content
                || reference_label(passage.text)
                || passage.heading.is_some_and(reference_label)
        })
        .collect();
    let map: Vec<Vec<usize>> = ordered
        .into_iter()
        .enumerate()
        .map(|(anchor, neighbors)| {
            neighbors
                .into_iter()
                .filter(|&(distance, other)| {
                    !auxiliary[anchor]
                        && !auxiliary[other]
                        && distance + 1e-9 < DISTANCE_FRACTION * typical[anchor].min(typical[other])
                        && candidates[anchor].text.trim() != candidates[other].text.trim()
                })
                .take(MAX_NEIGHBORS)
                .map(|(_, index)| index)
                .collect()
        })
        .collect();
    map.iter()
        .any(|row| !row.is_empty())
        .then(|| Neighborhoods {
            rows: map,
            excluded: auxiliary
                .iter()
                .enumerate()
                .filter_map(|(index, &auxiliary)| auxiliary.then_some(index))
                .collect(),
        })
}

// Match standalone labels rather than words inside authored passages. These
// usually link on citation vocabulary and formatting shared across subjects.
fn reference_label(text: &str) -> bool {
    matches!(
        text.trim()
            .trim_end_matches([':', '：', '.'])
            .trim_end()
            .to_lowercase()
            .as_str(),
        "references"
            | "bibliography"
            | "مراجع"
            | "المراجع"
            | "المصادر والمراجع"
            | "referencias"
            | "bibliografía"
            | "références"
            | "bibliographie"
            | "संदर्भ"
            | "सन्दर्भ"
            | "riferimenti"
            | "bibliografia"
            | "referências"
            | "参考文献"
            | "参考资料"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate<'a>(vector: &'a [f32], text: &'a str) -> Candidate<'a> {
        Candidate {
            vector,
            text,
            heading: None,
            main_content: true,
        }
    }

    #[test]
    fn links_distinct_passages_without_requiring_a_shared_label() {
        let data = [
            candidate(&[1.0, 0.0], "The server checks whether its copy changed."),
            candidate(&[0.96, 0.28], "Un code 304 autorise la réutilisation."),
            candidate(&[-1.0, 0.0], "Plant seeds after the last frost."),
        ];
        assert_eq!(
            neighborhoods(&data).unwrap().rows,
            [vec![1], vec![0], vec![]]
        );
        assert!(neighborhoods(&data[..2]).is_none());
    }

    #[test]
    fn rejects_duplicate_text_and_indistinguishable_or_invalid_vectors() {
        let a = candidate(&[1.0, 0.0], "Copied text");
        let b = candidate(&[1.0, 0.0], " Copied text ");
        let c = candidate(&[0.0, 1.0], "Another subject");
        assert!(neighborhoods(&[a, b, c]).is_none());
        let e = candidate(&[1.0, 0.0], "Different text");
        let f = candidate(&[1.0, 0.0], "Third text");
        let g = candidate(&[1.0, 0.0], "Fourth text");
        assert!(neighborhoods(&[e, f, g]).is_none());
        let h = candidate(&[f32::NAN, 0.0], "Invalid");
        assert!(neighborhoods(&[h, candidate(&[1.0], "A"), candidate(&[1.0], "B")]).is_none());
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
        assert_eq!(result.rows.len(), 50);
        assert_eq!(result.rows[0], [1, 2, 3, 4, 5]);
        assert_eq!(result.rows[1], [0, 2, 3, 4, 5]);
        assert!(result.rows[8..].iter().all(Vec::is_empty));
    }

    #[test]
    fn bibliography_passages_cannot_be_links_or_bridges() {
        let mut heading = candidate(&[1.0, 0.0], "Citation to a database paper.");
        heading.heading = Some(" المراجع ");
        let data = [
            candidate(&[1.0, 0.0], "This passage references the prior experiment."),
            candidate(&[0.96, 0.28], "A second source describes the experiment."),
            heading,
            candidate(&[1.0, 0.0], "References:"),
            candidate(&[0.0, 1.0], "Different topic"),
            candidate(&[0.0, -1.0], "Another different topic"),
            candidate(&[-1.0, 0.0], "A third different topic"),
        ];
        let map = neighborhoods(&data).unwrap();
        assert_eq!(
            map.rows,
            vec![vec![1], vec![0], vec![], vec![], vec![], vec![], vec![]]
        );
        assert_eq!(map.excluded, [2, 3]);
    }
}
