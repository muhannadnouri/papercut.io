//! Public paired controls. Fix acceptable marked expressions before any arm runs.
use super::*;

struct Mark {
    tag: &'static str,
    wording: &'static [&'static str],
    // Distinguishes marking the first or second occurrence of the same word.
    previous_occurrences: usize,
}

const RED: Mark = Mark {
    tag: "em",
    wording: &["red"],
    previous_occurrences: 0,
};
const TWO_ONLY: Mark = Mark {
    tag: "em",
    wording: &["only two", "just two", "two only", "only 2", "just 2"],
    previous_occurrences: 0,
};
const SECOND_BLUE: Mark = Mark {
    tag: "strong",
    wording: &["blue"],
    previous_occurrences: 1,
};
const ALMOST: Mark = Mark {
    tag: "em",
    wording: &["almost", "nearly"],
    previous_occurrences: 0,
};
const DOOR: Mark = Mark {
    tag: "strong",
    wording: &["door"],
    previous_occurrences: 0,
};
const BRIDGE: Mark = Mark {
    tag: "strong",
    wording: &["bridge"],
    previous_occurrences: 0,
};

const CASES: &[(&str, &str, &str, &[Mark])] = &[
    (
        "es",
        "order",
        "<p>La <strong>puerta</strong> <em>roja</em> sigue cerrada.</p>",
        &[DOOR, RED],
    ),
    (
        "fr",
        "order",
        "<p>Le <strong>pont</strong> <em>rouge</em> reste fermé.</p>",
        &[BRIDGE, RED],
    ),
    (
        "es",
        "modifier",
        "<p>Pidieron seis mapas, pero llegaron <em>solo dos</em>.</p>",
        &[TWO_ONLY],
    ),
    (
        "fr",
        "modifier",
        "<p>On attendait six cartes, mais <em>deux seulement</em> sont arrivées.</p>",
        &[TWO_ONLY],
    ),
    (
        "es",
        "repeat",
        "<p>El primer botón es azul. El segundo también es <strong>azul</strong>.</p>",
        &[SECOND_BLUE],
    ),
    (
        "fr",
        "repeat",
        "<p>Le premier ruban est bleu. Le second est <strong>bleu</strong> aussi.</p>",
        &[SECOND_BLUE],
    ),
    (
        "es",
        "short",
        "<p>El depósito estaba <em>casi</em> vacío, pero quedaba agua.</p>",
        &[ALMOST],
    ),
    (
        "fr",
        "short",
        "<p>Le réservoir était <em>presque</em> vide, mais il restait de l’eau.</p>",
        &[ALMOST],
    ),
    (
        "es",
        "new-order",
        "<p>Guardó la <strong>llave</strong> <em>verde</em> en la caja.</p>",
        &[
            Mark {
                tag: "strong",
                wording: &["key"],
                previous_occurrences: 0,
            },
            Mark {
                tag: "em",
                wording: &["green"],
                previous_occurrences: 0,
            },
        ],
    ),
    (
        "fr",
        "new-order",
        "<p>Le <strong>drapeau</strong> <em>blanc</em> flotte encore.</p>",
        &[
            Mark {
                tag: "strong",
                wording: &["flag"],
                previous_occurrences: 0,
            },
            Mark {
                tag: "em",
                wording: &["white"],
                previous_occurrences: 0,
            },
        ],
    ),
    (
        "es",
        "new-scope",
        "<p>El tren llegó con <em>al menos tres</em> minutos de retraso.</p>",
        &[Mark {
            tag: "em",
            wording: &["at least three", "at least 3"],
            previous_occurrences: 0,
        }],
    ),
    (
        "fr",
        "new-scope",
        "<p>Elle a attendu <em>au moins trois</em> minutes devant la porte.</p>",
        &[Mark {
            tag: "em",
            wording: &["at least three", "at least 3"],
            previous_occurrences: 0,
        }],
    ),
];

fn normalize(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

// Compare complete styled ranges, allowing English word order to differ. The
// occurrence check also catches a valid-looking marker moved to a repeated word.
fn exact_scope(block: &NodeRef, expected: &[Mark]) -> bool {
    let mut remaining: Vec<_> = expected.iter().collect();
    let mut prefix = String::new();
    for n in block.descendants() {
        if let Some(t) = n.as_text() {
            prefix.push_str(&t.borrow());
        } else if let Some(el) = n.as_element() {
            let tag = el.name.local.as_ref();
            if !matches!(tag, "strong" | "em") {
                continue;
            }
            let phrase = normalize(&n.text_contents());
            let Some(i) = remaining.iter().position(|m| {
                m.tag == tag
                    && m.wording.contains(&phrase.as_str())
                    && Regex::new(&format!(r"\b{}\b", regex::escape(&phrase)))
                        .unwrap()
                        .find_iter(&normalize(&prefix))
                        .count()
                        == m.previous_occurrences
            }) else {
                return false;
            };
            remaining.remove(i);
        }
    }
    remaining.is_empty()
}

#[test]
fn gold_controls_detect_empty_shifted_and_narrowed_marks() {
    for (html, marks, correct) in [
        (
            "<p>A <em>red</em> <strong>door</strong>.</p>",
            &[DOOR, RED][..],
            true,
        ),
        (
            "<p>A <strong>red</strong> <em>door</em>.</p>",
            &[DOOR, RED][..],
            false,
        ),
        ("<p>Only <em>two</em> arrived.</p>", &[TWO_ONLY][..], false),
        ("<p><em></em>Only two arrived.</p>", &[TWO_ONLY][..], false),
        (
            "<p><strong>Blue</strong>; also blue.</p>",
            &[SECOND_BLUE][..],
            false,
        ),
        (
            "<p>Blue; also <strong>blue</strong>.</p>",
            &[SECOND_BLUE][..],
            true,
        ),
    ] {
        assert_eq!(exact_scope(&parse_html_document(html), marks), correct);
    }
    let doc = parse_html_document("<p>El vaso está <em>casi</em> vacío.</p>");
    let block = doc.select_first("p").unwrap();
    let plan = plan_block(block.as_node(), None).unwrap();
    assert_eq!(
        plan.replace_block(
            block.as_node(),
            r#"<p>The glass is <em data-pc="0"></em> almost empty.</p>"#
        ),
        Err("format-empty-marker")
    );
}

#[test]
#[ignore = "requires local Hy weights; prints only built-in public controls"]
fn benchmark_public_gold_scope() {
    let mut model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    println!("device={}", model.device);
    for &(lang, case, source, expected) in CASES {
        for (arm, grammar) in [
            ("desktop", None),
            ("fixed", Some(skeleton as fn(&str) -> String)),
            ("adjacent", Some(adjacent::grammar)),
        ] {
            model.trial_grammar = grammar;
            run_case(&model, lang, case, source, expected, arm);
        }
    }
}

// Both comparisons go through the same planner, model session and restoration checks.
fn run_case(model: &Session, lang: &str, case: &str, source: &str, expected: &[Mark], arm: &str) {
    let doc = parse_html_document(source);
    let target = doc.select_first("p").unwrap();
    let planning = parse_html_document(source);
    let plan = plan_block(planning.select_first("p").unwrap().as_node(), None).unwrap();
    let start = Instant::now();
    let draft = model.generate(lang, plan.model_input(), || Ok(())).unwrap();
    let result = draft
        .map_err(recovery::limit_reason)
        .and_then(|s| plan.replace_block(target.as_node(), &s));
    println!(
        "{lang}/{case} arm={arm} result={result:?} exact={} ms={} {}",
        result.is_ok() && exact_scope(target.as_node(), expected),
        start.elapsed().as_millis(),
        target.as_node()
    );
}

mod prompt;

#[test]
#[ignore = "requires local Hy, SimAlign Python and a local alignment checkpoint"]
fn benchmark_plain_alignment_scope() {
    let model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    println!("device={}", model.device);
    let mut drafts = Vec::new();
    for &(lang, case, source, expected) in CASES.iter().chain(prompt::HELD_OUT) {
        let doc = parse_html_document(source);
        let block = doc.select_first("p").unwrap();
        let plain = element("p");
        plain.append(NodeRef::new_text(block.text_contents()));
        let start = Instant::now();
        let raw = model
            .generate(lang, &plain.to_string(), || Ok(()))
            .unwrap()
            .unwrap();
        let english = parse_html_document(&raw)
            .select_first("body")
            .unwrap()
            .text_contents();
        println!(
            "{lang}/{case} generation_ms={} english={english}",
            start.elapsed().as_millis()
        );
        drafts.push((lang, case, source, expected, english));
    }
    // Scoring the same drafts after unloading Hy avoids overlapping the models' memory.
    drop(model);
    let (mut worker, mut align) = alignment_worker();
    for (lang, case, source, expected, english) in drafts {
        let doc = parse_html_document(source);
        let block = doc.select_first("p").unwrap();
        let plan = plan_block(block.as_node(), None).unwrap();
        let reply = align(plan.model_input(), &english).unwrap();
        let result = reply["draft"]
            .as_str()
            .ok_or("alignment-unresolved")
            .and_then(|d| plan.replace_block(block.as_node(), d));
        println!(
            "{lang}/{case} restored={result:?} exact={} html={}",
            result.is_ok() && exact_scope(block.as_node(), expected),
            block.as_node()
        );
    }
    drop(align);
    assert!(worker.wait().unwrap().success());
}

/// Fixed English isolates alignment mistakes from changes in Hy's wording.
#[test]
#[ignore = "requires local SimAlign Python and checkpoint"]
fn fallback_alignment_keeps_public_control_ranges() {
    let (mut worker, mut align) = alignment_worker();
    for (source, english, expected) in [
        (
            "<p>Primero dijo dos, luego <em>dos</em> otra vez.</p>",
            "First she said two, then two again.",
            "<p>First she said two, then <em>two</em> again.</p>",
        ),
        (
            "<p>Il reste <strong>à peine trois</strong> places.</p>",
            "There are barely three seats left.",
            "<p>There are <strong>barely three</strong> seats left.</p>",
        ),
        (
            "<p>No vendió <em>más de cinco</em> libros.</p>",
            "She did not sell more than five books.",
            "<p>She did not sell <em>more than five</em> books.</p>",
        ),
        (
            "<p>Le <strong>bateau</strong> <em>bleu</em> avance.</p>",
            "The blue boat moves forward.",
            "<p>The <em>blue</em> <strong>boat</strong> moves forward.</p>",
        ),
    ] {
        let doc = parse_html_document(source);
        let block = doc.select_first("p").unwrap();
        let plan = plan_block(block.as_node(), None).unwrap();
        let reply = align(plan.model_input(), english).unwrap();
        plan.replace_block(
            block.as_node(),
            reply["draft"].as_str().expect("unresolved control"),
        )
        .unwrap();
        assert_eq!(block.as_node().to_string(), expected);
    }
    drop(align);
    assert!(worker.wait().unwrap().success());
}

mod documents;
