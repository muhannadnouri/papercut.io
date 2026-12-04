//! Research grammar for canonical ParagraphPlan XML. Only adjacent leaf emphasis
//! siblings may trade places. Link, note and nested element ownership stays fixed.

fn emphasis(node: roxmltree::Node<'_, '_>) -> bool {
    matches!(node.tag_name().name(), "em" | "strong") && !node.children().any(|c| c.is_element())
}

fn expression(node: roxmltree::Node<'_, '_>, input: &str) -> String {
    let bytes = &input[node.range()];
    let open = serde_json::to_string(&bytes[..=bytes.find('>').unwrap()]).unwrap();
    let close = serde_json::to_string(&format!("</{}>", node.tag_name().name())).unwrap();
    let gap = |text: &str| {
        if node.tag_name().name() != "p" && text.chars().any(char::is_alphanumeric) {
            "worded"
        } else {
            "prose"
        }
    };
    let mut children = node.children().filter(|c| c.is_element()).peekable();
    let mut parts = vec![open];
    let mut previous = node.first_child();
    while let Some(child) = children.next() {
        parts.push(
            gap(previous
                .filter(|n| n.is_text())
                .and_then(|n| n.text())
                .unwrap_or(""))
            .into(),
        );
        let first = expression(child, input);
        previous = child.next_sibling();
        // Consume disjoint pairs to bound the number of alternatives in a long run.
        if let Some(next) = children.next_if(|next| {
            emphasis(child)
                && emphasis(*next)
                && input[child.range().end..next.range().start]
                    .trim()
                    .is_empty()
        }) {
            let second = expression(next, input);
            parts.push(format!("({first} prose {second} | {second} prose {first})"));
            previous = next.next_sibling();
        } else {
            parts.push(first);
        }
    }
    parts.push(
        gap(previous
            .filter(|n| n.is_text())
            .and_then(|n| n.text())
            .unwrap_or(""))
        .into(),
    );
    parts.push(close);
    parts.join(" ")
}

pub(super) fn grammar(input: &str) -> String {
    let doc = roxmltree::Document::parse(input).expect("canonical model input");
    format!("root ::= {}\n", expression(doc.root_element(), input))
        + r#"prose ::= ([^<>&\x00-\x1f] | entity)*
entity ::= "&amp;" | "&lt;" | "&gt;" | "&quot;" | "&apos;"
worded ::= ([^<>&\x00-\x1fA-Za-z0-9\u00c0-\u00d6\u00d8-\u00f6\u00f8-\u00ff] | entity)* [A-Za-z0-9\u00c0-\u00d6\u00d8-\u00f6\u00f8-\u00ff] prose"#
}

#[test]
fn alternatives_keep_ids_and_require_content_without_crossing_protected_markup() {
    let a = r#"<em data-pc="0">"#;
    let b = r#"<strong data-pc="1">"#;
    let root = |s: &str| grammar(s).lines().next().unwrap().to_owned();
    let pair = root(&format!("<p>{a}petite</em> {b}porte</strong></p>"));
    let marked = |tag: &str, end: &str| {
        format!(
            "{} worded {}",
            serde_json::to_string(tag).unwrap(),
            serde_json::to_string(end).unwrap()
        )
    };
    let (em, bold) = (marked(a, "</em>"), marked(b, "</strong>"));
    assert!(pair.contains(&format!("({em} prose {bold} | {bold} prose {em})")));
    for middle in [" et ", ", ", r#"<a data-pc="2">1</a>"#] {
        assert!(!root(&format!("<p>{a}petite</em>{middle}{b}porte</strong></p>")).contains('|'));
    }
    let nested = root(&format!("<p>{a}{b}porte</strong></em></p>"));
    assert!(!nested.contains('|'));
    assert_eq!(nested.matches("worded").count(), 1);
}
