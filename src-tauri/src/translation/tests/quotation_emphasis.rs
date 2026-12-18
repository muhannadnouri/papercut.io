//! Exercise the validated restore path with deterministic model output and real Library writes.
use super::{Footnotes, NodeRef};
use crate::document_uploads::{open_document_uploads_db, persist_derived_document};
use crate::translation::{
    commands::tests::fixture, html::parse_html_document, source::load_reader_snapshot,
    storage::persist_rendered, types::TranslationStartRequest,
};

#[test]
fn nested_quote_emphasis_survives_two_library_saves() {
    for (lang, words) in [("es", "sigue cerrado"), ("fr", "reste fermé")] {
        let (_dir, app, _window) = fixture();
        let app = app.handle();
        let url = "/uploads/abc123.html";
        let mut original = String::new();
        let mut english = String::new();
        let mut expected = String::new();
        for (i, (styled, draft, answer)) in [
            (false, "'closed.'</em>\"", "'closed.</em>'\""),
            (true, "'closed.</em>'\"", "'closed.'</em>\""),
            (false, "'closed.</em>'\"", "'closed.</em>'\""),
            (true, "'closed.'</em>\"", "'closed.'</em>\""),
            (false, "'closed.'</em>''", "'closed.'</em>''"),
            (false, "'it's closed.'</em>\"", "'it's closed.'</em>\""),
            (false, "'closed.'</em>\"", "'closed.'</em>\""), // broken backlink
        ]
        .iter()
        .enumerate()
        {
            let page = "https://example.org/report";
            let note =
                format!("<a rel='noopener noreferrer' id='r{i}' href='{page}#n{i}' role='doc-noteref'><sup>{i}</sup></a>");
            let back = if i == 6 {
                "missing".into()
            } else {
                format!("r{i}")
            };
            let end=format!("{note}</p><aside id='n{i}'><a rel='noopener noreferrer' role='doc-backlink' href='{page}#{back}'>↩</a></aside>");
            let tag = if *styled { "strong" } else { "em" };
            let finish = if *styled {
                format!("’</{tag}>")
            } else {
                format!("</{tag}>’")
            };
            let draft = draft.replace("</em>", &format!("</{tag}>"));
            let answer = answer.replace("</em>", &format!("</{tag}>"));
            original += &format!("<p>«Avis: <{tag}>‘{words}.{finish}»{end}");
            english += &format!("<p lang='en'>\"Notice: <{tag}>{draft}{end}");
            expected += &format!("<p lang='en'>\"Notice: <{tag}>{answer}{end}");
        }
        let mut db = open_document_uploads_db(app).unwrap();
        persist_derived_document(
            app,
            &mut db,
            "abc123",
            url,
            "Notice",
            "html",
            original,
            &[],
            1,
            |_| Ok(()),
        )
        .unwrap();
        let source = load_reader_snapshot(app, url).unwrap();
        let mut request:TranslationStartRequest=serde_json::from_value(serde_json::json!({
            "documentUrl":url,"modelId":"hy-mt3-7b-q4-k-m","sourceLanguage":lang,"targetLanguage":"en","qualityMode":"balanced"
        })).unwrap();
        let src = parse_html_document(&source.view_html);
        let src_notes = Footnotes::from_reader(&src);
        let body = |doc: &NodeRef| doc.select_first("body").unwrap().as_node().clone();
        // The Library adds section indexes and normalizes link attributes. Apply its
        // own reader normalization to the independently authored expected document.
        let oracle_url = "/uploads/abc456.html";
        persist_derived_document(
            app,
            &mut db,
            "abc456",
            oracle_url,
            "Expected",
            "html",
            expected,
            &[],
            1,
            |_| Ok(()),
        )
        .unwrap();
        let expected = body(&parse_html_document(
            load_reader_snapshot(app, oracle_url).unwrap().view_html,
        ));
        for pass in 1..=2 {
            // Save the same rendered English into a second distinct variant.
            request.model_id = if pass == 1 {
                "hy-mt3-7b-q4-k-m"
            } else {
                "hy-mt3-7b-q8-0"
            }
            .into();
            let doc = parse_html_document(&english);
            let before = doc.text_contents();
            let targets: Vec<_> = doc.select("p").unwrap().collect();
            assert_eq!(targets.len(), 7);
            for (s, d) in src.select("p").unwrap().zip(targets) {
                let source_block = s.as_node();
                let plan = super::plan_block_with_emphasis(
                    source_block,
                    None,
                    super::source_emphasis(source_block).unwrap(),
                    &src_notes,
                )
                .unwrap();
                // Feed the reopened English back through the same marked-output
                // contract on the second save. Source-owned tags come from the plan.
                let source_tag = source_block.select_first("em,strong").unwrap();
                let tag = source_tag.name.local.as_ref();
                let draft_tag = d.as_node().select_first("em,strong").unwrap();
                let prefix = d.as_node().first_child().unwrap().text_contents();
                let tail = draft_tag.as_node().next_sibling().unwrap().text_contents();
                let input = plan.model_input();
                let note = input.find("<a data-pc=").unwrap();
                let output = format!(
                    "<p>{prefix}<{tag} data-pc=\"0\">{}</{tag}>{tail}{}",
                    draft_tag.text_contents(),
                    &input[note..]
                );
                let target = parse_html_document(source_block.to_string());
                let target = target.select_first("p").unwrap();
                if pass == 1 {
                    let missing_note =
                        format!("{}</p>", output.split_once("<a data-pc=").unwrap().0);
                    let original = target.as_node().to_string();
                    assert!(plan.replace_block(target.as_node(), &missing_note).is_err());
                    assert_eq!(target.as_node().to_string(), original);
                }
                plan.replace_block(target.as_node(), &output).unwrap();
                for child in d.as_node().children() {
                    child.detach();
                }
                for child in target.as_node().children() {
                    d.as_node().append(child);
                }
            }
            assert_eq!(doc.text_contents(), before);
            let saved = persist_rendered(
                app,
                &request,
                &source,
                &pass.to_string(),
                "Notice".into(),
                doc.to_string(),
                7,
                0,
                None,
            )
            .unwrap();
            english = load_reader_snapshot(app, &saved.document_url)
                .unwrap()
                .view_html;
            // Attribute order can change during HTML serialization. Compare the
            // reopened DOM, including text-node boundaries, element ends and link targets.
            use kuchikiki::iter::NodeEdge::{End, Start};
            let reopened = body(&parse_html_document(&english));
            let mut actual = reopened.traverse();
            for edge in expected.traverse() {
                match (edge, actual.next()) {
                    (Start(a), Some(Start(b))) => assert_eq!(a.data(), b.data()),
                    (End(_), Some(End(_))) => (),
                    _ => panic!("reader tree changed on save {pass}"),
                }
            }
            assert!(actual.next().is_none());
        }
    }
}
