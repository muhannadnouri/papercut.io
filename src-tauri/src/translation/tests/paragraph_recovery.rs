use super::*;
use crate::translation::html::parse_html_document;

fn paragraph(html: &str) -> NodeRef {
    parse_html_document(html)
        .select_first("p")
        .unwrap()
        .as_node()
        .clone()
}

#[test]
fn recovery_cuts_after_a_parenthetical_page_citation() {
    for (language, ending) in [
        ("fr", "(p. 12)."),
        ("fr", "(XYZ, p. 12-13)."),
        ("es", "(XYZ, p. 12)."),
        ("es", "(págs. 12–13)."),
    ] {
        let first = format!("Première observation {ending}");
        let p = paragraph(&format!("<p>{first}  Deuxième observation.</p>"));
        let groups = groups(&Footnotes::default(), &p, language).expect(ending);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0.text_contents(), first);
        assert_eq!(groups[0].1, "  ");
    }
    for ending in ["12.", "(XYZ, 12).", "(p. A12).", "(p. 12-).", "p. 12)."] {
        let p = paragraph(&format!("<p>Une observation {ending} Une autre.</p>"));
        assert!(
            groups(&Footnotes::default(), &p, "fr").is_none(),
            "{ending}"
        );
    }
}

#[test]
fn review_retries_failed_exact_groups_and_preserves_attributed_emphasis() {
    let p = paragraph(
        "<p><em>Un arbre pousse.</em> Une fleur <strong id='rose'>rouge</strong> reste.</p>",
    );
    let mut calls = 0;
    let result = recover_paragraph(&p, "fr", false, &|_| Ok(true), |input| {
        calls += 1;
        if calls == 1 {
            return Ok(Err(GenerationLimit::InvalidOutput));
        }
        Ok(Ok(input
            .replace("Un arbre pousse", "A tree grows")
            .replace("Une fleur", "A flower")
            .replace("rouge", "red")
            .replace("reste", "stays")))
    });
    assert_eq!(result, Ok(Some(Ok(()))));
    assert_eq!(calls, 3);
    assert_eq!(
        p.select_first("strong#rose").unwrap().text_contents(),
        "red"
    );
    assert!(p.select_first("em").is_err());
    assert_eq!(p.text_contents(), "A tree grows. A flower red stays.");
}

#[test]
fn review_never_unwraps_a_protected_passage() {
    for source in [
        "<div translate='no'><p><em>Un arbre pousse. Une fleur reste.</em></p></div>",
        "<p><em>Un arbre pousse. Une <span translate='no'>fleur</span> reste.</em></p>",
        "<p><em>Un arbre pousse. Une <code>fleur</code> reste.</em></p>",
    ] {
        let doc = parse_html_document(source);
        let p = doc.select_first("p").unwrap();
        let before = p.as_node().to_string();
        assert_eq!(
            recover_paragraph(p.as_node(), "fr", true, &|_| Ok(true), |_| panic!(
                "protected text reached inference"
            )),
            Ok(None)
        );
        assert_eq!(p.as_node().to_string(), before);
    }
}

#[test]
fn exception_allows_one_indivisible_group_but_never_repeats_a_whole_paragraph() {
    let long = format!("Una {}verde.", "hoja ".repeat(140));
    for text in [long.clone(), format!("{long} {long}")] {
        assert!(groups(
            &Footnotes::default(),
            &paragraph(&format!("<p>{text}</p>")),
            "es"
        )
        .is_none());
    }
    for text in [
        format!("{long} Otra flor crece."),
        format!("Otra flor crece. {long}"),
    ] {
        let p = paragraph(&format!("<p>{text}</p>"));
        let groups = groups(&Footnotes::default(), &p, "es").unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(
            groups
                .iter()
                .filter(|(g, _)| g.text_contents().split_whitespace().count() > MAX_WORDS)
                .count(),
            1
        );
    }
}

#[test]
fn saved_retry_preflights_one_group_before_any_inference() {
    for words in [140, 141, 190, 191] {
        let over = format!("Una {}verde.", "hoja ".repeat(words - 2));
        for text in [
            format!("{over} Otra flor crece."),
            format!("Otra flor crece. {over}"),
        ] {
            for fits in [true, false] {
                let p = paragraph(&format!("<p>{text}</p>"));
                let original = p.to_string();
                let checked = std::cell::Cell::new(0);
                let mut calls = 0;
                let result = retry_paragraph(
                    &p,
                    "es",
                    &|prompt| {
                        assert!(prompt.contains("verde"));
                        checked.set(checked.get() + 1);
                        Ok(fits)
                    },
                    |_| {
                        calls += 1;
                        Ok(Ok("A leaf grows.".into()))
                    },
                )
                .unwrap();
                let eligible = words == 140 || (words <= 190 && fits);
                assert_eq!(checked.get(), usize::from((141..=190).contains(&words)));
                assert_eq!(calls, if eligible { 2 } else { 0 });
                assert_eq!(result, eligible.then_some(Ok(())));
                if !eligible {
                    assert_eq!(original, p.to_string());
                }
            }
        }
    }
}

#[test]
fn saved_retry_discards_a_completed_long_group_on_late_refusal_or_cancel() {
    let long = format!("Una {}verde.", "hoja ".repeat(150));
    for cancel in [false, true] {
        let p = paragraph(&format!("<p>{long} La palabra l<em>u</em>na aparece.</p>"));
        let before = p.to_string();
        let mut calls = 0;
        let result = retry_paragraph(&p, "es", &|_| Ok(true), |input| {
            calls += 1;
            if calls == 1 {
                return Ok(Ok("A green leaf.".into()));
            }
            if cancel {
                return Err("cancelled".into());
            }
            Ok(Ok(input.replace("La palabra", "The word")))
        });
        assert_eq!(calls, 2);
        if cancel {
            assert_eq!(result, Err("cancelled".into()));
        } else {
            assert_eq!(result, Ok(Some(Err("format-source-word-boundary"))));
        }
        assert_eq!(p.to_string(), before);
    }
}

#[test]
fn restores_local_markers_and_exact_source_separator() {
    let p = paragraph("<p id='outer'>Un <em id='leaf'>arbre</em> immense. \n Une <a href='#fleur'>fleur</a> orange.</p>");
    let mut inputs = Vec::new();
    let result = retry_paragraph(&p, "fr", &|_| Ok(false), |input| {
        inputs.push(input.to_owned());
        Ok(Ok(input
            .replace("Un ", "A ")
            .replace("arbre", "tree")
            .replace("immense", "grew")
            .replace("Une ", "An ")
            .replace("fleur", "orange flower")
            .replace(" orange.", " bloomed.")))
    })
    .unwrap();
    assert_eq!(result, Some(Ok(())));
    assert_eq!(inputs.len(), 2);
    assert_eq!(
        p.text_contents(),
        "A tree grew. \n An orange flower bloomed."
    );
    assert_eq!(p.select_first("em#leaf").unwrap().text_contents(), "tree");
    assert_eq!(
        p.select_first("a[href='#fleur']").unwrap().text_contents(),
        "orange flower"
    );
    assert_eq!(
        p.as_element().unwrap().attributes.borrow().get("id"),
        Some("outer")
    );
}

#[test]
fn linked_note_before_period_stays_with_its_sentence() {
    for (language, word, note, next) in [
        (
            "fr",
            "ouverte",
            "<a role='doc-noteref' href='#fn'><sup>12</sup></a>",
            "La pluie arrive.",
        ),
        (
            "es",
            "«abierta»",
            "<sup><a epub:type='noteref' href='#fn'>12</a></sup>",
            "La lluvia llega.",
        ),
    ] {
        let p = paragraph(&format!("<p>{word}{note}.  {next}</p>"));
        let mut calls = Vec::new();
        assert_eq!(
            retry_paragraph(&p, language, &|_| Ok(false), |input| {
                calls.push(input.to_owned());
                Ok(Ok(input
                    .replace("ouverte", "open")
                    .replace("abierta", "open")
                    .replace(next, "Rain comes.")))
            }),
            Ok(Some(Ok(())))
        );
        assert_eq!(calls.len(), 2);
        assert!(calls[0].contains(">12<") && !calls[1].contains(">12<"));
        assert_eq!(
            p.select_first("a[href='#fn']").unwrap().text_contents(),
            "12"
        );
        assert!(p.text_contents().ends_with("12.  Rain comes."));
    }
}

#[test]
fn recovery_keeps_a_verified_publisher_note_with_its_sentence() {
    for (language, word, next) in [
        ("es", "abierta", "La lluvia llega."),
        ("fr", "ouverte", "La pluie arrive."),
    ] {
        let href = "https://example.org/news#note";
        let html = format!("<p>{word}<a role='doc-noteref' id='r' href='{href}'><sup>12</sup></a>.  {next}</p><aside id='note'><a role='doc-backlink' href='https://example.org/news#r'>↩</a></aside>");
        let reader = parse_html_document(html);
        let notes = Footnotes::from_reader(&reader);
        let p = reader.select_first("p").unwrap();
        let mut calls = 0;
        let result = recover_with_notes(
            &notes,
            p.as_node(),
            language,
            false,
            &|_| Ok(false),
            |input| {
                calls += 1;
                assert_eq!(input.contains(">12<"), calls == 1);
                Ok(Ok(input.replace(word, "open").replace(next, "Rain comes.")))
            },
        )
        .unwrap();
        assert_eq!(result, Some(Ok(())));
        assert_eq!(calls, 2);
        assert_eq!(p.text_contents(), "open12.  Rain comes.");
        let a = p.as_node().select_first("a").unwrap();
        assert_eq!(a.attributes.borrow().get("href"), Some(href));
    }
}

#[test]
fn ordinary_numbers_exponents_and_abbreviations_cannot_supply_a_note_boundary() {
    for end in [
        "volume12",
        "volume<sup>12</sup>",
        "volume<a href='#fn'><sup>12</sup></a>",
        "volume<sup><a role='doc-noteref' href='https://example.org'>12</a></sup>",
        "«prof»<sup><a role='doc-noteref' href='#fn'>12</a></sup>",
    ] {
        let p = paragraph(&format!("<p>{end}.  La neige tombe.</p>"));
        assert!(groups(&Footnotes::default(), &p, "fr").is_none(), "{end}");
    }
    let spanning = paragraph("<p><em>volume<sup><a role='doc-noteref' href='#fn'>12</a></sup>.  La pluie</em> arrive.</p>");
    assert!(groups(&Footnotes::default(), &spanning, "fr").is_none());
}

#[test]
fn second_group_failure_or_cancellation_preserves_the_original() {
    let p = paragraph(
        "<p>Un arbre pousse. Une note<a href='#n' role='doc-noteref'><sup>1</sup></a> reste.</p>",
    );
    let original = p.to_string();
    for cancel in [false, true] {
        let mut calls = 0;
        let result = retry_paragraph(&p, "fr", &|_| Ok(false), |input| {
            calls += 1;
            if calls == 1 {
                Ok(Ok("A tree grows.".into()))
            } else if cancel {
                Err("cancelled".into())
            } else {
                Ok(Ok(input.replace(">1<", ">9<")))
            }
        });
        assert_eq!(calls, 2);
        if cancel {
            assert_eq!(result, Err("cancelled".into()));
        } else {
            assert_eq!(result, Ok(Some(Err("reference-label"))));
        }
        assert_eq!(p.to_string(), original);
    }
}

#[test]
fn groups_keep_cross_sentence_emphasis_intact_when_a_later_cut_is_safe() {
    for (open, close, selector) in [
        ("<b>", "</b>", "b"),
        ("<i>", "</i>", "i"),
        ("<strong><em>", "</em></strong>", "strong > em"),
    ] {
        let p = paragraph(&format!(
            "<p>Inicio {open}verde. Otra flor{close} crece. Una nube llega.</p>"
        ));
        let mut calls = 0;
        let result = retry_paragraph(&p, "es", &|_| Ok(false), |input| {
            calls += 1;
            if calls == 1 {
                assert!(input.contains("verde. Otra flor"));
            } else {
                assert_eq!(input, "<p>Una nube llega.</p>");
            }
            Ok(Ok(input
                .replace("Inicio", "Start")
                .replace("verde. Otra flor", "green. Another flower")
                .replace("crece", "grows")
                .replace("Una nube llega", "A cloud arrives")))
        });
        assert_eq!(result, Ok(Some(Ok(()))));
        assert_eq!(calls, 2);
        assert_eq!(p.select(selector).unwrap().count(), 1);
        assert_eq!(
            p.select_first(selector).unwrap().text_contents(),
            "green. Another flower"
        );
        assert_eq!(
            p.text_contents(),
            "Start green. Another flower grows. A cloud arrives."
        );
    }
}

#[test]
fn keeps_original_markup_when_the_only_cut_would_divide_emphasis() {
    for (open, close) in [
        ("<strong>", "</strong>"),
        ("<em>", "</em>"),
        ("<b><i>", "</i></b>"),
    ] {
        let p = paragraph(&format!(
            "<p>Voici {open}une rose. Deux fleurs{close} poussent.</p>"
        ));
        let original = p.to_string();
        assert_eq!(
            retry_paragraph(&p, "fr", &|_| Ok(false), |_| panic!(
                "unsafe split reached the model"
            )),
            Ok(None)
        );
        assert_eq!(p.to_string(), original);
    }
}

#[test]
fn recovers_before_independent_parenthesized_sentences() {
    for (language, first, second, word, english) in [
        (
            "es",
            "El taller abre mañana.",
            "(¿Llueve <em>mucho</em>?)",
            "mucho",
            "heavily",
        ),
        (
            "fr",
            "La boutique reste ouverte.",
            "(Le <em>pain</em> arrive.)",
            "pain",
            "bread",
        ),
    ] {
        let p = paragraph(&format!("<p>{first}  {second}</p>"));
        let mut inputs = Vec::new();
        assert_eq!(
            retry_paragraph(&p, language, &|_| Ok(false), |input| {
                inputs.push(input.to_owned());
                Ok(Ok(input.replace(word, english)))
            }),
            Ok(Some(Ok(())))
        );
        assert_eq!(inputs.len(), 2);
        assert!(!inputs[0].contains('(') && inputs[1].contains('('));
        assert!(p.text_contents().contains("  ("));
        assert_eq!(p.select_first("em").unwrap().text_contents(), english);
    }
}

#[test]
fn parenthetical_asides_and_spanning_markup_stay_with_their_sentence() {
    for (language, body) in [
        (
            "es",
            "Llegaron temprano! (según dicen); siguieron adelante.",
        ),
        ("fr", "La boutique ouvre. (Paris) accueille les visiteurs."),
        ("es", "Llegó la prof. (La clase espera.)"),
        (
            "fr",
            "Elle <strong>revient demain. (Le pain</strong> arrive.)",
        ),
        ("es", "Hay <em>tiempo. (¿Vienes</em> mañana?)"),
        ("fr", "La boutique ouvre. (Le mardi, sans exception"),
    ] {
        let p = paragraph(&format!("<p>{body}</p>"));
        let original = p.to_string();
        assert_eq!(
            retry_paragraph(&p, language, &|_| Ok(false), |_| panic!(
                "unexpected inference"
            )),
            Ok(None),
            "{body}"
        );
        assert_eq!(p.to_string(), original);
    }
}

#[test]
fn honors_emphasis_and_protection_from_ancestors() {
    let html = "<em><section><p>Un arbre pousse. Une fleur reste.</p></section></em>";
    let doc = parse_html_document(html);
    let p = doc.select_first("p").unwrap().as_node().clone();
    let mut calls = 0;
    assert_eq!(
        retry_paragraph(&p, "fr", &|_| Ok(false), |input| {
            calls += 1;
            assert!(input.contains(r#"<em data-pc="0">"#));
            Ok(Ok(input.replace("arbre", "tree")))
        }),
        Ok(Some(Ok(())))
    );
    assert_eq!(calls, 2);
    assert!(p.select_first("em").is_err());
    let protected_doc = parse_html_document(html.replace("<section>", "<section translate='no'>"));
    let protected = protected_doc.select_first("p").unwrap().as_node().clone();
    assert_eq!(
        retry_paragraph(&protected, "fr", &|_| Ok(false), |_| panic!(
            "unexpected retry"
        )),
        Ok(None)
    );
}

#[test]
fn large_paragraph_fits_twelve_bounded_groups() {
    let html = format!("<p>{}</p>", "Una hoja parece verde. ".repeat(420));
    let mut sizes = Vec::new();
    let p = paragraph(&html);
    assert_eq!(
        retry_paragraph(&p, "es", &|_| Ok(false), |input| {
            sizes.push(input.split_whitespace().count());
            Ok(Ok("A leaf looks green.".into()))
        }),
        Ok(Some(Ok(())))
    );
    assert_eq!(sizes, vec![140; 12]);
}

#[test]
fn bounded_recovery_accepts_lexical_compounds_and_skips_abbreviated_endings() {
    for ending in [
        "A-verde.",
        "pre-2026.",
        "pré-prof.",
        "arc--vert.",
        "mi-ABCD.",
    ] {
        assert!(!ends_sentence(ending, "fr"), "{ending}");
    }
    assert!(ends_sentence("rouge-cerise.", "fr"));
    let sentence = format!("Una {}azul-verde. ", "hoja ".repeat(49));
    let text = sentence.repeat(4);
    assert_eq!(text.split_sentence_bounds().count(), 4);
    let p = paragraph(&format!(
        "<p>{}</p>",
        text.replace("azul-verde.", "azul-prof.")
    ));
    let original = p.to_string();
    assert_eq!(
        retry_paragraph(&p, "es", &|_| Ok(false), |_| panic!("unexpected inference")),
        Ok(None)
    );
    assert_eq!(p.to_string(), original);

    let p = paragraph(&format!("<p>{text}</p>"));
    assert_eq!(
        retry_paragraph(&p, "es", &|_| Ok(false), |input| {
            assert!(input.split_whitespace().count() <= MAX_WORDS);
            Ok(Ok("A green leaf.".into()))
        }),
        Ok(Some(Ok(())))
    );
}

#[test]
fn skips_unsafe_or_unbounded_splits_without_inference() {
    for html in [
        "<p>Une seule phrase.</p>",
        "<p><em>Un arbre pousse. Une fleur éclot.</em></p>",
        "<p>Voici Mme. Dupont.</p>",
        "<p>Un arbre pousse. <span class='linenum'>12</span> Une fleur éclot.</p>",
        "<p>Un arbre pousse. Une <span id='page'>fleur</span> éclot.</p>",
    ] {
        assert_eq!(
            retry_paragraph(&paragraph(html), "fr", &|_| Ok(false), |_| panic!(
                "unexpected retry"
            )),
            Ok(None)
        );
    }
    let html = format!("<p>{}</p>", "Una hoja verde. ".repeat(600));
    assert_eq!(
        retry_paragraph(&paragraph(&html), "es", &|_| Ok(false), |_| panic!(
            "unexpected retry"
        )),
        Ok(None)
    );
}

#[test]
fn wider_plan_requires_budget_and_a_reader_choice_before_replacement() {
    for (words, fits, decision) in [
        (190, true, Some(true)),
        (191, true, Some(false)),
        (200, true, Some(true)),
        (201, true, Some(true)),
        (195, false, Some(true)),
        (195, true, None),
    ] {
        let node = paragraph(&format!(
            "<p>Una {}verde. Otra flor crece.</p>",
            "hoja ".repeat(words - 2)
        ));
        let original = node.to_string();
        let mut calls = 0;
        let mut reviews = 0;
        let result = review_original(
            &Footnotes::default(),
            &node,
            "es",
            RetryScope::Manual,
            &|_| Ok(fits),
            &mut |_| {
                calls += 1;
                Ok(Ok("A leaf grows.".into()))
            },
            &mut |source, english| {
                reviews += 1;
                assert_eq!(source.to_string(), original);
                assert_eq!(english.text_contents(), "A leaf grows. A leaf grows.");
                decision.ok_or_else(|| "cancelled".to_string())
            },
        );
        let eligible = (191..=200).contains(&words) && fits;
        assert_eq!((calls, reviews), if eligible { (2, 1) } else { (0, 0) });
        assert_eq!(
            result,
            if !eligible {
                Ok(None)
            } else {
                match decision {
                    Some(true) => Ok(Some(Ok(()))),
                    Some(false) => Ok(Some(Err("original"))),
                    None => Err("cancelled".into()),
                }
            }
        );
        assert_eq!(
            node.to_string() == original,
            !(eligible && decision == Some(true))
        );
    }
}

#[test]
fn terminal_note_review_rejects_ambiguous_repairs_before_asking() {
    for (language, claim) in [("es", "El patio abre."), ("fr", "La cour ouvre.")] {
        let source = format!("<p>{claim}<a id='r' role='doc-noteref' href='https://example.org/guide#n'><sup>17</sup></a></p><aside id='n'><p><a role='doc-backlink' href='https://example.org/guide#r'>↩</a></p></aside>");
        let output = "<p>The courtyard opens.</a><sup data-pc=\"1\">17</sup></a></p>";
        for (page, draft) in [
            (source.clone(), output.replace(">17<", ">18<")),
            (source.clone(), output.replace("pc=\"1\"", "pc=\"9\"")),
            (
                source.clone(),
                output.replace("</a><sup", "<a data-pc=\"0\">17</a></a><sup"),
            ),
            (
                source.replace("<aside", "<span id='n'></span><aside"),
                output.to_owned(),
            ),
            (source.replace("role='doc-noteref'", ""), output.to_owned()),
        ] {
            let doc = parse_html_document(&page);
            let target = doc.select_first("p").unwrap();
            let original = target.as_node().to_string();
            let result = review_original(
                &Footnotes::from_reader(&doc),
                target.as_node(),
                language,
                RetryScope::Manual,
                &|_| Ok(true),
                &mut |_| Ok(Ok(draft.clone())),
                &mut |_, _| panic!("ambiguous note reached manual review"),
            )
            .unwrap();
            assert_ne!(result, Some(Ok(())));
            assert_eq!(target.as_node().to_string(), original);
        }
    }
}

#[test]
fn plain_terminal_retry_keeps_protected_prose_and_trailing_punctuation_out_of_inference() {
    for (prose, tail) in [
        ("<em id='place'>Le jardin</em>", ""),
        ("<code>Le jardin</code>", ""),
        ("<a href='https://example.org'>Le jardin</a>", ""),
        ("Le jardin", "."),
    ] {
        let page = format!("<p>{prose}<a id='r' role='doc-noteref' href='https://example.org/guide#n'><sup>17</sup></a>{tail}</p><aside id='n'><p><a role='doc-backlink' href='https://example.org/guide#r'>↩</a></p></aside>");
        let doc = parse_html_document(&page);
        let p = doc.select_first("p").unwrap();
        let result = review_original(
            &Footnotes::from_reader(&doc),
            p.as_node(),
            "fr",
            RetryScope::PlainTerminal,
            &|_| Ok(true),
            &mut |_| panic!("protected prose sent to inference"),
            &mut |_, _| panic!("unexpected candidate"),
        )
        .unwrap();
        assert_eq!(result, None);
    }
}

#[test]
fn interior_retry_requires_one_verified_note_and_a_valid_intact_answer() {
    let source = "<p>El plano<a id='r' role='doc-noteref' href='https://example.org/guide#n'><sup>17</sup></a> sigue aquí.</p><aside id='n'><p><a role='doc-backlink' href='https://example.org/guide#r'>↩</a></p></aside>";
    for (page, fits, expected_calls) in [
        (source.to_owned(), true, 1),
        (source.to_owned(), false, 0),
        (source.replace("role='doc-noteref'", ""), true, 0),
        (
            source.replace("<aside", "<div id='n'></div><aside"),
            true,
            0,
        ),
        (
            source.replace(" sigue", " <a href='#other'>otro</a> sigue"),
            true,
            0,
        ),
        (source.replace("El plano", &"plano ".repeat(191)), true, 0),
    ] {
        let doc = parse_html_document(&page);
        let p = doc.select_first("p").unwrap();
        let original = p.as_node().to_string();
        let mut calls = 0;
        let result = review_original(
            &Footnotes::from_reader(&doc),
            p.as_node(),
            "es",
            RetryScope::InteriorNote,
            &|_| Ok(fits),
            &mut |input| {
                calls += 1;
                Ok(Ok(input
                    .replace("El plano", "The map is still here")
                    .replace(" sigue aquí.", "")))
            },
            &mut |_, _| panic!("missing or relocated reference offered"),
        )
        .unwrap();
        assert_ne!(result, Some(Ok(())));
        assert_eq!(calls, expected_calls);
        assert_eq!(p.as_node().to_string(), original);
    }
}

#[test]
fn multi_note_review_preserves_each_name_and_citation_before_asking() {
    let link = |n| {
        format!(
            "<a role='doc-noteref' id='r{n}' href='https://example.org/g#n{n}'><sup>{n}</sup></a>"
        )
    };
    let back = |n| {
        format!("<aside id='n{n}'><a role='doc-backlink' href='https://example.org/g#r{n}'>↩</a></aside>")
    };
    let source = format!("<p>Le plan de <strong>Luc</strong> est bleu{}. Celui de <em>Nina</em> est rouge{}.</p>{}{}",link(1),link(2),back(1),back(2));
    let first = "<a data-pc=\"1\"><sup data-pc=\"2\">1</sup></a>";
    let second = "<a data-pc=\"4\"><sup data-pc=\"5\">2</sup></a>";
    let good = format!("<p><strong data-pc=\"0\">Luc</strong>’s map is blue{first}. <em data-pc=\"3\">Nina</em>'s is red{second}.</p>");
    for (page, answer, expect_review, accept) in [
        (source.clone(), good.clone(), true, true),
        (source.clone(), good.clone(), true, false),
        (source.clone(), good.replace("Luc", "Nina"), false, true),
        (
            source.clone(),
            good.replace(">2</sup>", ">9</sup>"),
            false,
            true,
        ),
        (
            source.clone(),
            good.replace(first, "TMP")
                .replace(second, first)
                .replace("TMP", second),
            false,
            true,
        ),
        (
            source.replace("#r2'", "#absent'"),
            good.clone(),
            false,
            true,
        ),
        (
            source.clone(),
            good.replace("’s map", "’something"),
            false,
            true,
        ),
    ] {
        let doc = parse_html_document(&page);
        let target = doc.select_first("p").unwrap();
        let original = target.as_node().to_string();
        let mut shown = false;
        let result = review_original(
            &Footnotes::from_reader(&doc),
            target.as_node(),
            "fr",
            RetryScope::MultipleNotes,
            &|_| Ok(true),
            &mut |_| Ok(Ok(answer.clone())),
            &mut |before, _| {
                assert_eq!(original, before.to_string());
                shown = true;
                Ok(accept)
            },
        )
        .unwrap();
        assert_eq!(shown, expect_review);
        assert_eq!(result == Some(Ok(())), shown && accept);
        if !shown || !accept {
            assert_eq!(target.as_node().to_string(), original);
        }
    }
}
