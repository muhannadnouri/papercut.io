use super::{
    clustering::Distances, labels::Labels, Candidate, Exploration, Group, RankPairCheck,
    RankRejectedPair, UnavailableReason, MAX_TOPICS,
};

const RELEVANCE_WINDOW: usize = 12;

pub(super) fn relevance_first(
    candidates: &[Candidate<'_>],
    query: &str,
) -> Result<Exploration, UnavailableReason> {
    let labels = Labels::new(candidates, query);
    let terms = labels.relevance_terms();
    if terms.is_empty() {
        return Err(UnavailableReason::NoQueryEvidence);
    }
    let coverage = |mask: u64| terms.iter().filter(|term| **term & mask != 0).count();
    let eligible: Vec<_> = (0..candidates.len().min(RELEVANCE_WINDOW))
        .filter(|&index| coverage(1 << index) > 0)
        .collect();
    // A pair may address one facet of a broad query. Check overall query
    // coverage before pairing so other well-supported facets stay eligible.
    let covered = eligible
        .iter()
        .fold(0u64, |mask, index| mask | (1 << index));
    if eligible.len() < 2 || coverage(covered) <= terms.len() / 2 {
        return Err(UnavailableReason::NoQueryEvidence);
    }
    let distances = Distances::new(candidates).ok_or(UnavailableReason::InvalidInput)?;
    let mut pairs = Vec::new();
    let pair_coverage = terms.len().div_ceil(2).min(3);
    for (offset, &first) in eligible.iter().enumerate() {
        for &second in &eligible[offset + 1..] {
            if coverage((1 << first) | (1 << second)) >= pair_coverage
                && candidates[first].text.trim() != candidates[second].text.trim()
            {
                pairs.push((distances.get(first, second), [first, second]));
            }
        }
    }
    // Compare cohesion within the query-supported pool, where absolute E5
    // distances otherwise move with the model and with the subject matter.
    pairs.sort_by(|(a_distance, a_pair), (b_distance, b_pair)| {
        a_distance
            .total_cmp(b_distance)
            .then_with(|| a_pair.cmp(b_pair))
    });
    let Some((median, _)) = pairs.get(pairs.len() / 2).copied() else {
        return Err(UnavailableReason::InsufficientLabeledGroups);
    };
    let mut groups: Vec<Group> = Vec::new();
    let mut assigned = 0u64;
    for (distance, indices @ [first, second]) in pairs {
        if distance > median {
            break;
        }
        let mask = (1 << first) | (1 << second);
        if assigned & mask != 0 {
            continue;
        }
        if let Some(label) = labels.best_where(
            &indices,
            groups.iter().map(|group| group.label.as_str()),
            super::labels::relevance_label,
        ) {
            groups.push(Group {
                id: first,
                label: label.to_owned(),
                result_indices: indices.to_vec(),
            });
            assigned |= mask;
            if groups.len() == MAX_TOPICS {
                break;
            }
        }
    }
    finish(candidates.len(), groups)
}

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
        candidates.len(),
        &reciprocal_pairs(candidates)?,
        &labels,
        |_| true,
        |[i, j]| {
            let pair = (1 << i) | (1 << j);
            supported & pair == pair
        },
        |_| true,
    )
}

pub(super) fn anchored_neighbors(
    candidates: &[Candidate<'_>],
    query: &str,
    rank_rejected: &mut Vec<RankRejectedPair>,
    mut allow_label_inspection: impl FnMut() -> bool,
) -> Result<Exploration, UnavailableReason> {
    anchored_neighbors_in_window(
        candidates,
        query,
        [3, 8],
        Some((rank_rejected, &mut allow_label_inspection)),
    )
}

fn anchored_neighbors_in_window(
    candidates: &[Candidate<'_>],
    query: &str,
    [first_limit, second_limit]: [usize; 2],
    inspection: Option<(&mut Vec<RankRejectedPair>, &mut dyn FnMut() -> bool)>,
) -> Result<Exploration, UnavailableReason> {
    let labels = Labels::new(candidates, query);
    let anchors = labels.query_anchors();
    if !labels.corroborates_query() {
        return Err(UnavailableReason::NoQueryEvidence);
    }
    let pairs = reciprocal_pairs(candidates)?;
    let rank_eligible = |[first, second]: [usize; 2]| first < first_limit && second < second_limit;
    let has_query_support = |[first, second]: [usize; 2]| {
        let pair = (1 << first) | (1 << second);
        anchors.iter().any(|anchor| anchor & pair == pair)
    };
    let informative = |label: &str| {
        label
            .to_lowercase()
            .split_whitespace()
            .all(super::labels::topic_word)
    };
    let outcome = neighbor_groups(
        candidates.len(),
        &pairs,
        &labels,
        rank_eligible,
        has_query_support,
        informative,
    );
    if let Some((rejected, allow_label_inspection)) = inspection {
        if pairs.iter().any(|&pair| !rank_eligible(pair)) {
            // Replay in rank order with a separate label set, as if the rank
            // window admitted every returned passage. The live groups are settled.
            let mut used = Vec::new();
            let mut can_check_labels = true;
            for pair in pairs {
                let check = if !has_query_support(pair) {
                    RankPairCheck::NoSharedTerm
                } else if !can_check_labels || !allow_label_inspection() {
                    can_check_labels = false;
                    RankPairCheck::LabelNotChecked
                } else if let Some(label) =
                    pair_label(&labels, &pair, used.iter().copied(), informative)
                {
                    if used.len() < MAX_TOPICS {
                        used.push(label);
                        RankPairCheck::Passes {
                            label: label.to_owned(),
                        }
                    } else {
                        RankPairCheck::GroupLimit {
                            label: label.to_owned(),
                        }
                    }
                } else {
                    RankPairCheck::NoLabel
                };
                if !rank_eligible(pair) {
                    rejected.push(RankRejectedPair {
                        result_indices: pair,
                        check,
                        query_terms: allow_label_inspection()
                            .then(|| labels.inspect_pair_terms(pair)),
                    });
                }
            }
        }
    }
    outcome
}

fn reciprocal_pairs(candidates: &[Candidate<'_>]) -> Result<Vec<[usize; 2]>, UnavailableReason> {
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
    Ok(closest
        .iter()
        .enumerate()
        .filter_map(|(first, &second)| {
            let second = second?;
            (first < second && closest[second] == Some(first)).then_some([first, second])
        })
        .collect())
}

fn pair_label<'a, 'b>(
    labels: &Labels<'a>,
    indices: &[usize; 2],
    used: impl Iterator<Item = &'b str>,
    informative: impl Fn(&str) -> bool,
) -> Option<&'a str> {
    labels
        .best(indices, used)
        .filter(|label| informative(label))
}

fn neighbor_groups(
    count: usize,
    pairs: &[[usize; 2]],
    labels: &Labels<'_>,
    rank_eligible: impl Fn([usize; 2]) -> bool,
    has_query_support: impl Fn([usize; 2]) -> bool,
    informative: impl Fn(&str) -> bool,
) -> Result<Exploration, UnavailableReason> {
    if pairs.is_empty() {
        return Err(UnavailableReason::NoReciprocalPairs);
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut has_rank_eligible_pair = false;
    let mut has_supported_pair = false;
    for &indices in pairs {
        if !rank_eligible(indices) {
            continue;
        }
        has_rank_eligible_pair = true;
        if !has_query_support(indices) {
            continue;
        }
        has_supported_pair = true;
        if let Some(label) = pair_label(
            labels,
            &indices,
            groups.iter().map(|group| group.label.as_str()),
            &informative,
        ) {
            groups.push(Group {
                id: indices[0],
                label: label.to_owned(),
                result_indices: indices.to_vec(),
            });
            if groups.len() == MAX_TOPICS {
                break;
            }
        }
    }
    // Report the first stage that eliminated every remaining pair.
    if !has_rank_eligible_pair {
        return Err(UnavailableReason::NoRankEligiblePairs);
    }
    if !has_supported_pair {
        return Err(UnavailableReason::NoSharedQueryTerm);
    }
    finish(count, groups)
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
        neighbor_groups(
            candidates.len(),
            &reciprocal_pairs(&candidates).unwrap(),
            &labels,
            |_| true,
            |_| true,
            |_| true
        ),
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
                "outcome": anchored_neighbors_in_window(candidates, query, [first, second], None)
            })
        });
    serde_json::json!({
        "hierarchical": super::build_hierarchical(candidates, query),
        "neighbors": close_neighbors(candidates, query),
        "phrases": recurring_phrases(candidates, query),
        "anchored": anchored_phrases(candidates, query),
        "anchoredNeighbors": anchored_neighbors_in_window(candidates, query, [3, 8], None),
        "relevanceFirst": super::build(candidates, query, &mut Vec::new(), || false),
        "rankWindows": rank_windows,
    })
}
