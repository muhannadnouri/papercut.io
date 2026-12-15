use super::{
    build_hierarchical as build, clustering, label, Candidate, Exploration, PairQueryTerm,
    RankPairCheck, SharedQueryTerm, UnavailableReason, MAX_RESULTS, MAX_TOPICS,
};

fn candidate<'a>(vector: &'a [f32], text: &'a str) -> Candidate<'a> {
    Candidate {
        vector,
        text,
        heading: None,
    }
}

#[test]
fn previous_pair_rule_reports_when_all_neighbors_are_outside_rank_limits() {
    let inputs = [
        candidate(&[0.0, 1.0], "Cool waters."),
        candidate(&[1.0, 0.0], "A storm approaches."),
        candidate(&[-1.0, 0.0], "Extended field notes."),
        candidate(&[0.6, 0.8], "Thermal stress and coral."),
        candidate(&[0.6, 0.8], "Thermal stress and algae."),
    ];
    let mut rejected = Vec::new();
    assert_eq!(
        super::strategies::anchored_neighbors(&inputs, "thermal stress", &mut rejected, || true),
        Err(UnavailableReason::NoRankEligiblePairs)
    );
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].result_indices, [3, 4]);
    assert_eq!(
        rejected[0].check,
        RankPairCheck::Passes {
            label: "Thermal stress".to_owned()
        }
    );
    assert_eq!(rejected[0].query_terms.as_ref().unwrap().len(), 2);
    rejected.clear();
    assert_eq!(
        super::strategies::anchored_neighbors(&inputs, "thermal stress", &mut rejected, || false),
        Err(UnavailableReason::NoRankEligiblePairs)
    );
    assert_eq!(rejected[0].check, RankPairCheck::LabelNotChecked);
    assert!(rejected[0].query_terms.is_none());
}

#[test]
fn previous_pair_rule_reports_when_neighbors_have_no_shared_query_term() {
    let inputs = [
        candidate(&[1.0, 0.0], "Heat affects coral."),
        candidate(&[1.0, 0.0], "Storm waves damage coral."),
        candidate(&[0.0, 1.0], "Field observations of insects."),
        candidate(&[0.0, 1.0], "Field observations of birds."),
    ];
    let mut rejected = Vec::new();
    assert_eq!(
        super::strategies::anchored_neighbors(&inputs, "heat and storm", &mut rejected, || true),
        Err(UnavailableReason::NoSharedQueryTerm)
    );
    assert!(rejected.is_empty());
}

#[test]
fn previous_pair_rule_requires_a_query_term_in_both_passages() {
    let inputs = [
        candidate(&[1.0, 0.0, 0.0], "Coral bleaching follows heat stress."),
        candidate(&[1.0, 0.0, 0.0], "Coral bleaching rises with heat."),
        candidate(&[0.0, 1.0, 0.0], "Forest ecology measures growth."),
        candidate(&[0.0, 1.0, 0.0], "Forest ecology documents shifts."),
        candidate(&[0.0, 0.0, 1.0], "Harvest surveys examine seed loss."),
        candidate(&[0.0, 0.0, 1.0], "Harvest surveys follow planting."),
    ];
    let mut rejected = Vec::new();
    let map = super::strategies::anchored_neighbors(
        &inputs,
        "How do heat and other shifts affect growth?",
        &mut rejected,
        || true,
    )
    .unwrap();
    assert_partition(&map, inputs.len());
    assert_eq!(map.groups.len(), 1);
    assert_eq!(map.groups[0].result_indices, [0, 1]);
    assert_eq!(map.groups[0].label, "Coral bleaching");
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].result_indices, [4, 5]);
    assert_eq!(rejected[0].check, RankPairCheck::NoSharedTerm);
}

#[test]
fn relevance_first_pairs_sources_after_removing_irrelevant_neighbors() {
    let inputs = [
        candidate(
            &[1.0, 0.0],
            "Coral bleaching follows heat stress along the coast.",
        ),
        candidate(&[1.0, 0.0], "Coral bleaching was recorded in a photograph."),
        candidate(&[-1.0, 0.0], "A guide to trees."),
        candidate(&[0.0, -1.0], "Field observations of birds."),
        candidate(
            &[0.96, 0.28],
            "Coral bleaching increased after warming waves near the coast.",
        ),
    ];
    let mut rejected = Vec::new();
    let map = super::build(
        &inputs,
        "heat and waves along the coast",
        &mut rejected,
        || true,
    )
    .unwrap();
    assert_partition(&map, inputs.len());
    assert_eq!(map.groups.len(), 1);
    assert_eq!(map.groups[0].result_indices, [0, 4]);
    assert_eq!(map.groups[0].label, "Coral bleaching");
    assert!(rejected.is_empty());
    assert_eq!(
        super::build(&inputs, "optimistic locking", &mut rejected, || true),
        Err(UnavailableReason::NoQueryEvidence)
    );
}

#[test]
fn relevance_first_withholds_pairs_that_only_match_the_subject_of_an_unrelated_task() {
    let inputs = [
        candidate(
            &[1.0, 0.0],
            "A solar eclipse occurs when the Moon crosses the Sun.",
        ),
        candidate(
            &[1.0, 0.0],
            "A solar eclipse changes the amount of sunlight.",
        ),
        candidate(&[-1.0, 0.0], "A guide to trees."),
        candidate(&[0.0, -1.0], "Field observations of birds."),
    ];
    assert_eq!(
        super::build(
            &inputs,
            "solar eclipse animation editor",
            &mut Vec::new(),
            || true
        ),
        Err(UnavailableReason::NoQueryEvidence)
    );
}

#[test]
fn pair_term_inspection_explains_the_live_evidence_rules() {
    let first = format!("Water and coral algae {} late.", "padding ".repeat(256));
    let inputs = [
        candidate(&[], "Water storage."),
        candidate(&[], "Water runoff."),
        candidate(&[], "Forest cover."),
        candidate(&[], "Forest regeneration."),
        candidate(&[], &first),
        candidate(&[], "Water and coral late."),
    ];
    let labels = super::labels::Labels::new(&inputs, "WATER and coral late algae coral");
    let term = |term: &str, matches, shared| PairQueryTerm {
        term: term.to_owned(),
        matches,
        shared,
    };
    assert_eq!(
        labels.inspect_pair_terms([4, 5]),
        [
            term(
                "water",
                [true, true],
                Some(SharedQueryTerm::TooCommon { documents: 4 })
            ),
            term("and", [true, true], Some(SharedQueryTerm::FilteredWord)),
            term("coral", [true, true], Some(SharedQueryTerm::Eligible)),
            term("late", [true, true], Some(SharedQueryTerm::OutsideEvidence)),
            term("algae", [true, false], None),
        ]
    );
}

#[test]
fn replay_filters_the_best_label_using_the_same_topic_words() {
    let inputs = [
        candidate(&[0.0, 1.0], "Cool waters."),
        candidate(&[1.0, 0.0], "A storm approaches."),
        candidate(&[-1.0, 0.0], "Extended field notes."),
        candidate(&[0.6, 0.8], "Thermal impacts are important."),
        candidate(&[0.6, 0.8], "Thermal impacts are important."),
    ];
    let mut rejected = Vec::new();
    assert_eq!(
        super::strategies::anchored_neighbors(&inputs, "thermal impacts", &mut rejected, || true),
        Err(UnavailableReason::NoRankEligiblePairs)
    );
    assert_eq!(rejected[0].check, RankPairCheck::NoLabel);
}

fn assert_partition(map: &Exploration, count: usize) {
    let mut assigned = map.ungrouped_result_indices.clone();
    for group in &map.groups {
        assert!(group.result_indices.len() >= 2);
        assert_eq!(group.id, group.result_indices[0]);
        assert!(group.result_indices.is_sorted());
        assigned.extend(&group.result_indices);
    }
    assigned.sort_unstable();
    assert_eq!(assigned, (0..count).collect::<Vec<_>>());
    assert!(map.groups.len() <= MAX_TOPICS);
    assert!(map.groups.is_sorted_by_key(|group| group.id));
}

#[test]
fn cosine_uses_validated_normalized_vectors_and_condensed_order() {
    let vectors = [[1.00001, 0.0], [0.0, 1.0], [-1.00001, 0.0], [1.0, 0.0]];
    let inputs = vectors.each_ref().map(|vector| candidate(vector, ""));
    let distances = clustering::Distances::new(&inputs).unwrap();
    for (left, right, expected) in [
        (0, 0, 0.0),
        (0, 1, 1.0),
        (0, 2, 2.0),
        (0, 3, 0.0),
        (1, 2, 1.0),
        (1, 3, 1.0),
        (2, 3, 2.0),
    ] {
        assert_eq!(distances.get(left, right), expected);
        assert_eq!(distances.get(right, left), expected);
    }
    for bad in [
        &[][..],
        &[1.0],
        &[f32::NAN, 0.0],
        &[f32::INFINITY, 0.0],
        &[0.0, 0.0],
        &[1.1, 0.0],
    ] {
        assert!(
            clustering::Distances::new(&[candidate(&[1.0, 0.0], ""), candidate(bad, "")]).is_none()
        );
    }
}

#[test]
fn controlled_topics_preserve_source_labels_order_and_outliers() {
    let harbor = &[1.0, 0.0, 0.0];
    let plants = &[0.0, 1.0, 0.0];
    let spare = &[0.0, 0.0, 1.0];
    let candidates = [
        candidate(harbor, "Harbor ferries connect both shores. System data."),
        candidate(plants, "تَلْقِيح النَّبَاتَات يدعم التنوع. System data."),
        candidate(spare, "Salt crystallizes in dry weather. System data."),
        candidate(harbor, "Harbor ferries carry bicycles. System data."),
        candidate(plants, "تَلْقِيح النَّبَاتَات يحدث صباحًا. System data."),
    ];
    let map = build(&candidates, "How do these systems use System data?").unwrap();
    assert_partition(&map, candidates.len());
    assert_eq!(map.groups[0].label, "Harbor ferries");
    assert_eq!(map.groups[0].result_indices, [0, 3]);
    assert_eq!(map.groups[1].label, "تَلْقِيح النَّبَاتَات");
    assert_eq!(map.groups[1].result_indices, [1, 4]);
    assert_eq!(map.ungrouped_result_indices, [2]);
    assert_eq!(
        build(&candidates, "How do these systems use System data?"),
        Ok(map)
    );
    println!(
        "{}",
        serde_json::to_string_pretty(
            &build(&candidates, "How do these systems use System data?").unwrap()
        )
        .unwrap()
    );
}

#[test]
fn labels_use_distinctive_headings_and_in_group_source_spelling() {
    let first = &[1.0, 0.0, 0.0];
    let second = &[0.0, 1.0, 0.0];
    let outlier = &[0.0, 0.0, 1.0];
    let candidates = [
        candidate(outlier, "CORAL BLEACHING varies by water temperature."),
        candidate(first, "Coral bleaching affects shallow reefs."),
        candidate(first, "Coral bleaching harms reef cover."),
        Candidate {
            heading: Some("昆虫の受粉"),
            ..candidate(second, "多様な環境で受粉する。")
        },
        Candidate {
            heading: Some("昆虫の受粉"),
            ..candidate(second, "花粉を運ぶ昆虫は重要。")
        },
    ];
    let map = build(
        &candidates,
        "Coral bleaching and other environmental changes",
    )
    .unwrap();
    assert_eq!(map.groups[0].label, "Coral bleaching");
    assert_eq!(map.groups[1].label, "昆虫の受粉");
}

#[test]
fn abstains_for_small_uniform_or_weak_results_and_keeps_supported_labels() {
    assert_eq!(build(&[], ""), Err(UnavailableReason::TooFewResults));
    assert_eq!(
        build(&[candidate(&[1.0], "Only one.")], ""),
        Err(UnavailableReason::TooFewResults)
    );
    let invalid = [0; 4].map(|_| candidate(&[f32::NAN], ""));
    assert_eq!(build(&invalid, ""), Err(UnavailableReason::InvalidInput));
    let weak = [
        candidate(&[1.0, 0.0, 0.0, 0.0], "Harbor ferries"),
        candidate(&[0.0, 1.0, 0.0, 0.0], "Harbor ferries"),
        candidate(&[0.0, 0.0, 1.0, 0.0], "Electric buses"),
        candidate(&[0.0, 0.0, 0.0, 1.0], "Electric buses"),
    ];
    assert_eq!(
        build(&weak, ""),
        Err(UnavailableReason::NoDistinctGroups),
        "equal distances should not split"
    );
    let secondary = (0.6f32 * 0.6 - 0.01 * 0.01).sqrt();
    let weak_vectors = [
        [0.8, 0.6, 0.0, 0.0, 0.0],
        [0.8, 0.01, secondary, 0.0, 0.0],
        [0.8, 0.0, 0.0, 0.6, 0.0],
        [0.8, 0.0, 0.0, 0.01, secondary],
    ];
    let near = weak_vectors.each_ref().map(|vector| candidate(vector, ""));
    let distances = clustering::Distances::new(&near).unwrap();
    assert!(
        clustering::select(&distances).is_none(),
        "small relative differences do not justify groups"
    );
    let uniform: Vec<_> = weak
        .iter()
        .map(|item| candidate(&[1.0], item.text))
        .collect();
    assert_eq!(
        build(&uniform, ""),
        Err(UnavailableReason::NoDistinctGroups)
    );
    let unlabelled = [
        candidate(&[1.0, 0.0], "A unique phrase."),
        candidate(&[1.0, 0.0], "Different wording."),
        candidate(&[0.0, 1.0], "Harbor ferries."),
        candidate(&[0.0, 1.0], "Harbor ferries arrive."),
    ];
    let distances = clustering::Distances::new(&unlabelled).unwrap();
    assert_eq!(
        clustering::select(&distances),
        Some(vec![vec![0, 1], vec![2, 3]])
    );
    let map = build(&unlabelled, "Harbor ferries").unwrap();
    assert_eq!(map.groups.len(), 1);
    assert_eq!(map.groups[0].label, "Harbor ferries");
    assert_eq!(map.ungrouped_result_indices, [0, 1]);
    assert_eq!(
        build(&unlabelled, "How do juries deliberate?"),
        Err(UnavailableReason::NoQueryEvidence)
    );
}

const TOPICS: [&str; 6] = [
    "Electric buses",
    "Harbor ferries",
    "Native pollination",
    "Coral bleaching",
    "Seed dispersal",
    "River erosion",
];

#[test]
fn keeps_one_supported_topic_in_a_mostly_ungrouped_result_set() {
    let vectors: [[f32; 7]; 7] =
        std::array::from_fn(|i| std::array::from_fn(|j| if i == j { 1.0 } else { 0.0 }));
    let mut candidates = vec![
        candidate(&vectors[0], "Harbor ferries carry passengers."),
        candidate(&vectors[0], "Harbor ferries cross the channel."),
    ];
    candidates.extend(
        vectors[1..]
            .iter()
            .map(|vector| candidate(vector, "Field notes.")),
    );
    let map = build(&candidates, "How do harbor ferries serve the coast?").unwrap();
    assert_partition(&map, candidates.len());
    assert_eq!(map.groups.len(), 1);
    assert_eq!(map.groups[0].label, "Harbor ferries");
    assert_eq!(map.groups[0].result_indices, [0, 1]);
    assert_eq!(map.ungrouped_result_indices, [2, 3, 4, 5, 6, 7]);
}

#[test]
fn labels_discount_echoes_and_numbered_headings() {
    let first = &[1.0, 0.0];
    let second = &[0.0, 1.0];
    let candidates = [
        Candidate {
            heading: Some("Chapter 7"),
            ..candidate(first, "Search quality benefits from query rewriting.")
        },
        Candidate {
            heading: Some("Chapter 7"),
            ..candidate(first, "Search quality depends on query rewriting.")
        },
        Candidate {
            heading: Some("الفصل ٢"),
            ..candidate(second, "Search quality benefits from ranking metrics.")
        },
        Candidate {
            heading: Some("الفصل ٢"),
            ..candidate(second, "Search quality depends on ranking metrics.")
        },
    ];
    let map = build(&candidates, "How can I improve search quality?").unwrap();
    assert_eq!(map.groups[0].label, "query rewriting");
    assert_eq!(map.groups[1].label, "ranking metrics");
}

#[test]
fn full_result_set_can_show_six_topics() {
    let vectors: [[f32; 6]; 6] =
        std::array::from_fn(|i| std::array::from_fn(|j| if i == j { 1.0 } else { 0.0 }));
    let candidates: Vec<_> = (0..MAX_RESULTS)
        .map(|index| {
            let group = index % TOPICS.len();
            candidate(&vectors[group], TOPICS[group])
        })
        .collect();
    let map = build(&candidates, "Electric buses and other topics").unwrap();
    assert_partition(&map, MAX_RESULTS);
    assert_eq!(map.groups.len(), MAX_TOPICS);
    assert!(map.ungrouped_result_indices.is_empty());
    for (group, expected) in map.groups.iter().zip(TOPICS) {
        assert_eq!(group.label, expected);
    }
    let mut candidates = candidates;
    candidates.push(candidate(&vectors[0], TOPICS[0]));
    assert_eq!(build(&candidates, ""), Err(UnavailableReason::InvalidInput));
}

#[test]
#[ignore = "release-mode exploration timing with fixed synthetic vectors and source text"]
fn exploration_scale() {
    use std::time::Instant;

    for dimensions in [384, 768, 1024] {
        let vectors: Vec<_> = (0..TOPICS.len())
            .map(|group| {
                let mut vector = vec![0.0; dimensions];
                vector[group] = 1.0;
                vector
            })
            .collect();
        for (workload, terms) in [("short", 12), ("long", 254)] {
            let bodies: Vec<_> = (0..MAX_RESULTS)
                .map(|index| {
                    let group = index % TOPICS.len();
                    let unique_words = (0..terms)
                        .map(|word| format!("p{index}word{word}"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    format!("{}. {unique_words}", TOPICS[group])
                })
                .collect();
            let headings: Vec<_> = TOPICS
                .iter()
                .map(|topic| format!("{topic} across regions during the dry season"))
                .collect();
            let input: Vec<_> = bodies
                .iter()
                .enumerate()
                .map(|(index, body)| {
                    let group = index % TOPICS.len();
                    Candidate {
                        heading: (workload == "long").then_some(headings[group].as_str()),
                        ..candidate(&vectors[group], body)
                    }
                })
                .collect();
            let mut samples = [[0u64; 64]; 5];
            let mut bytes = 0;
            for trial in 0..=64 {
                let start = Instant::now();
                let distances = clustering::Distances::new(&input).unwrap();
                let after_distances = Instant::now();
                let groups = clustering::select(&distances).unwrap();
                let after_cut = Instant::now();
                let map = label(&input, TOPICS[0], groups).unwrap();
                let after_labels = Instant::now();
                let serialized = serde_json::to_vec(&map).unwrap();
                let end = Instant::now();
                assert_eq!(map.groups.len(), MAX_TOPICS);
                bytes = serialized.len();
                if trial > 0 {
                    for (sample, elapsed) in samples.iter_mut().zip([
                        after_distances - start,
                        after_cut - after_distances,
                        after_labels - after_cut,
                        end - after_labels,
                        end - start,
                    ]) {
                        sample[trial - 1] = elapsed.as_micros() as u64;
                    }
                }
            }
            println!("{dimensions}d {workload} {bytes} B payload");
            for (phase, sample) in [
                "distances",
                "linkage and cut",
                "labels",
                "serialize",
                "total",
            ]
            .into_iter()
            .zip(&mut samples)
            {
                sample.sort_unstable();
                println!(
                    "  {phase}: p50={} p95={} max={} µs",
                    sample[31], sample[60], sample[63]
                );
            }
        }
    }
}

/// Observe the production cut before labeling and summarize the fixture's
/// judged pair distances. This exists only for explicit holdout test reports.
#[cfg(feature = "experimental-search-embeddings-core")]
pub(in crate::document_uploads::semantic) fn diagnose_holdout(
    candidates: &[Candidate<'_>],
    annotations: &[Option<(&str, &str)>],
) -> serde_json::Value {
    let distances = clustering::Distances::new(candidates).unwrap();
    let cut = clustering::select(&distances);
    let mut buckets = [[(0usize, 0.0); 2]; 2];
    for (index, left) in annotations.iter().enumerate() {
        let Some((left_topic, left_language)) = left else {
            continue;
        };
        for (other, right) in annotations.iter().enumerate().skip(index + 1) {
            let Some((right_topic, right_language)) = right else {
                continue;
            };
            let language = usize::from(left_language != right_language);
            let topic = usize::from(left_topic != right_topic);
            let (count, sum) = &mut buckets[language][topic];
            *count += 1;
            *sum += distances.get(index, other);
        }
    }
    let summarize = |(count, sum): (usize, f64)| serde_json::json!({"pairs": count, "meanCosineDistance": (count > 0).then(|| sum / count as f64)});
    serde_json::json!({
        "preLabelGroups": cut,
        "sameTopicSameLanguage": summarize(buckets[0][0]),
        "differentTopicSameLanguage": summarize(buckets[0][1]),
        "sameTopicCrossLanguage": summarize(buckets[1][0]),
        "differentTopicCrossLanguage": summarize(buckets[1][1]),
    })
}
