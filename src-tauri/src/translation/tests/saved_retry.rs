use super::*;
const ORIGINAL: &str = "<p id='r' data-papercut-retention-reason='formatting' data-papercut-translation-review='original' lang='fr'><span data-papercut-translation-review='label'>[Original French (untranslated)] </span>Autre.</p>";

#[test]
fn verifies_the_wrapper_for_a_body_only_reader() {
    let saved = ORIGINAL
        .replace("<p id='r'", "<div")
        .replace("</p>", "</div>");
    let (html, counts) = repair(
        false,
        None,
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
        false,
        None,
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
            false,
            None,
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

#[test]
fn a_resumed_retry_replays_only_verified_candidates_in_retry_order() {
    let request = serde_json::from_value(serde_json::json!({
        "documentUrl":"/uploads/test.html","sourceLanguage":"fr","targetLanguage":"en","qualityMode":"balanced","modelId":"test","retryVariantId":"variant"
    })).unwrap();
    let cp = Checkpoint::memory(&request, "Test", "source-and-draft");
    let source = "<article><p>Déjà traduit.</p><p id='r'>Autre.</p></article>";
    let saved = format!("<article><p lang='en'>Already translated.</p>{ORIGINAL}</article>");
    let coverage = Coverage {
        translated: 1,
        retained: 1,
        ..Coverage::default()
    };
    let first = repair(
        false,
        Some(&cp),
        source,
        &saved,
        "fr",
        coverage,
        |node, _| {
            for child in node.children() {
                child.detach();
            }
            node.append(NodeRef::new_text("Other."));
            Ok(Some(Ok(())))
        },
        |done, _, _, _| {
            if done == 1 {
                Err("interrupted".into())
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(first.unwrap_err(), "interrupted");
    let (result, coverage) = repair(
        false,
        Some(&cp),
        source,
        &saved,
        "fr",
        coverage,
        |_, _| panic!("completed recovery reached inference twice"),
        |_, _, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!((coverage.translated, coverage.retained), (2, 0));
    assert_eq!(
        parse_html_document(result)
            .select_first("#r")
            .unwrap()
            .text_contents(),
        "Other."
    );
}

#[test]
fn retry_accepts_reordered_link_attributes_and_rejects_edited_content() {
    let link = "<a id='r2' role='doc-noteref' href='#n'><sup>2</sup></a>";
    let reordered = "<a href='#n' id='r2' role='doc-noteref'><sup>2</sup></a>";
    let source = format!("<p id='r'><em>Carte</em>{link} ici.</p>");
    let saved = ORIGINAL.replace("Autre.", &format!("<em>Carte</em>{reordered} ici."));
    for (draft, matches) in [
        (saved.clone(), true),
        (saved.replace("#n", "#other"), false),
        (saved.replace("id='r2'", "id='other'"), false),
        (saved.replace("<em>Carte</em>", "Carte"), false),
        (
            saved.replace("</em><a", "<a").replace("</a>", "</a></em>"),
            false,
        ),
        (saved.replace(">2<", ">3<"), false),
        (saved.replace(" ici.", " là."), false),
    ] {
        let mut calls = 0;
        let (_, counts) = repair(
            false,
            None,
            &source,
            &draft,
            "fr",
            Coverage {
                retained: 1,
                ..Default::default()
            },
            |_, _| {
                calls += 1;
                Ok(Some(Ok(())))
            },
            |_, _, _, _| Ok(()),
        )
        .unwrap();
        assert_eq!(calls, usize::from(matches));
        assert_eq!(counts.translated, calls);
    }
}
