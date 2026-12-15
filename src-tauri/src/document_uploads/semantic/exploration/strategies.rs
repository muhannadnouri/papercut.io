use super::{
    clustering::Distances, labels::Labels, Candidate, Exploration, Group, UnavailableReason,
    MAX_TOPICS,
};

#[cfg(all(test, feature = "experimental-search-embeddings-core"))]
fn close_neighbors(
    candidates: &[Candidate<'_>],
    query: &str,
) -> Result<Exploration, UnavailableReason> {
    let labels = Labels::new(candidates, query);
    let supported = labels.query_documents();
    if supported.count_ones() < 2 {
        return Err(UnavailableReason::NoQueryEvidence);
    }
    neighbor_groups(
        candidates,
        &labels,
        |_, _| true,
        |i, j| {
            let pair = (1 << i) | (1 << j);
            supported & pair == pair
        },
        |_| true,
    )
}

pub(super) fn anchored_neighbors(
    candidates: &[Candidate<'_>],
    query: &str,
    record_rank_rejected: impl FnMut([usize; 2]),
) -> Result<Exploration, UnavailableReason> {
    anchored_neighbors_in_window(candidates, query, 3, 8, record_rank_rejected)
}

fn anchored_neighbors_in_window(
    candidates: &[Candidate<'_>],
    query: &str,
    first_limit: usize,
    second_limit: usize,
    mut record_rank_rejected: impl FnMut([usize; 2]),
) -> Result<Exploration, UnavailableReason> {
    let labels = Labels::new(candidates, query);
    let anchors = labels.query_anchors();
    if !labels.corroborates_query() {
        return Err(UnavailableReason::NoQueryEvidence);
    }
    // Anchor each pair on a highly ranked card, with a query term that is
    // grounded in both passages. A term elsewhere in Results is insufficient.
    neighbor_groups(
        candidates,
        &labels,
        |first, second| {
            let eligible = first < first_limit && second < second_limit;
            if !eligible {
                record_rank_rejected([first, second]);
            }
            eligible
        },
        |first, second| {
            let pair = (1 << first) | (1 << second);
            anchors.iter().any(|anchor| anchor & pair == pair)
        },
        |label| {
            label
                .to_lowercase()
                .split_whitespace()
                .all(super::labels::topic_word)
        },
    )
}

fn neighbor_groups(
    candidates: &[Candidate<'_>],
    labels: &Labels<'_>,
    mut rank_eligible: impl FnMut(usize, usize) -> bool,
    has_query_support: impl Fn(usize, usize) -> bool,
    informative: impl Fn(&str) -> bool,
) -> Result<Exploration, UnavailableReason> {
    let distances = Distances::new(candidates).ok_or(UnavailableReason::InvalidInput)?;
    let closest: Vec<_> = (0..candidates.len())
        .map(|member| {
            (0..candidates.len())
                .filter(|&other| member != other)
                .min_by(|&left, &right| {
                    distances
                        .get(member, left)
                        .total_cmp(&distances.get(member, right))
                })
        })
        .collect();
    let mut groups: Vec<Group> = Vec::new();
    let mut has_reciprocal_pair = false;
    let mut has_rank_eligible_pair = false;
    let mut has_supported_pair = false;
    for (first, &second) in closest.iter().enumerate() {
        let Some(second) = second else { continue };
        if first >= second || closest[second] != Some(first) {
            continue;
        }
        has_reciprocal_pair = true;
        if !rank_eligible(first, second) {
            continue;
        }
        has_rank_eligible_pair = true;
        if !has_query_support(first, second) {
            continue;
        }
        has_supported_pair = true;
        let indices = vec![first, second];
        if let Some(label) = labels
            .best(&indices, groups.iter().map(|group| group.label.as_str()))
            .filter(|label| informative(label))
        {
            groups.push(Group {
                id: first,
                label: label.to_owned(),
                result_indices: indices,
            });
            if groups.len() == MAX_TOPICS {
                break;
            }
        }
    }
    // Report the first stage that eliminated every remaining pair.
    if !has_reciprocal_pair {
        return Err(UnavailableReason::NoReciprocalPairs);
    }
    if !has_rank_eligible_pair {
        return Err(UnavailableReason::NoRankEligiblePairs);
    }
    if !has_supported_pair {
        return Err(UnavailableReason::NoSharedQueryTerm);
    }
    finish(candidates.len(), groups)
}

#[cfg(all(test, feature = "experimental-search-embeddings-core"))]
fn recurring_phrases(
    candidates: &[Candidate<'_>],
    query: &str,
) -> Result<Exploration, UnavailableReason> {
    let labels = Labels::new(candidates, query);
    let supported = labels.query_documents();
    if supported.count_ones() < 2 {
        return Err(UnavailableReason::NoQueryEvidence);
    }
    ranked_phrases(candidates.len(), labels.recurring(supported))
}

#[cfg(all(test, feature = "experimental-search-embeddings-core"))]
fn anchored_phrases(
    candidates: &[Candidate<'_>],
    query: &str,
) -> Result<Exploration, UnavailableReason> {
    let labels = Labels::new(candidates, query);
    if !labels.corroborates_query() {
        return Err(UnavailableReason::NoQueryEvidence);
    }
    ranked_phrases(candidates.len(), labels.anchored(8))
}

#[cfg(all(test, feature = "experimental-search-embeddings-core"))]
fn ranked_phrases<'a>(
    count: usize,
    proposals: impl Iterator<Item = (&'a str, &'a str, u64)>,
) -> Result<Exploration, UnavailableReason> {
    let mut phrases: Vec<_> = proposals
        .map(|(key, display, members)| {
            let score: f64 = (0..count)
                .filter(|index| members & (1 << index) != 0)
                .map(|index| 1.0 / (index + 1) as f64)
                .sum();
            (score, key, display, members)
        })
        .collect();
    phrases.sort_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then_with(|| right.1.len().cmp(&left.1.len()))
            .then_with(|| left.1.cmp(right.1))
    });
    let mut groups = Vec::new();
    let mut claimed = 0;
    for (_, _, label, members) in phrases {
        if members & claimed != 0 {
            continue;
        }
        let indices: Vec<_> = (0..count)
            .filter(|index| members & (1 << index) != 0)
            .collect();
        groups.push(Group {
            id: indices[0],
            label: label.to_owned(),
            result_indices: indices,
        });
        claimed |= members;
        if groups.len() == MAX_TOPICS {
            break;
        }
    }
    finish(count, groups)
}

fn finish(count: usize, mut groups: Vec<Group>) -> Result<Exploration, UnavailableReason> {
    if groups.is_empty() {
        return Err(UnavailableReason::InsufficientLabeledGroups);
    }
    groups.sort_unstable_by_key(|group| group.id);
    let assigned = groups
        .iter()
        .flat_map(|group| &group.result_indices)
        .fold(0u64, |bits, &i| bits | (1 << i));
    Ok(Exploration {
        groups,
        ungrouped_result_indices: (0..count).filter(|i| assigned & (1 << i) == 0).collect(),
    })
}

#[cfg(test)]
#[test]
fn neighbor_search_reports_an_input_with_no_possible_pair() {
    let candidates = [Candidate {
        vector: &[1.0],
        text: "One passage.",
        heading: None,
    }];
    let labels = Labels::new(&candidates, "");
    assert_eq!(
        neighbor_groups(&candidates, &labels, |_, _| true, |_, _| true, |_| true),
        Err(UnavailableReason::NoReciprocalPairs)
    );
}

#[cfg(all(test, feature = "experimental-search-embeddings-core"))]
pub(in crate::document_uploads::semantic) fn compare(
    candidates: &[Candidate<'_>],
    query: &str,
) -> serde_json::Value {
    let rank_windows =
        [(3, 8), (3, 12), (5, 12), (5, 16), (8, 20), (50, 50)].map(|(first, second)| {
            serde_json::json!({
                "first": first,
                "second": second,
                "outcome": anchored_neighbors_in_window(candidates, query, first, second, |_| {})
            })
        });
    serde_json::json!({
        "hierarchical": super::build_hierarchical(candidates, query),
        "neighbors": close_neighbors(candidates, query),
        "phrases": recurring_phrases(candidates, query),
        "anchored": anchored_phrases(candidates, query),
        "anchoredNeighbors": anchored_neighbors(candidates, query, |_| {}),
        "rankWindows": rank_windows,
    })
}
