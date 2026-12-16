//! Replay captured model output through production restoration and Library storage.
use super::*;
use crate::document_uploads::{open_document_uploads_db, persist_derived_document};
use crate::translation::{
    commands::tests::fixture, html::parse_html_document, source::load_reader_snapshot,
    storage::persist_rendered, types::TranslationStartRequest,
};

#[test]
fn replay_terminal_footnote_opener_through_library() {
    for (lang, tag, source, prefix, words, tail, label) in [
        (
            "es",
            "em",
            "“El portero dijo: <em>‘el patio sigue cerrado.</em>’”",
            "\"The gatekeeper said: ",
            "'the courtyard is still closed.'",
            "\"",
            "1",
        ),
        (
            "fr",
            "strong",
            "« La guide annonce: <strong>‘le jardin ouvre demain.’</strong> »",
            "\"The guide announces: ",
            "'the garden opens tomorrow.'",
            " \"",
            "2",
        ),
    ] {
        for case in [
            "captured",
            "wrong-id",
            "changed-label",
            "duplicate",
            "ordinary",
        ] {
            let (_dir, app, _) = fixture();
            let app = app.handle();
            let url = "/uploads/abc123.html";
            let page = "https://example.org/guide";
            let role = if case == "ordinary" {
                ""
            } else {
                "role='doc-noteref'"
            };
            let source_html = format!("<p>{source}<a {role} id='r{label}' href='{page}#n{label}'><sup>{label}</sup></a></p><aside id='n{label}'><p>Archive {label}. <a role='doc-backlink' href='{page}#r{label}'>↩</a></p></aside>");
            let mut db = open_document_uploads_db(app).unwrap();
            persist_derived_document(
                app,
                &mut db,
                "abc123",
                url,
                "Garden",
                "html",
                source_html,
                &[],
                1,
                |_| Ok(()),
            )
            .unwrap();
            let snapshot = load_reader_snapshot(app, url).unwrap();
            let doc = parse_html_document(&snapshot.view_html);
            let p = doc.select_first("p").unwrap();
            let target = p.as_node();
            let plan = plan_block_with_emphasis(
                target,
                None,
                source_emphasis(target).unwrap(),
                &Footnotes::from_reader(&doc),
            )
            .unwrap()
            .with_source_language(lang);
            let note = format!("a data-pc=\"1\"><sup data-pc=\"2\">{label}</sup></a>");
            let mut draft =
                format!("<p>{prefix}<{tag} data-pc=\"0\">{words}</{tag}>{tail}</{note}</p>");
            match case {
                "wrong-id" => draft = draft.replace("</a data-pc=\"1\"", "</a data-pc=\"2\""),
                "changed-label" => draft = draft.replace(&format!(">{label}</sup>"), ">9</sup>"),
                "duplicate" => {
                    draft = draft.replace(&format!("</{note}"), &format!("<{note}</{note}"))
                }
                _ => (),
            }
            let original = target.to_string();
            let accepted = plan.replace_block(target, &draft).is_ok();
            assert_eq!(accepted, case == "captured", "{lang}/{case}");
            if !accepted {
                assert_eq!(target.to_string(), original);
                continue;
            }
            let request: TranslationStartRequest = serde_json::from_value(serde_json::json!({"documentUrl":url,"modelId":"hy-mt3-7b-q4-k-m","sourceLanguage":lang,"targetLanguage":"en","qualityMode":"balanced"})).unwrap();
            let result = persist_rendered(
                app,
                &request,
                &snapshot,
                "trial",
                "Garden".into(),
                doc.to_string(),
                2,
                0,
                None,
            )
            .unwrap();
            let reader = parse_html_document(
                load_reader_snapshot(app, &result.document_url)
                    .unwrap()
                    .view_html,
            );
            let block = reader.select_first("p").unwrap();
            assert_eq!(
                block.text_contents(),
                format!("{prefix}{words}{tail}{label}")
            );
            assert_eq!(
                block.as_node().select_first(tag).unwrap().text_contents(),
                if lang == "es" {
                    words.trim_end_matches('\'')
                } else {
                    words
                }
            );
            let reference = block.as_node().last_child().unwrap();
            assert_eq!(
                reference.select_first("sup").unwrap().text_contents(),
                label
            );
            for selector in ["a[role=doc-noteref]", "a[role=doc-backlink]"] {
                let expected = parse_html_document(&snapshot.view_html);
                let a = expected.select_first(selector).unwrap();
                let b = reader.select_first(selector).unwrap();
                assert_eq!(*a.attributes.borrow(), *b.attributes.borrow());
            }
            assert!(reader
                .select_first(&format!("aside#n{label} a[role=doc-backlink]"))
                .is_ok());
        }
    }
}

#[test]
fn localized_numeric_note_survives_reader_reopen_and_pair_export() {
    use crate::translation::{commands::tests::invoke, export_pair::exported_zip};
    use std::{
        fs,
        io::{Cursor, Read},
    };

    let (_dir, app, window) = fixture();
    let app = app.handle();
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("count.html");
    let source_html = "<html lang='fr'><p>Elle a compté 1&#8239;800<a id='r' href='#n' role='doc-noteref'><sup>3</sup></a>.</p><aside id='n'>Archives <a href='#r' role='doc-backlink'>↩</a></aside></html>";
    fs::write(&input, source_html).unwrap();
    let imported = invoke(
        &window,
        "document_uploads_import_paths",
        serde_json::json!({"request":{"paths":[input]}}),
    )
    .unwrap();
    let url = imported["imported"][0]["url"].as_str().unwrap();
    let snapshot = load_reader_snapshot(app, url).unwrap();
    let doc = parse_html_document(&snapshot.view_html);
    let paragraph = doc.select_first("p").unwrap();
    let plan = plan_block_with_emphasis(
        paragraph.as_node(),
        None,
        source_emphasis(paragraph.as_node()).unwrap(),
        &Footnotes::from_reader(&doc),
    )
    .unwrap()
    .with_source_language("fr");
    let draft = plan
        .model_input()
        .replace("Elle a compté 1\u{202f}800", "She counted 1,800");
    plan.replace_block(paragraph.as_node(), &draft).unwrap();
    let request = serde_json::from_value(serde_json::json!({
        "documentUrl":url,"modelId":"hy-mt3-7b-q4-k-m","sourceLanguage":"fr","targetLanguage":"en","qualityMode":"balanced"
    })).unwrap();
    let result = persist_rendered(
        app,
        &request,
        &snapshot,
        "test",
        "Count".into(),
        doc.to_string(),
        1,
        0,
        None,
    )
    .unwrap();

    let reopened = load_reader_snapshot(app, &result.document_url)
        .unwrap()
        .view_html;
    let mut zip = zip::ZipArchive::new(Cursor::new(exported_zip(app, &result.id))).unwrap();
    let mut exported = String::new();
    zip.by_name("english.html")
        .unwrap()
        .read_to_string(&mut exported)
        .unwrap();
    for html in [reopened, exported] {
        let reader = parse_html_document(html);
        let note = reader.select_first("a[role=doc-noteref]").unwrap();
        assert_eq!(note.attributes.borrow().get("href"), Some("#n"));
        assert_eq!(
            note.as_node().previous_sibling().unwrap().text_contents(),
            "She counted 1,800"
        );
        assert_eq!(note.text_contents(), "3");
        assert_eq!(
            reader
                .select_first("#n a[role=doc-backlink]")
                .unwrap()
                .attributes
                .borrow()
                .get("href"),
            Some("#r")
        );
    }
}
