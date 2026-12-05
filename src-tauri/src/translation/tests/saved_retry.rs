use super::*;
const ORIGINAL: &str = "<p id='r' data-papercut-retention-reason='formatting' data-papercut-translation-review='original' lang='fr'><span data-papercut-translation-review='label'>[Original French (untranslated)] </span>Autre.</p>";

#[test]
fn verifies_the_wrapper_for_a_body_only_reader() {
    let saved = ORIGINAL
        .replace("<p id='r'", "<div")
        .replace("</p>", "</div>");
    let (html, counts) = repair(
        "Autre.",
        &saved,
        "fr",
        Coverage {
            pre_kept_fragments: 0,
            translated: 0,
            retained: 1,
        },
        |node, _| {
            node.first_child().unwrap().detach();
            node.append(NodeRef::new_text("Other."));
            Ok(Some(Ok(())))
        },
        |_, _, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!((counts.translated, counts.retained), (1, 0));
    assert!(html.contains("<body lang=\"en\">Other.</body>"));
}

#[test]
fn only_verified_source_is_submitted_and_accepted_english_is_untouched() {
    let saved = format!("<article><p lang='en'><em>Accepted.</em></p>{ORIGINAL}</article>");
    let source =
        "<article><p>Déjà traduit.</p><p id='r' data-papercut-section='1'>Autre.</p></article>";
    let mut calls = Vec::new();
    let (html, counts) = repair(
        source,
        &saved,
        "fr",
        Coverage {
            pre_kept_fragments: 0,
            translated: 1,
            retained: 1,
        },
        |node, _| {
            calls.push(node.text_contents());
            for child in node.children() {
                child.detach();
            }
            node.append(NodeRef::new_text("Other."));
            Ok(Some(Ok(())))
        },
        |_, _, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!(calls, ["Autre."]);
    assert!(html.contains("<p lang=\"en\"><em>Accepted.</em></p>"));
    assert!(html.contains("Other."));
    assert!(!html.contains("untranslated"));
    assert_eq!((counts.translated, counts.retained), (2, 0));
    for altered in [
        source.replace("Autre.", "Autre!"),
        source.replace("id='r'", "id='wrong'"),
    ] {
        let (_, counts) = repair(
            &altered,
            &saved,
            "fr",
            Coverage {
                pre_kept_fragments: 0,
                translated: 1,
                retained: 1,
            },
            |_, _| panic!("mismatched source must never reach inference"),
            |_, _, _, _| Ok(()),
        )
        .unwrap();
        assert_eq!((counts.translated, counts.retained), (1, 1));
    }
}
