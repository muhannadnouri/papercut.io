//! Candidate replay only. All repaired drafts still go through production restoration.
use super::*;
use crate::document_uploads::{open_document_uploads_db, persist_derived_document};
use crate::translation::{
    commands::tests::fixture, html::parse_html_document, source::load_reader_snapshot,
    storage::persist_rendered, types::TranslationStartRequest,
};

/// The source owns the complete terminal note. A matching suffix makes the
/// missing opening tag unambiguous without interpreting malformed HTML.
fn repaired(plan: &ParagraphPlan, draft: &str) -> Option<String> {
    if !matches!(plan.finish_prose(draft), Err("xml-unclosed-tag")) {
        return None;
    }
    let mut anchors = plan
        .markers
        .iter()
        .enumerate()
        .filter(|(_, m)| m.tag == "a");
    let (id, marker) = anchors.next()?;
    let el = marker.element.as_ref()?.as_element()?;
    let attrs = el.attributes.borrow();
    if anchors.next().is_some()
        || !marker.local_note
        || attrs.get("role") != Some("doc-noteref")
        || attrs.get("href")?.starts_with('#')
    {
        return None;
    }
    let label = marker.fixed_label.as_ref()?;
    if label.is_empty() || !label.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let suffix = format!(
        "a data-pc=\"{id}\"><sup data-pc=\"{}\">{label}</sup></a></p>",
        id + 1
    );
    if !plan.model_input().ends_with(&format!("<{suffix}")) {
        return None;
    }
    let prefix = draft.strip_suffix(&format!("</{suffix}"))?;
    Some(format!("{prefix}<{suffix}"))
}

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
            assert!(plan.replace_block(target, &draft).is_err());
            let accepted =
                repaired(&plan, &draft).is_some_and(|s| plan.replace_block(target, &s).is_ok());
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
