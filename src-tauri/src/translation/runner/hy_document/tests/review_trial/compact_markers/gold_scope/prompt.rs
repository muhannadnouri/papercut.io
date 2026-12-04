//! Paired prompt-only trial. The candidate and held-out ranges are fixed before generation.
use super::*;

// Replace the desktop prompt's requirement to preserve exact structure with explicit
// guidance on sibling order and semantic scope. Keep the other two rules intact.
const CANDIDATE: &str = "\
### Task
Translate the user-facing text within the following HTML data into English.
### Strict Rules
1. Write idiomatic English. Keep each tag, ID, and parent intact. Move sibling emphasis tags with their corresponding phrases when natural English word order requires it. Within each emphasis tag, translate the entire marked expression, including any modifiers that limit its meaning. Keep words outside the emphasis if they were outside it in the source.
2. Selective Translation: Translate ONLY the visible, user-facing text content/values.
3. Strict Non-Translation: NEVER translate or alter code tags, keys, properties, object names, or variable placeholders. Leave them exactly in their original English/code form.
### Source Data
";

const fn mark(tag: &'static str, wording: &'static [&'static str]) -> Mark {
    Mark {
        tag,
        wording,
        previous_occurrences: 0,
    }
}

pub(super) const HELD_OUT: &[(&str, &str, &str, &[Mark])] = &[
    (
        "es",
        "held-order",
        "<p>El <em>cuaderno</em> <strong>negro</strong> cuesta menos.</p>",
        &[
            mark("em", &["notebook", "exercise book"]),
            mark("strong", &["black"]),
        ],
    ),
    (
        "fr",
        "held-order",
        "<p>La <em>lampe</em> <strong>jaune</strong> fonctionne encore.</p>",
        &[mark("em", &["lamp", "light"]), mark("strong", &["yellow"])],
    ),
    (
        "es",
        "held-limit",
        "<p>Se permiten <strong>como máximo cuatro</strong> visitas por día.</p>",
        &[mark(
            "strong",
            &[
                "at most four",
                "at most 4",
                "a maximum of four",
                "a maximum of 4",
                "no more than four",
                "no more than 4",
                "up to four",
                "up to 4",
            ],
        )],
    ),
    (
        "fr",
        "held-limit",
        "<p>La boîte contient <strong>à peine cinq</strong> grammes de thé.</p>",
        &[mark(
            "strong",
            &["barely five", "barely 5", "scarcely five", "scarcely 5"],
        )],
    ),
    (
        "es",
        "held-polarity",
        "<p>No cerraron <em>todas</em> las tiendas; dos siguen abiertas.</p>",
        &[mark("em", &["all", "all of"])],
    ),
    (
        "fr",
        "held-polarity",
        "<p>Le témoin a dit « non », puis a répété <strong>non</strong>.</p>",
        &[Mark {
            tag: "strong",
            wording: &["no"],
            previous_occurrences: 1,
        }],
    ),
];

#[test]
#[ignore = "requires local Hy weights; prints only authored public controls"]
fn benchmark_scope_prompt() {
    let mut model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    println!("device={}", model.device);
    for (i, &(lang, case, source, expected)) in CASES.iter().chain(HELD_OUT).enumerate() {
        // Alternate which prompt pays first-generation costs. Each draft has a fresh context.
        for candidate in [i % 2 == 1, i % 2 == 0] {
            model.trial_instruction = candidate.then_some(CANDIDATE);
            run_case(
                &model,
                lang,
                case,
                source,
                expected,
                if candidate { "candidate" } else { "desktop" },
            );
        }
    }
}
