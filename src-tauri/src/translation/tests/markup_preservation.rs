use super::*;
use crate::translation::{html::parse_html_document, source::TranslationSourceDocument};

fn source(html: &str) -> TranslationSourceDocument {
    TranslationSourceDocument {
        document_id: "doc".into(),
        document_url: "/user-uploads/book.html".into(),
        title: "Book".into(),
        format: "epub".into(),
        view_html: html.into(),
        source_formatting: None,
        assets: Default::default(),
    }
}

#[test]
fn keeps_source_marks_when_english_phrases_reorder() {
    let doc =
        source("<p data-papercut-section='2'>Lis <b class='secret'>été</b> puis <i>hiver</i>.</p>");
    let plan = plan(&doc, "Lis   été puis hiver.", Some(2)).unwrap();
    assert_eq!(
        plan.model_input(),
        r#"<p>Lis <strong data-pc="0">été</strong> puis <em data-pc="1">hiver</em>.</p>"#
    );
    let preview = plan
        .finish(r#"Read <em data-pc="1">winter</em> after <strong data-pc="0">summer</strong>."#)
        .unwrap();
    assert!(preview.formatting_preserved);
    assert_eq!(preview.translation[1], run("winter", false, true));
    assert_eq!(preview.translation[3], run("summer", true, false));
    assert_eq!(preview.source[1], run("été", true, false));
}

fn run(text: &str, bold: bool, italic: bool) -> PreviewRun {
    PreviewRun {
        text: text.into(),
        style: RunStyle {
            bold,
            italic,
            ..RunStyle::default()
        },
    }
}

#[test]
fn preserves_nested_and_inherited_emphasis_and_literal_text() {
    let doc = source("<b><section><p><em>Été &amp; feu</em></p></section></b>");
    let plan = plan(&doc, "Été & feu", None).unwrap();
    let preview = plan
        .finish(r#"<p><strong data-pc="0"><em data-pc="1">Summer &amp; fire</em></strong></p>"#)
        .unwrap();
    assert!(preview.formatting_preserved);
    assert_eq!(preview.translation, [run("Summer & fire", true, true)]);
    assert_eq!(preview.source, [run("Été & feu", true, true)]);
}

#[test]
fn mismatched_or_missing_mappings_keep_the_source_and_plain_draft() {
    let doc = source("<p>Une <b>bague</b> ici.</p>");
    let plan = plan(&doc, "Une bague ici.", None).unwrap();
    for output in [
        "A ring here.",
        "<p>A ring here.</p>",
        "<p>A <em data-pc='0'>ring</em> here.</p>",
        "<p>A <strong data-pc='2'>ring</strong> here.</p>",
        "<p>A <strong>ring</strong> here.</p>",
        "<p>A <strong data-pc='0'>ring</strong> <strong data-pc='0'>here</strong>.</p>",
        "<p>A ring here<strong data-pc='0'>.</strong></p>",
        "<p><strong data-pc='0'>A ring here</strong>.</p>",
    ] {
        let preview = plan.finish(output).unwrap();
        assert!(!preview.formatting_preserved, "{output}");
        assert!(preview
            .source
            .iter()
            .any(|r| r.style.bold && r.text == "bague"));
        assert_eq!(preview.translation, [run("A ring here.", false, false)]);
    }
}

#[test]
fn refuses_extra_content_and_malformed_or_active_markup() {
    let doc = source("<p>Bonjour.</p>");
    let plan = plan(&doc, "Bonjour.", None).unwrap();
    for output in [
        "",
        "<p> </p>",
        "Explanation: <p>Hello.</p>",
        "<p>Hello.</p><p>More</p>",
        "<p>Hello.<img src='x'/></p>",
        "<p onclick='x'>Hello.</p>",
        "<p><em data-pc='0' onclick='x'>Hello.</em></p>",
        "<p>Hello.<!----></p>",
        "<p xmlns='urn:no'>Hello.</p>",
        "<p>Hello.</b>",
        "<p>Hello.",
        "```html\n<p>Hello.</p>\n```",
    ] {
        assert!(plan.finish(output).is_err(), "{output}");
    }
}

#[test]
fn binds_only_the_selected_stored_paragraph_and_rejects_protected_content() {
    let doc = source("<p data-papercut-section='0'>Même.</p><p data-papercut-section='2'><em>Même.</em></p><section translate='no'><p data-papercut-section='3'>Même.</p></section>");
    assert!(plan(&doc, "Même.", None).is_err());
    assert!(plan(&doc, "Missing", Some(0)).is_err());
    assert!(plan(&doc, "Même.", Some(1)).is_err());
    assert!(plan(&doc, "Même.", Some(3)).is_err());
    assert!(plan(&doc, "Même.", Some(2))
        .unwrap()
        .model_input()
        .contains("<em "));
    for html in [
        "<h1>Texte</h1>",
        "<p><code>Texte</code></p>",
        "<p><a href='file:///tmp/x'>Texte</a></p>",
        "<p>Texte<img alt='missing image'/></p>",
        "<p><span translate='no'>Texte</span></p>",
        "<p><a role='doc-noteref'>Texte</a></p>",
    ] {
        assert!(plan(&source(html), "Texte", None).is_err(), "{html}");
    }
}

#[test]
fn unverified_word_boundaries_and_parent_changes_drop_target_emphasis() {
    let doc = source("<p>Une <strong>bague</strong> ici.</p>");
    let p = plan(&doc, "Une bague ici.", None).unwrap();
    for output in [
        "<p>A ri<strong data-pc='0'>n</strong>g here.</p>",
        "<p>A <strong data-pc='0'>e</strong>\u{301} here.</p>",
    ] {
        assert!(!p.finish(output).unwrap().formatting_preserved, "{output}");
    }
    let doc = source("<p>Une <strong><em>bague</em></strong> ici.</p>");
    let p = plan(&doc, "Une bague ici.", None).unwrap();
    let output = "<p>A <em data-pc='1'><strong data-pc='0'>ring</strong></em> here.</p>";
    let preview = p.finish(output).unwrap();
    assert!(!preview.formatting_preserved);
    assert_eq!(preview.translation, [run("A ring here.", false, false)]);
}

#[test]
fn reports_fixed_parse_checks_without_exposing_draft_text() {
    let reader = source("<p>Bonjour.</p>");
    let p = plan(&reader, "Bonjour.", None).unwrap();
    for (draft, check) in [
        ("<p>Hello.</b>", "xml-mismatched-tags"),
        (
            "<p><em data-pc='0>sun</em></p>",
            "xml-unclosed-attribute-value",
        ),
        ("<p>Sun & rain</p>", "xml-malformed-entity"),
        ("<p>Sun&nbsp;shower</p>", "xml-unknown-entity"),
        ("<p>Hello.</p> Extra", "paragraph-envelope"),
    ] {
        assert_eq!(p.finish_prose(draft).err(), Some(check));
        assert_eq!(p.finish(draft).err().as_deref(), Some(BAD_OUTPUT));
    }
    let doc = parse_html_document("<p>Le <em>soleil</em>.</p>");
    let target = doc.select_first("p").unwrap();
    let target = target.as_node();
    let plan = plan_block(target, None).unwrap();
    let before = target.to_string();
    assert_eq!(
        plan.replace_block(target, "<p>The <em data-pc='0>sun</em>.</p>"),
        Err("invalid-draft")
    );
    assert_eq!(target.to_string(), before);
    plan.replace_block(target, "<p>The <em data-pc='0'>sun</em>.</p>")
        .unwrap();
    assert_eq!(target.select_first("em").unwrap().text_contents(), "sun");
}

#[test]
fn plain_drafts_can_contain_ampersands_but_must_have_one_paragraph() {
    let doc = source("<p>Été &amp; feu.</p>");
    let p = plan(&doc, "Été & feu.", None).unwrap();
    let preview = p.finish("Summer & fire.").unwrap();
    assert!(preview.formatting_preserved);
    assert_eq!(preview.translation, [run("Summer & fire.", false, false)]);
    assert!(p.finish("First paragraph.\n  \nSecond paragraph.").is_err());
    assert!(p.finish("Only the translation:\n\n<p>Hello.</p>").is_err());
    assert!(p.finish("Bad\0 output.").is_err());
}

#[test]
fn honors_paragraph_translation_override_and_rejects_an_empty_punctuation_mark() {
    let doc = source("<section translate='no'><p translate='yes'>Salut<em>!</em></p></section>");
    let p = plan(&doc, "Salut!", None).unwrap();
    assert!(
        p.finish("Hi<em data-pc='0'>!</em>")
            .unwrap()
            .formatting_preserved
    );
    let preview = p.finish("Hi!<em data-pc='0'></em>").unwrap();
    assert!(!preview.formatting_preserved);
    assert_eq!(preview.translation, [run("Hi!", false, false)]);
}

#[test]
fn retains_one_outer_marker_across_nested_phrases_and_their_whitespace() {
    let doc = source("<p>Le <i>petit <b>chat</b> noir</i> dort.</p>");
    let p = plan(&doc, "Le petit chat noir dort.", None).unwrap();
    assert_eq!(
        p.model_input(),
        r#"<p>Le <em data-pc="0">petit <strong data-pc="1">chat</strong> noir</em> dort.</p>"#
    );
    assert!(p.finish(r#"<p>The <em data-pc="0">small black <strong data-pc="1">cat</strong></em> sleeps.</p>"#).unwrap().formatting_preserved);
}

#[test]
fn a_source_drop_cap_cannot_expand_to_a_whole_english_word() {
    let doc = source("<p><b>B</b>onjour à tous.</p>");
    let p = plan(&doc, "Bonjour à tous.", None).unwrap();
    let preview = p
        .finish("<p><strong data-pc='0'>Hello</strong> everyone.</p>")
        .unwrap();
    assert!(!preview.formatting_preserved);
    assert_eq!(preview.translation, [run("Hello everyone.", false, false)]);
}

#[test]
fn restores_only_source_destinations_and_immutable_reference_labels() {
    let html = "<p>Un <a href='https://example.org/pain'><i>pain</i></a><sup><a href='#n1'>[1]</a></sup> fin.</p>";
    let doc = source(html);
    let plan = plan(&doc, "Un pain[1] fin.", None).unwrap();
    let output = r#"<p>A <a data-pc="0"><em data-pc="1">loaf</em></a><sup data-pc="2"><a data-pc="3">[1]</a></sup> ends.</p>"#;
    assert!(!plan.model_input().contains("href"));
    assert!(!plan.model_input().contains("example.org"));
    let result = plan.finish(output).unwrap();
    assert!(result.formatting_preserved);
    let loaf = &result.translation[1];
    assert_eq!(
        loaf.style.link.as_ref().unwrap().href,
        "https://example.org/pain"
    );
    assert!(loaf.style.italic);
    let note = &result.translation[2];
    assert_eq!(note.style.link.as_ref().unwrap().href, "#n1");
    assert!(note.style.superscript);
    assert!(plan.finish(&output.replace("[1]", "[2]")).is_err());
    assert!(plan
        .finish(&output.replace(
            r#"data-pc="0""#,
            r#"data-pc="0" href="https://elsewhere.example""#
        ))
        .is_err());
    assert!(plan
        .finish(&output.replace(r#"data-pc="3""#, r#"data-pc="0""#))
        .is_err());
    assert!(plan.finish("A loaf ends.").is_err());
}

#[test]
fn semantic_note_links_protect_the_label_without_a_superscript() {
    for attribute in ["role='doc-noteref'", "epub:type='noteref'"] {
        let doc = source(&format!("<p>Voir <a {attribute} href='#n2'>[2]</a>.</p>"));
        let p = plan(&doc, "Voir [2].", None).unwrap();
        let output = "See <a data-pc='0'>[2]</a>.";
        assert!(p.finish(output).unwrap().formatting_preserved);
        assert!(p.finish(&output.replace("[2]", "[3]")).is_err());
    }
}

#[test]
fn a_plain_fallback_never_attaches_a_guessed_link() {
    let doc = source("<p>Un <a href='https://example.org'>pain</a>.</p>");
    let result = plan(&doc, "Un pain.", None)
        .unwrap()
        .finish("A loaf.")
        .unwrap();
    assert!(!result.formatting_preserved);
    assert!(result.translation.iter().all(|r| r.style.link.is_none()));
    assert!(result.source.iter().any(|r| r.style.link.is_some()));
}

#[test]
fn a_numbered_note_preserves_the_exact_four_digit_value_and_period() {
    let note = "<a href='#n' role='doc-noteref'><sup>3</sup></a>";
    for (intro, year) in [("Abrió en", "2014"), ("Ouvert en", "2014.")] {
        let doc = source(&format!("<p>{intro} {year}{note}</p>"));
        let p = plan(&doc, &format!("{intro} {year}3"), None).unwrap();
        let output = p.model_input().replace(intro, "Opened in");
        assert!(p.finish(&output).unwrap().formatting_preserved);
        let different_period = if year.ends_with('.') { "2014" } else { "2014." };
        for changed in ["2015", "2014 ", "2014.0", "the town", different_period] {
            assert!(!p
                .finish(&output.replace(year, changed))
                .is_ok_and(|draft| draft.formatting_preserved));
        }
    }
    for (value, mark) in [
        ("12,34", note),
        ("1.234", note),
        ("-2014", note),
        ("1 2345", note),
        ("2014", "<sup>3</sup>"),
        ("2014", "<a href='https://example.org'><sup>3</sup></a>"),
    ] {
        let doc = source(&format!("<p>Vale {value}{mark}</p>"));
        let p = plan(&doc, &format!("Vale {value}3"), None).unwrap();
        assert!(!p
            .finish(&p.model_input().replace("Vale", "Value"))
            .is_ok_and(|draft| draft.formatting_preserved));
    }
}

#[test]
fn reciprocal_numeric_notes_preserve_the_localized_value_and_attachment() {
    for (language, original, english, rejected) in [
        (
            "es",
            "Revisaron 12.450.000",
            "They reviewed 12,450,000",
            [
                "They reviewed 12,405,000",
                "They reviewed 12.450.000",
                "They reviewed 12,450,000 then 12,450,000",
            ],
        ),
        (
            "fr",
            "Elle a compté 1\u{202f}800",
            "She counted 1,800",
            [
                "She counted 1,080",
                "She counted 1.800",
                "She counted 1,800 then 1,800",
            ],
        ),
        (
            "fr",
            "Le bateau part à 7 h 20",
            "The boat leaves at 07:20",
            [
                "The boat leaves at 07:25",
                "The boat leaves at 20",
                "The boat leaves at 7:20 then 07:20",
            ],
        ),
    ] {
        let note = "<a id='r' href='#n' role='doc-noteref'><sup>3</sup></a>";
        let back = "<aside id='n'>Archive <a href='#r' role='doc-backlink'>↩</a></aside>";
        let source_html = format!("<p>{original}{note}. Encore.</p>{back}");
        let selected = format!("{original}3. Encore.");
        let p = plan(&source(&source_html), &selected, None)
            .unwrap()
            .with_source_language(language);
        // French Unicode spaces are retained for number validation.
        let draft = p
            .model_input()
            .replace(original, english)
            .replace("Encore.", "Again.");
        assert_ne!(draft, p.model_input());
        assert!(
            p.finish(&draft).unwrap().formatting_preserved,
            "{language} {draft}"
        );
        for invalid in rejected {
            assert!(
                p.finish(&draft.replace(english, invalid)).is_err(),
                "{invalid}"
            );
        }
        for invalid in [
            draft.replace("Again.", &format!("{english}.")),
            draft.replace(">3</sup>", ">4</sup>"),
            draft.replace(english, &format!("{english} ")),
        ] {
            assert!(p.finish(&invalid).is_err(), "{invalid}");
        }
        if original.contains(" h ") {
            assert!(p
                .finish(&draft.replace(". Again.", " p.m. Again."))
                .is_err());
        }
        for broken in [
            source_html.replace(" role='doc-noteref'", ""),
            source_html.replace("href='#r'", "href='#wrong'"),
            source_html.replace("</p><aside", "</p><p id='r'>Duplicate</p><aside"),
        ] {
            let p = plan(&source(&broken), &selected, None)
                .unwrap()
                .with_source_language(language);
            let candidate = p.model_input().replace(original, english);
            assert!(
                !p.finish(&candidate)
                    .is_ok_and(|value| value.formatting_preserved),
                "{broken} -> {candidate}"
            );
        }
    }
}

#[test]
fn a_single_spanish_dot_does_not_certify_a_thousands_separator() {
    let source_html = source("<p>Midieron 1.450<a id='r' href='#n' role='doc-noteref'><sup>3</sup></a>.</p><aside id='n'>Registro <a href='#r' role='doc-backlink'>↩</a></aside>");
    let plan = plan(&source_html, "Midieron 1.4503.", None)
        .unwrap()
        .with_source_language("es");
    let english = plan
        .model_input()
        .replace("Midieron 1.450", "They measured 1,450");
    assert!(plan.finish(&english).is_err());
}

#[test]
fn a_linked_symbol_may_split_only_the_same_technical_value() {
    let doc = source("<p>Entre <a href='#force'><small>W</small></a>110 et 150.</p>");
    let plan = plan(&doc, "Entre W110 et 150.", None).unwrap();
    let marked = "<a data-pc='0'><small data-pc='1'>W</small></a>";
    let output = format!("Between {marked}110 and 150.");
    assert!(plan.finish(&output).unwrap().formatting_preserved);
    for changed in [
        output.replace("110", "120"),
        output.replace("110", " 110"),
        output.replace(">W<", ">V<"),
        output.replace(">W<", ">W110<").replace("</a>110", "</a>"),
        output.replace("110", "110A"),
    ] {
        assert!(
            !plan.finish(&changed).unwrap().formatting_preserved,
            "{changed}"
        );
    }
}

#[test]
fn an_italic_name_can_follow_an_elided_source_article() {
    let doc = source("<p>Sur l’<i>Helvetia</i>.</p>");
    let p = plan(&doc, "Sur l’Helvetia.", None).unwrap();
    assert!(
        p.finish("On the <em data-pc='0'>Helvetia</em>.")
            .unwrap()
            .formatting_preserved
    );
    assert!(
        !p.finish("On th<em data-pc='0'>e ship</em>.")
            .unwrap()
            .formatting_preserved
    );
}

#[test]
fn projects_publication_markup_without_turning_page_targets_into_links() {
    let doc = source("<p><br>Le <time datetime='1899-12-18'>18 décembre</time>,<br><i>Le<br>Journal</i> cite <a id='page6'></a>5-5 <a href='#note'>Louis</a>.<br></p>");
    let p = plan(&doc, "Le 18 décembre, Le Journal cite 5-5 Louis.", None).unwrap();
    assert_eq!(
        p.model_input(),
        r#"<p>Le 18 décembre, <em data-pc="0">Le Journal</em> cite 5-5 <a data-pc="1">Louis</a>.</p>"#
    );
    let result = p
        .finish(
            "On December 18, <em data-pc='0'>Le Journal</em> cites 5-5 <a data-pc='1'>Louis</a>.",
        )
        .unwrap();
    assert!(result.formatting_preserved);
    assert_eq!(
        result
            .translation
            .iter()
            .find_map(|r| r.style.link.as_ref())
            .unwrap()
            .href,
        "#note"
    );
    for html in [
        "<p><time translate='no'>Texte</time></p>",
        "<p><abbr><code>Texte</code></abbr></p>",
        "<p>Texte<a id='n' role='doc-noteref'></a></p>",
        "<p><a id='n'>Texte</a></p>",
    ] {
        assert!(plan(&source(html), "Texte", None).is_err(), "{html}");
    }
}

#[test]
fn translates_the_ordinal_in_a_link_but_keeps_the_raised_source_suffix_and_note() {
    let doc = source("<p>Au <a href='#siecle'><abbr><span>XIX</span><sup>e</sup></abbr> siècle</a><sup><a href='#n'>[3]</a></sup>.</p>");
    let p = plan(&doc, "Au XIXe siècle[3].", None).unwrap();
    let output =
        r#"In the <a data-pc="0">19th century</a><sup data-pc="1"><a data-pc="2">[3]</a></sup>."#;
    let result = p.finish(output).unwrap();
    assert!(result.formatting_preserved);
    assert!(result
        .source
        .iter()
        .any(|r| r.text == "e" && r.style.superscript));
    assert!(p.finish(&output.replace("[3]", "[4]")).is_err());
    let other = source("<p><abbr>CO<sup>2</sup></abbr></p>");
    let p = plan(&other, "CO2", None).unwrap();
    assert!(p.finish("CO<sup data-pc='0'>3</sup>").is_err());
}

#[test]
fn editorial_labels_remain_in_the_source_while_real_ranges_reach_hy() {
    use crate::document_uploads::prepare_html_document;
    let imported = prepare_html_document("<p>La ruta <span class='other linenum'>6-10</span> pasa por <i>6–10 pueblos</i> y <a href='#n'>Vigo</a>.<span class='linenum'>25</span></p>");
    let p = plan(
        &source(&imported.view_html),
        "La ruta 6-10 pasa por 6–10 pueblos y Vigo.25",
        None,
    )
    .unwrap();
    assert_eq!(
        p.model_input(),
        r#"<p>La ruta pasa por <em data-pc="0">6–10 pueblos</em> y <a data-pc="1">Vigo</a>.</p>"#
    );
    let preview = p.finish(r#"The route passes through <em data-pc="0">6–10 towns</em> and <a data-pc="1">Vigo</a>."#).unwrap();
    assert!(preview.formatting_preserved);
    assert_eq!(
        preview
            .source
            .iter()
            .map(|r| r.text.as_str())
            .collect::<String>(),
        "La ruta 6-10 pasa por 6–10 pueblos y Vigo.25"
    );
    for label in [
        "<span class='linenum'>6 towns</span>",
        "<span class='linenum'>6<a href='#n'>10</a></span>",
        "<span class='linenum' translate='no'>6</span>",
        "<sup><span class='linenum'>6</span></sup>",
        "<span class='linenum'>6</span>",
    ] {
        let doc = source(&format!("<p>{label}</p>"));
        let text = parse_html_document(label).text_contents();
        assert!(plan(&doc, &text, None).is_err(), "{label}");
    }
}

#[test]
fn translates_prose_around_source_owned_edge_backlinks() {
    let anchor = "<a id='return' role='doc-backlink' href='#ref' title='Back'><sup>↩︎</sup></a>";
    for leading in [false, true] {
        let content = if leading {
            format!("{anchor} Une note.")
        } else {
            format!("Une note. {anchor}")
        };
        let imported = crate::document_uploads::prepare_html_document(&format!("<p>{content}</p>"));
        let doc = source(&imported.view_html);
        let reader = parse_html_document(&doc.view_html);
        let target = reader.select_first("p").unwrap();
        let original_link = reader.select_first("a").unwrap().as_node().to_string();
        let plan = plan(&doc, &target.text_contents(), None).unwrap();
        assert_eq!(plan.model_input(), "<p>Une note.</p>");
        assert!(plan.keeps_destinations(target.as_node()));
        let expected = if leading {
            "↩︎ A note."
        } else {
            "A note. ↩︎"
        };
        let preview = plan.finish("<p>A note.</p>").unwrap();
        assert_eq!(
            preview
                .translation
                .iter()
                .map(|run| run.text.as_str())
                .collect::<String>(),
            expected
        );
        assert_eq!(
            plan.replace_block(target.as_node(), "A note. ↩"),
            Err("reference-label")
        );
        plan.replace_block(target.as_node(), "<p>A note.</p>")
            .unwrap();
        assert_eq!(target.text_contents(), expected);
        let restored = reader.select_first("a").unwrap();
        assert_eq!(restored.as_node().to_string(), original_link);
        let saved = crate::document_uploads::prepare_html_document(&reader.to_string());
        let sanitized = parse_html_document(&saved.view_html);
        let saved_link = sanitized
            .select_first("a[role='doc-backlink'][href='#ref']")
            .unwrap();
        assert_eq!(
            saved_link.attributes.borrow().map,
            restored.attributes.borrow().map
        );
        assert_eq!(
            saved_link
                .as_node()
                .select_first("sup")
                .unwrap()
                .text_contents(),
            "↩︎"
        );
    }
}

#[test]
fn keeps_ambiguous_or_unsafe_backlinks_for_review() {
    for content in [
        "Un <a role='doc-backlink' href='#ref'>↩</a> mot.",
        "<em><a role='doc-backlink' href='#ref'>↩</a> Mot.</em>",
        "Mot. <a role='doc-backlink' href='https://example.org/'>↩</a>",
        "Mot. <a role='doc-backlink' href='#ref'>Retour</a>",
        "<a role='doc-backlink' href='#one'>↩</a> Mot. <a role='doc-backlink' href='#two'>↩</a>",
    ] {
        let reader = parse_html_document(&format!("<p>{content}</p>"));
        assert!(
            plan_block(reader.select_first("p").unwrap().as_node(), None).is_err(),
            "{content}"
        );
    }
}

#[test]
fn reports_changed_reference_text_separately_from_lost_formatting() {
    let reader = parse_html_document("<p>Une <em>note</em><sup>1</sup>.</p>");
    let target = reader.select_first("p").unwrap();
    let plan = plan_block(target.as_node(), None).unwrap();
    assert_eq!(
        plan.replace_block(
            target.as_node(),
            "One <em data-pc='0'>note</em><sup data-pc='1'>2</sup>."
        ),
        Err("reference-label")
    );
    assert_eq!(
        plan.replace_block(target.as_node(), "One note<sup data-pc='1'>1</sup>."),
        Err("format-missing-marker")
    );
    assert_eq!(
        plan.replace_block(target.as_node(), "<p><img/></p>"),
        Err("invalid-draft")
    );
}

#[test]
fn garden_reader_reports_marker_failures_without_rewriting_rejected_paragraphs() {
    let doc = parse_html_document(include_str!("fixtures/community_garden.html"));
    let paths = doc.select_first("#paths").unwrap();
    let target = paths.as_node();
    let original = target.to_string();
    let plan = plan_block(target, None).unwrap();
    let english = r#"<p>The map shows <strong data-pc="0">two paths</strong> between the beds. Beside the well is a <em data-pc="1">green gate</em>.</p>"#;
    for (bad, reason) in [
        (
            english.replace(r#"<em data-pc="1">green gate</em>"#, "green gate"),
            "format-missing-marker",
        ),
        (
            english.replace(r#"data-pc="1""#, r#"data-pc="0""#),
            "format-duplicate-marker",
        ),
        (
            english.replace(r#"data-pc="1""#, r#"data-pc="9""#),
            "format-unknown-marker",
        ),
        (english.replace("strong", "em"), "format-marker-tag"),
        (english.replace("green gate", ""), "format-empty-marker"),
        (english.replace("green gate", "!"), "format-marker-text"),
        (
            english.replace(">two paths</strong>", ">two path</strong>s"),
            "format-target-word-boundary",
        ),
    ] {
        assert_eq!(plan.replace_block(target, &bad), Err(reason));
        assert_eq!(target.to_string(), original);
    }
    plan.replace_block(target, english).unwrap();
    assert_eq!(
        target.select_first("strong").unwrap().text_contents(),
        "two paths"
    );
    assert_eq!(
        target.select_first("em").unwrap().text_contents(),
        "green gate"
    );

    let shade = doc.select_first("#shade").unwrap();
    let plan = plan_block(shade.as_node(), None).unwrap();
    let nested = r#"Under the awning grows <strong data-pc="0"><em data-pc="1">fresh mint</em></strong>. The leaves make tea."#;
    assert_eq!(
        plan.replace_block(
            shade.as_node(),
            r#"Under the awning grows <em data-pc="1"><strong data-pc="0">fresh mint</strong></em>. The leaves make tea."#
        ),
        Err("format-marker-parent")
    );
    plan.replace_block(shade.as_node(), nested).unwrap();
    assert_eq!(
        shade
            .as_node()
            .select_first("strong > em")
            .unwrap()
            .text_contents(),
        "fresh mint"
    );
}

#[test]
fn garden_recovery_keeps_cross_sentence_italics_and_protects_note_destinations() {
    let doc = parse_html_document(include_str!("fixtures/community_garden.html"));
    let labels = doc.select_first("#labels").unwrap();
    let original = labels.as_node().to_string();
    assert_eq!(
        recovery::retry_paragraph(labels.as_node(), "es", &|_| Ok(false), |_| panic!(
            "unsafe split"
        )),
        Ok(None)
    );
    assert_eq!(labels.as_node().to_string(), original);

    let adjacent = doc.select_first("#adjacent").unwrap();
    let original = adjacent.as_node().to_string();
    let plan = plan_block(adjacent.as_node(), None).unwrap();
    let draft = plan
        .model_input()
        .replace("Una mesa", "A table")
        .replace("queda libre", "is available");
    for bad in [
        draft.replace(">1<", ">9<"),
        draft.replace("<a ", "<a href='#elsewhere' "),
        draft
            .replace("table<a ", "tab<a ")
            .replace("</a> is", "</a>le is"),
        draft.replace("table<a ", "table2<a "),
    ] {
        assert!(plan.replace_block(adjacent.as_node(), &bad).is_err());
        assert_eq!(adjacent.as_node().to_string(), original);
    }
    plan.replace_block(adjacent.as_node(), &draft).unwrap();
    assert_eq!(adjacent.text_contents(), "A table1 is available.");
    assert_eq!(
        adjacent
            .as_node()
            .select_first("a[role='doc-noteref'][href='#note'] > sup")
            .unwrap()
            .text_contents(),
        "1"
    );

    let notes = doc.select_first("#notes").unwrap();
    let result = recovery::retry_paragraph(notes.as_node(), "es", &|_| Ok(false), |input| {
        Ok(Ok(input
            .replace("La guía describe el riego", "The guide describes watering")
            .replace(" por goteo", " by drip irrigation")
            .replace(
                "El depósito recoge la lluvia",
                "The tank collects rain",
            )))
    });
    assert_eq!(result, Ok(Some(Ok(()))));
    assert_eq!(
        notes
            .as_node()
            .select_first("a[href='#note'] > sup")
            .unwrap()
            .text_contents(),
        "1"
    );
    assert_eq!(
        notes.text_contents(),
        "The guide describes watering 1 by drip irrigation. The tank collects rain."
    );
    assert!(doc.select_first("#note").is_ok());
}

#[test]
fn long_garden_paragraph_recovers_all_groups_or_keeps_every_source_mark() {
    let fixture = parse_html_document(include_str!("fixtures/community_garden.html"));
    let paths = fixture.select_first("#paths").unwrap();
    let sentences: String = paths.as_node().children().map(|n| n.to_string()).collect();
    let html = format!("<p>{}</p>", [sentences.as_str(); 20].join(" "));
    for drop_marker in [true, false] {
        let doc = parse_html_document(&html);
        let p = doc.select_first("p").unwrap();
        let before = p.as_node().to_string();
        let mut calls = 0;
        let result = recovery::retry_paragraph(p.as_node(), "es", &|_| Ok(false), |input| {
            calls += 1;
            let mut draft = input
                .replace("dos caminos", "two paths")
                .replace("puerta verde", "green gate")
                .replace("El plano marca", "The map shows")
                .replace("entre los bancales", "between the beds")
                .replace("Al lado del pozo hay una", "Beside the well is a");
            if drop_marker && calls == 2 {
                let start = draft.find("<em ").unwrap();
                let end = draft[start..].find("</em>").unwrap() + start + "</em>".len();
                draft.replace_range(start..end, "green gate");
            }
            Ok(Ok(draft))
        });
        if drop_marker {
            assert_eq!(result, Ok(Some(Err("format-missing-marker"))));
            assert_eq!(calls, 2);
            assert_eq!(before, p.as_node().to_string());
        } else {
            assert_eq!(result, Ok(Some(Ok(()))));
            assert!(calls > 2);
            for (selector, expected) in [("strong", "two paths"), ("em", "green gate")] {
                let marks: Vec<_> = p
                    .as_node()
                    .select(selector)
                    .unwrap()
                    .map(|n| n.text_contents())
                    .collect();
                assert_eq!(marks, vec![expected; 20]);
            }
        }
    }
}

#[test]
fn only_protected_local_footnotes_can_end_a_translated_word() {
    for (anchor, accepted) in [
        (
            "<a href='#note' epub:type='noteref'><sup>12</sup></a>",
            true,
        ),
        ("<a href='#note'><sup>12</sup></a>", false),
        ("<a href='#note' role='doc-noteref'>12</a>", false),
        (
            "<a href='https://example.org/note' role='doc-noteref'><sup>12</sup></a>",
            false,
        ),
        ("<sup>12</sup>", false),
    ] {
        let doc = parse_html_document(&format!("<p>Voilà un café{anchor}.</p>"));
        let target = doc.select_first("p").unwrap();
        let original = target.as_node().to_string();
        let plan = plan_block(target.as_node(), None).unwrap();
        let draft = plan
            .model_input()
            .replace("Voilà un café", "Here is a café");
        let result = plan.replace_block(target.as_node(), &draft);
        if accepted {
            result.unwrap();
            assert_eq!(target.text_contents(), "Here is a café12.");
        } else {
            assert_eq!(result, Err("format-source-word-boundary"));
            assert_eq!(target.as_node().to_string(), original);
        }
    }
}

#[test]
fn repaired_opener_requires_valid_inner_markup_and_the_original_reference() {
    let doc = parse_html_document("<p>Une <em>note</em> <sup>1</sup>.</p>");
    let block = doc.select_first("p").unwrap();
    let target = block.as_node();
    let original = target.to_string();
    let plan = plan_block(target, None).unwrap();
    let draft = "<p One short <em data-pc='0'>note</em> <sup data-pc='1'>1</sup>.</p>";
    for bad in [
        draft.replace("</em>", "</strong>"),
        draft.replace("<em data-pc='0'>note</em>", "note"),
        draft.replace(">1</sup>", ">2</sup>"),
        draft.replace("short", "<script/>"),
        draft.replace("short", "&nbsp;"),
        draft.replace("One short", "Class ='malformed'>One short"),
        draft.trim_end_matches("</p>").to_string(),
    ] {
        assert!(plan.replace_block(target, &bad).is_err(), "{bad}");
        assert_eq!(target.to_string(), original);
    }
    plan.replace_block(target, draft).unwrap();
    assert_eq!(
        target.to_string(),
        "<p>One short <em>note</em> <sup>1</sup>.</p>"
    );
}

#[test]
fn elided_article_can_precede_a_linked_name_without_entering_the_english_link() {
    for (article, name, translated) in [
        ("l’", "Organisation", "Organization"),
        (
            "L'",
            "<strong>Organisation</strong>",
            "<strong>Organization</strong>",
        ),
        ("l'", "<em>Organisation</em>", "<em>Organization</em>"),
    ] {
        let source = format!("<p>{article}<a href='https://iom.int/'>{name}</a> répond.</p>");
        let doc = parse_html_document(source);
        let p = doc.select_first("p").unwrap();
        let node = p.as_node();
        let plan = plan_block(node, None).unwrap();
        let draft = plan
            .model_input()
            .replace(article, "The ")
            .replace("Organisation", "Organization")
            .replace("répond", "responds");
        plan.replace_block(node, &draft).unwrap();
        assert_eq!(
            node.to_string(),
            format!("<p>The <a href=\"https://iom.int/\">{translated}</a> responds.</p>")
        );
    }
}

#[test]
fn elision_recovery_keeps_source_and_target_midword_checks() {
    for (before, linked, after, reason) in [
        ("in", "Formation", "", "format-source-word-boundary"),
        ("l’", "association", "", "format-source-word-boundary"),
        ("l’", "Orga", "nisation", "format-source-word-boundary"),
        ("l’", "Organisation", "", "format-target-word-boundary"),
    ] {
        let doc = parse_html_document(format!(
            "<p>{before}<a href='#org'>{linked}</a>{after}.</p>"
        ));
        let p = doc.select_first("p").unwrap();
        let node = p.as_node();
        let original = node.to_string();
        let plan = plan_block(node, None).unwrap();
        assert_eq!(
            plan.replace_block(node, "<p>Orga<a data-pc='0'>nization</a>.</p>"),
            Err(reason)
        );
        assert_eq!(node.to_string(), original);
    }
}

/// Hold inference constant: the public IOM draft was already correct when its save failed.
#[test]
fn restores_archived_organization_drafts_with_their_original_links() {
    let rows: Vec<serde_json::Value> = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/translation/published-reference/organization-grades.json"
    )))
    .unwrap();
    for row in rows {
        let doc = parse_html_document(format!("<p>{}</p>", row["source_html"].as_str().unwrap()));
        let p = doc.select_first("p").unwrap();
        let node = p.as_node();
        let plan = plan_block(node, None).unwrap();
        let links = |p: &NodeRef| {
            p.select("a[href]")
                .unwrap()
                .map(|a| a.attributes.borrow().get("href").unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        let before = links(node);
        plan.replace_block(node, row["draft_in_both"].as_str().unwrap())
            .unwrap();
        assert_eq!(before, links(node));
        if row["case"] == "fr-migration" {
            assert_eq!(
                node.select_first("a > strong").unwrap().text_contents(),
                "International Organization for Migration"
            );
            assert_eq!(node.text_contents(), "The translator restored the name of the International Organization for Migration without modifying the date.");
        } else {
            assert_eq!(node.to_string(), row["rendered_baseline"].as_str().unwrap());
        }
    }
}

#[test]
fn raised_centuries_keep_their_value_and_link_scope() {
    for (roman, suffix, english) in [
        ("I", "er", "first"),
        ("VIII", "e", "8th"),
        ("XIV", "e", "fourteenth"),
        ("XIX", "e", "19th"),
        ("XXI", "e", "21st"),
    ] {
        let original=format!("<p>Au <a href='#archive'>{roman}<small><sup>{suffix}</sup></small> siècle</a>, deux cartes.</p>");
        let doc = parse_html_document(original);
        let block = doc.select_first("p").unwrap();
        let node = block.as_node();
        let before = node.to_string();
        let plan = plan_block(node, None).unwrap();
        assert!(plan
            .model_input()
            .contains(&format!("{roman}{suffix} siècle")));
        assert!(plan
            .source
            .iter()
            .any(|r| r.text == suffix && r.style.small && r.style.superscript));
        for draft in [
            "In the <a data-pc='0'>12th century</a>, two maps.",
            "A <a data-pc='0'>twelfth-century</a> map.",
            "In the expected century, <a data-pc='0'>two maps</a>.",
            &format!("In the {english} century, <a data-pc='0'>two maps</a>."),
            &format!("In the <a data-pc='0'>{english} century</a> and the 12th century."),
        ] {
            assert!(plan.replace_block(node, draft).is_err());
            assert_eq!(before, node.to_string());
        }
        plan.replace_block(
            node,
            &format!("In the <a data-pc='0'>{english} century</a>, two maps."),
        )
        .unwrap();
        assert_eq!(
            node.select_first("a[href='#archive']")
                .unwrap()
                .text_contents(),
            format!("{english} century")
        );
    }
}

#[test]
fn century_recognition_abstains_on_ambiguous_or_protected_superscripts() {
    for passage in [
        "Au XIX<small><sup>2</sup></small> siècle.",
        "Au XIX<small><sup><a href='#n'>e</a></sup></small> siècle.",
        "Au XIX<small><sup id='note'>e</sup></small> siècle.",
        "Au XIX<small id='target'><sup>e</sup></small> siècle.",
        "Avec x<small><sup>e</sup></small> siècle.",
        "Au IIX<small><sup>e</sup></small> siècle.",
        "Le chapitre XIX<small><sup>e</sup></small> commence.",
        "Au XIX<small><sup>e</sup></small> siècle ou au siècle suivant.",
    ] {
        let doc = parse_html_document(format!("<p>{passage}</p>"));
        let block = doc.select_first("p").unwrap();
        let plan = plan_block(block.as_node(), None).unwrap();
        assert!(plan.century.is_none(), "{passage}");
        assert!(plan.model_input().contains("<sup data-pc="), "{passage}");
    }
}

#[test]
fn first_century_accepts_an_adjective_without_matching_the_tail_of_twenty_first() {
    let doc = parse_html_document(
        "<p>Le fragment du I<small><sup>er</sup></small> siècle porte deux noms.</p>",
    );
    let p = doc.select_first("p").unwrap();
    let node = p.as_node();
    let plan = plan_block(node, None).unwrap();
    assert!(plan
        .replace_block(node, "The twenty-first-century fragment bears two names.")
        .is_err());
    plan.replace_block(node, "The first-century fragment bears two names.")
        .unwrap();
}

#[test]
fn only_an_interior_break_after_a_leading_small_label_is_restored() {
    for (source, expected) in [
        ("<small>Date</small><br>First line<br>wrap", 1),
        ("<small>Date</small> First line<br>wrap", 0),
        ("<small>Date<br></small>", 0),
        ("<small>Date</small><br>", 0),
    ] {
        let doc = parse_html_document(format!("<p>{source}</p>"));
        let block = doc.select_first("p").unwrap();
        let plan = plan_block(block.as_node(), None).unwrap();
        plan.replace_block(block.as_node(), plan.model_input())
            .unwrap();
        assert_eq!(block.as_node().select("br").unwrap().count(), expected);
        if expected == 1 {
            assert!(block.as_node().select_first("small + br").is_ok());
        }
    }
}

#[test]
fn french_elision_outside_a_link_requires_whole_words_on_both_sides() {
    for (lang, source, draft, expected) in [
        (
            "fr",
            "l’<a href='#w'>eau potable</a>",
            "<p>the <a data-pc='0'>drinking water</a></p>",
            Ok(()),
        ),
        (
            "fr",
            "d'<a href='#w'>aqueduc</a>",
            "<p>of the <a data-pc='0'>aqueduct</a></p>",
            Ok(()),
        ),
        (
            "es",
            "l’<a href='#w'>eau potable</a>",
            "<p>the <a data-pc='0'>water</a></p>",
            Err("format-source-word-boundary"),
        ),
        (
            "fr",
            "d'<a href='#w'>aque</a>duc",
            "<p>the <a data-pc='0'>aqueduct</a></p>",
            Err("format-source-word-boundary"),
        ),
        (
            "fr",
            "d'<a href='#w'>aqueduc</a>",
            "<p>aque<a data-pc='0'>duct</a></p>",
            Err("format-target-word-boundary"),
        ),
        (
            "fr",
            "d'<a href='#w'>H2</a>",
            "<p>the <a data-pc='0'>H2</a></p>",
            Err("format-source-word-boundary"),
        ),
    ] {
        let doc = parse_html_document(format!("<p>{source}</p>"));
        let p = doc.select_first("p").unwrap();
        let plan = plan_block(p.as_node(), None)
            .unwrap()
            .with_source_language(lang);
        assert_eq!(plan.replace_block(p.as_node(), draft), expected, "{source}");
    }
}

#[test]
fn plain_citations_use_validated_italic_markers_and_keep_source_tags() {
    let doc = parse_html_document("<p>Le <cite>titre</cite> et le <cite>nom</cite>.</p>");
    let target = doc.select_first("p").unwrap();
    let node = target.as_node();
    let plan = plan_block(node, None).unwrap();
    let before = node.to_string();
    assert!(plan
        .replace_block(node, "<p>The title and name.</p>")
        .is_err());
    assert_eq!(node.to_string(), before);
    plan.replace_block(
        node,
        "<p>The <em data-pc='0'>title</em> and the <em data-pc='1'>name</em>.</p>",
    )
    .unwrap();
    let cited: Vec<_> = node
        .select("cite")
        .unwrap()
        .map(|c| c.text_contents())
        .collect();
    assert_eq!(cited, ["title", "name"]);
    let protected = parse_html_document("<p>Un <cite translate='no'>titre</cite>.</p>");
    assert!(plan_block(protected.select_first("p").unwrap().as_node(), None).is_err());
}

#[test]
fn heading_destinations_survive_english_word_reordering_at_both_edges() {
    let doc = parse_html_document(
        "<h2> <a id='start'></a> Le train bleu <a id='end' name='end'></a> </h2>",
    );
    let h = doc.select_first("h2").unwrap();
    let plan = plan_block(h.as_node(), None).unwrap();
    assert!(!plan.model_input().contains("data-pc"));
    assert!(plan.keeps_destinations(h.as_node()));
    plan.replace_block(h.as_node(), "The blue train").unwrap();
    assert_eq!(
        h.as_node()
            .first_child()
            .unwrap()
            .as_element()
            .unwrap()
            .attributes
            .borrow()
            .get("id"),
        Some("start")
    );
    assert_eq!(
        h.as_node()
            .last_child()
            .unwrap()
            .as_element()
            .unwrap()
            .attributes
            .borrow()
            .get("name"),
        Some("end")
    );
    assert_eq!(h.text_contents(), "The blue train");
    for markup in [
        "<h2>Le <a id='here'></a>train</h2>",
        "<h2><em><a id='here'></a>Le train</em></h2>",
        "<p>Le <a id='here'></a>train</p>",
        "<p>Le train<a id='one'></a><a id='two'></a></p>",
        "<p>Le train<a id='one'></a><br></p>",
    ] {
        let d = parse_html_document(markup);
        let block = d.select_first("h2,p").unwrap();
        assert!(!plan_block(block.as_node(), None)
            .unwrap()
            .keeps_destinations(block.as_node()));
    }
}

#[test]
fn adjacent_exponents_and_footnotes_remain_protected_beside_a_century() {
    // Both a mathematical variable and a linked note can have the same raised
    // letter as the ordinal. Only the explicit abbreviation is ordinary prose.
    let doc = parse_html_document("<p>Au <abbr>XXI<sup>e</sup></abbr> siècle, x<sup>e</sup> vaut deux. Note<sup><a href='#n'>1</a></sup>.</p>");
    let block = doc.select_first("p").unwrap();
    let node = block.as_node();
    let source = node.to_string();
    let plan = plan_block(node, None).unwrap();
    assert!(plan.model_input().contains("XXIe siècle"));
    for (before, after) in [(">e</sup>", ">th</sup>"), (">1</a>", ">2</a>")] {
        let altered = plan.model_input().replace(before, after);
        assert_eq!(plan.replace_block(node, &altered), Err("reference-label"));
        assert_eq!(node.to_string(), source);
    }
}

#[test]
fn preserves_struck_words_and_rejects_lost_strike_markers() {
    let reader = parse_html_document("<p>Usa <s>rojo</s> azul.</p>");
    let target = reader.select_first("p").unwrap();
    let plan = plan_block(target.as_node(), None).unwrap();
    let draft = r#"<p>Use <s data-pc="0">red</s> blue.</p>"#;
    assert!(
        plan.finish(draft).unwrap().translation[1]
            .style
            .strikethrough
    );
    assert!(plan
        .replace_block(target.as_node(), "Use red blue.")
        .is_err());
    plan.replace_block(target.as_node(), draft).unwrap();
    assert_eq!(
        target.as_node().select_first("s").unwrap().text_contents(),
        "red"
    );
}

#[test]
fn preserves_literal_underlined_link_and_separate_backlink() {
    let url = "https://example.org/path?a=1&amp;b=2";
    for label in [url.to_owned(), format!("<i>{url}</i>")] {
        let html = format!("<p>Visita <u><a href='{url}&amp;ref=n'>{label}</a></u>. <a role='doc-backlink' href='#n'>↩</a></p>");
        let doc = source(&html);
        let reader = parse_html_document(&html);
        let target = reader.select_first("p").unwrap();
        let subtree = target
            .as_node()
            .select_first("u")
            .unwrap()
            .as_node()
            .to_string();
        let plan = plan(&doc, &target.text_contents(), None).unwrap();
        let english = plan.model_input().replace("Visita", "Visit");
        assert!(!english.contains("ref=n"));
        assert!(!english.contains('↩'));
        assert!(plan
            .finish(&english)
            .unwrap()
            .translation
            .iter()
            .any(|run| run.style.underline && run.style.link.is_some()));
        for changed in [
            english.replace("b=2", "b=3"),
            english.replace("https://", " https://"),
            english.replace("</a>", " </a>"),
        ] {
            assert_eq!(
                plan.replace_block(target.as_node(), &changed),
                Err("reference-label")
            );
        }
        plan.replace_block(target.as_node(), &english).unwrap();
        assert_eq!(
            target
                .as_node()
                .select_first("u")
                .unwrap()
                .as_node()
                .to_string(),
            subtree
        );
        assert_eq!(
            target
                .as_node()
                .select_first("a[href='#n']")
                .unwrap()
                .text_contents(),
            "↩"
        );
    }
}

#[test]
fn underlining_requires_a_single_literal_external_link() {
    for body in [
        "un mot",
        "<a href='#ref'>https://example.org</a>",
        "<a href='https://example.org'>une adresse</a>",
        "<a href='https://example.org'>https://example.org ici</a>",
        "<a href='https://example.org'><sup>https://example.org</sup></a>",
        "préface <a href='https://example.org'>https://example.org</a>",
    ] {
        let reader = parse_html_document(&format!("<p>Voir <u>{body}</u>.</p>"));
        assert!(
            plan_block(reader.select_first("p").unwrap().as_node(), None).is_err(),
            "{body}"
        );
    }
}

#[test]
fn translation_restores_a_generated_reading_copy_source_link() {
    use std::io::{Cursor, Read};
    let mut archive = Cursor::new(Vec::new());
    crate::document_export::pdf::write_reading_copy(
        &mut archive,
        "Imported reading copy",
        false,
        [Vec::new(), Vec::new()],
        &mut b"%PDF-1.7 fixture".as_slice(),
    )
    .unwrap();
    let mut html = String::new();
    zip::ZipArchive::new(archive)
        .unwrap()
        .by_name("reading.html")
        .unwrap()
        .read_to_string(&mut html)
        .unwrap();
    let html = crate::document_uploads::sanitize_html(&html);
    let doc = source(&html);
    let plan = plan(&doc, "Open Original Page 2", None).unwrap();
    assert!(!plan.model_input().contains("papercut-pdf"));
    let preview = plan
        .finish(r#"<p><a data-pc="0">Ouvrir la page source 2</a></p>"#)
        .unwrap();
    let href = &preview.translation[0].style.link.as_ref().unwrap().href;
    assert!(href.starts_with("#papercut-pdf-"));
    assert!(href.ends_with(":2"));
}
