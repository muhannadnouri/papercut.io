//! Organize a bounded ranked result set into optional, source-grounded topics.

mod clustering;
mod labels;
mod neighborhood;
mod strategies;
#[cfg(test)]
mod tests;
#[cfg(all(test, feature = "experimental-search-embeddings-core"))]
pub(super) use strategies::compare;
#[cfg(all(test, feature = "experimental-search-embeddings-core"))]
pub(super) use tests::diagnose_holdout;

pub(super) use neighborhood::{neighborhoods, MIN_NEIGHBORHOOD_RESULTS};
use serde::Serialize;

pub(super) const MAX_RESULTS: usize = 50;
pub(super) const MIN_RESULTS: usize = 4;
const MAX_TOPICS: usize = 6;

pub(super) struct Candidate<'a> {
    pub vector: &'a [f32],
    pub text: &'a str,
    pub heading: Option<&'a str>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Exploration {
    groups: Vec<Group>,
    ungrouped_result_indices: Vec<usize>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Group {
    id: usize,
    label: String,
    result_indices: Vec<usize>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum UnavailableReason {
    TooFewResults,
    TimeBudget,
    InvalidInput,
    #[cfg(test)]
    NoDistinctGroups,
    NoReciprocalPairs,
    NoRankEligiblePairs,
    NoSharedQueryTerm,
    NoQueryEvidence,
    InsufficientLabeledGroups,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RankRejectedPair {
    pub(super) result_indices: [usize; 2],
    pub(super) check: RankPairCheck,
    #[serde(skip_serializing_if = "Option::is_none")]
    query_terms: Option<Vec<PairQueryTerm>>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct PairQueryTerm {
    term: String,
    matches: [bool; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    shared: Option<SharedQueryTerm>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
enum SharedQueryTerm {
    Eligible,
    FilteredWord,
    OutsideEvidence,
    TooCommon { documents: u32 },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub(super) enum RankPairCheck {
    NoSharedTerm,
    NoLabel,
    LabelNotChecked,
    Passes { label: String },
    GroupLimit { label: String },
}

pub(super) fn build(
    candidates: &[Candidate<'_>],
    query: &str,
    rank_rejected: &mut Vec<RankRejectedPair>,
    mut allow_label_inspection: impl FnMut() -> bool,
) -> Result<Exploration, UnavailableReason> {
    if candidates.len() < MIN_RESULTS {
        return Err(UnavailableReason::TooFewResults);
    }
    if candidates.len() > MAX_RESULTS {
        return Err(UnavailableReason::InvalidInput);
    }
    let result = strategies::relevance_first(candidates, query);
    if result.is_err() && allow_label_inspection() {
        // The older pair inspector is useful for comparing behavior on a
        // local library. Its replay cannot determine the displayed groups.
        let _ = strategies::anchored_neighbors(
            candidates,
            query,
            rank_rejected,
            allow_label_inspection,
        );
    }
    result
}

#[cfg(test)]
fn build_hierarchical(
    candidates: &[Candidate<'_>],
    query: &str,
) -> Result<Exploration, UnavailableReason> {
    if candidates.len() < MIN_RESULTS {
        return Err(UnavailableReason::TooFewResults);
    }
    if candidates.len() > MAX_RESULTS {
        return Err(UnavailableReason::InvalidInput);
    }
    let distances =
        clustering::Distances::new(candidates).ok_or(UnavailableReason::InvalidInput)?;
    let topics = clustering::select(&distances).ok_or(UnavailableReason::NoDistinctGroups)?;
    label(candidates, query, topics)
}

#[cfg(test)]
fn label(
    candidates: &[Candidate<'_>],
    query: &str,
    topics: Vec<Vec<usize>>,
) -> Result<Exploration, UnavailableReason> {
    let labels = labels::Labels::new(candidates, query);
    if !labels.corroborates_query() {
        return Err(UnavailableReason::NoQueryEvidence);
    }
    let mut groups = Vec::new();
    let mut grouped = [false; MAX_RESULTS];
    for indices in topics {
        if let Some(label) = labels.best(
            &indices,
            groups.iter().map(|group: &Group| group.label.as_str()),
        ) {
            for &index in &indices {
                grouped[index] = true;
            }
            groups.push(Group {
                id: indices[0],
                label: label.to_owned(),
                result_indices: indices,
            });
        }
    }
    if groups.is_empty() {
        return Err(UnavailableReason::InsufficientLabeledGroups);
    }
    Ok(Exploration {
        groups,
        ungrouped_result_indices: (0..candidates.len())
            .filter(|&index| !grouped[index])
            .collect(),
    })
}
