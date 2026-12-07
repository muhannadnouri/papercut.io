//! Trial on already-restored English. Only the nested closing character may change parent.
use super::{Footnotes, NodeRef};
use crate::document_uploads::{open_document_uploads_db, persist_derived_document};
use crate::translation::{
    commands::tests::fixture, html::parse_html_document, source::load_reader_snapshot,
    storage::persist_rendered, types::TranslationStartRequest,
};

const QUOTES: &[char] = &['«', '»', '“', '”', '‘', '’', '"', '\''];

struct Edge {
    text: NodeRef,
    tail: NodeRef,
    mark: char,
    inside: bool,
    tag: String,
    reference: (String, String, String),
}

/// Require a single styled text run and a reciprocal endnote. Straight apostrophes
/// inside the run make quote identity ambiguous, even when the final glyph looks right.
fn edge(p: &NodeRef, notes: &Footnotes) -> Option<Edge> {
    let [prefix, style, tail, note]: [NodeRef; 4] =
        p.children().collect::<Vec<_>>().try_into().ok()?;
    let tag = style.as_element()?.name.local.to_string();
    let [text]: [NodeRef; 1] = style.children().collect::<Vec<_>>().try_into().ok()?;
    let prefix = prefix.as_text()?.borrow();
    let outer = match prefix.chars().next()? {
        '«' => '»',
        '“' => '”',
        '"' => '"',
        _ => return None,
    };
    let value = text.as_text()?.borrow();
    let (opening, mark) = match value.chars().next()? {
        '‘' => ('‘', '’'),
        '\'' => ('\'', '\''),
        _ => return None,
    };
    let inner = value.strip_prefix(opening)?;
    let inside = inner.ends_with(mark);
    let words = inner.strip_suffix(mark).unwrap_or(inner);
    let suffix = tail.as_text()?.borrow();
    let remaining = suffix.strip_suffix(outer)?.trim_end();
    let element = note.as_element()?;
    let attrs = element.attributes.borrow();
    let label = note.text_contents();
    let [sup]: [NodeRef; 1] = note.children().collect::<Vec<_>>().try_into().ok()?;
    if !matches!(tag.as_str(), "em" | "strong")
        || prefix.chars().skip(1).any(|c| QUOTES.contains(&c))
        || words.contains(QUOTES)
        || !words.ends_with(['.', '!', '?'])
        || !(if inside {
            remaining.is_empty()
        } else {
            remaining == mark.to_string()
        })
        || element.name.local.as_ref() != "a"
        || attrs.get("role") != Some("doc-noteref")
        || attrs.get("href")?.starts_with('#')
        || !notes.recognizes(attrs.get("href")?)
        || sup.as_element()?.name.local.as_ref() != "sup"
        || label.is_empty()
        || !label.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(Edge {
        text: text.clone(),
        tail: tail.clone(),
        mark,
        inside,
        tag,
        reference: (
            attrs.get("id")?.to_owned(),
            attrs.get("href")?.to_owned(),
            label,
        ),
    })
}

fn correct(
    source: &NodeRef,
    draft: &NodeRef,
    source_notes: &Footnotes,
    draft_notes: &Footnotes,
) -> bool {
    if !draft.as_element().is_some_and(|e| {
        e.attributes.borrow().get("lang") == Some("en")
            && e.attributes
                .borrow()
                .get("data-papercut-translation-review")
                .is_none()
    }) {
        return false;
    }
    let (Some(s), Some(d)) = (edge(source, source_notes), edge(draft, draft_notes)) else {
        return false;
    };
    if s.inside == d.inside || s.tag != d.tag || s.reference != d.reference {
        return false;
    }
    let mut text = d.text.as_text().unwrap().borrow_mut();
    let mut tail = d.tail.as_text().unwrap().borrow_mut();
    if d.inside {
        text.pop();
        tail.insert(0, d.mark);
    } else {
        tail.remove(0);
        text.push(d.mark);
    }
    true
}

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
        let request:TranslationStartRequest=serde_json::from_value(serde_json::json!({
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
            let doc = parse_html_document(&english);
            let notes = Footnotes::from_reader(&doc);
            let before = doc.text_contents();
            let mut changed = Vec::new();
            for (i, (s, d)) in src
                .select("p")
                .unwrap()
                .zip(doc.select("p").unwrap())
                .enumerate()
            {
                if correct(s.as_node(), d.as_node(), &src_notes, &notes) {
                    changed.push(i);
                }
            }
            assert_eq!(changed, if pass == 1 { vec![0, 1] } else { vec![] });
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
