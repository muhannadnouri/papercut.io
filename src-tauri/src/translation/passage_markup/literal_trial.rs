//! Offline experiment for short inline code in reader prose. The ordinary planner
//! still refuses these blocks. The experimental path allows one whole-block draft.
use super::*;

const CONTROLS: [(&str, &str); 4] = [
    (
        "es",
        r##"<p>Si <code>verde</code> falla, no borres <code>verde</code>. Abre <a href="#log">el registro</a>.</p>"##,
    ),
    (
        "fr",
        r##"<p>Si <code>nord</code> manque, ne copiez pas <code>sud</code> dans <a href="#file">le fichier</a>.</p>"##,
    ),
    (
        "es",
        r##"<p>No uses <a href="#manual"><code>uno</code></a>: escribe <code>dos</code>.</p>"##,
    ),
    (
        "fr",
        r##"<p>Le <a href="#journal">journal</a> affiche <code>non</code>, puis <code>non</code>, mais ne ferme pas la fenêtre.</p>"##,
    ),
];

fn literal_plan(block: &NodeRef) -> Result<ParagraphPlan, String> {
    // Keep the archived code benchmark comparable to its original link policy.
    if block
        .select("a:not([href])")
        .unwrap()
        .any(|a| !is_empty_destination(a.as_node()))
    {
        return Err(UNSUPPORTED.into());
    }
    let marks = source_emphasis_with_literals(block, true)?;
    if !block
        .as_element()
        .is_some_and(|e| matches!(e.name.local.as_ref(), "p" | "li"))
    {
        return Err(UNSUPPORTED.into());
    }
    let codes: Vec<_> = block.select("code").unwrap().collect();
    if block.text_contents().contains(TOKEN_PREFIX)
        || codes.is_empty()
        || codes.iter().any(|code| {
            let value = code.text_contents();
            value.is_empty()
                || value.len() > 80
                || !value
                    .chars()
                    .all(|c| c.is_alphanumeric() || "_.:-".contains(c))
                || code.as_node().children().any(|n| n.as_text().is_none())
        })
        || !block
            .descendants()
            .filter(|n| n.as_text().is_some())
            .any(|t| {
                t.text_contents().chars().any(char::is_alphabetic)
                    && !t.ancestors().any(|n| {
                        n.as_element()
                            .is_some_and(|e| e.name.local.as_ref() == "code")
                    })
            })
    {
        return Err(UNSUPPORTED.into());
    }
    plan_block_with_emphasis(block, None, marks)
}

/// Flatten presentational wrappers only in the planning copy. Any other child
/// or span attribute stays visible to the ordinary literal gate.
fn transparent_span_plan(source: &NodeRef) -> Result<ParagraphPlan, String> {
    let copy = parse_html_document(&source.to_string());
    let block = copy.select_first("body > *").unwrap();
    for span in block
        .as_node()
        .select("code > span")
        .unwrap()
        .collect::<Vec<_>>()
    {
        if span.attributes.borrow().map.is_empty()
            && span.as_node().children().all(|n| n.as_text().is_some())
        {
            for text in span.as_node().children() {
                span.as_node().insert_before(text);
            }
            span.as_node().detach();
        }
    }
    literal_plan(block.as_node())
}

// French typography can put a space before punctuation. Preserve the punctuation
// sequence and whether an adjoining word touches the code.
#[derive(PartialEq)]
enum Edge {
    End,
    Word { touches: bool },
    Punctuation(String),
}

fn edge(chars: impl Iterator<Item = char>) -> Edge {
    let mut chars = chars.peekable();
    let touches = !chars.peek().is_some_and(|c| c.is_whitespace());
    while chars.next_if(|c| c.is_whitespace()).is_some() {}
    match chars.peek() {
        None => Edge::End,
        Some(c) if c.is_alphanumeric() => Edge::Word { touches },
        _ => Edge::Punctuation(
            chars
                .take_while(|c| !c.is_alphanumeric() && !c.is_whitespace())
                .collect(),
        ),
    }
}

// The whole noun and punctuation must be in the adjacent text node so this
// exception cannot reach through a note, another marker, or a later clause.
fn punctuation_after_noun(code: &NodeRef, suffix: &str, expected: &str) -> Option<Edge> {
    if !matches!(expected, "." | "," | ":" | ";") {
        return None;
    }
    let sibling = code.next_sibling()?;
    let text = sibling.as_text()?.borrow();
    let rest = text.strip_prefix(' ')?;
    let end = rest.find(|c: char| !c.is_ascii_alphabetic())?;
    if !matches!(
        &rest[..end],
        "statement" | "statements" | "clause" | "clauses" | "function" | "functions"
    ) {
        return None;
    }
    if !rest[end..].trim_start().starts_with(expected) {
        return None;
    }
    let following = edge(suffix[1 + end..].chars());
    matches!(&following, Edge::Punctuation(p) if p == expected).then_some(following)
}

// Compare visible text on either side, even for a literal nested inside a link.
fn literal_edges(
    block: &NodeRef,
    source_edges: Option<&[(String, Edge, Edge)]>,
) -> Vec<(String, Edge, Edge)> {
    let mut text = String::new();
    let mut literals = Vec::new();
    for n in block.descendants() {
        if let Some(el) = n.as_element() {
            if el.name.local.as_ref() == "code" {
                literals.push((text.len(), n));
            }
        } else if let Some(t) = n.as_text() {
            text.push_str(&t.borrow());
        }
    }
    literals
        .into_iter()
        .enumerate()
        .map(|(i, (offset, node))| {
            let value = node.text_contents();
            let before = edge(text[..offset].chars().rev());
            let suffix = &text[offset + value.len()..];
            let mut after = edge(suffix.chars());
            if let Some((_, _, Edge::Punctuation(expected))) =
                source_edges.and_then(|edges| edges.get(i))
            {
                if let Some(punctuation) = punctuation_after_noun(&node, suffix, expected) {
                    after = punctuation;
                }
            }
            (value, before, after)
        })
        .collect()
}

const TOKEN_PREFIX: &str = "PC_LITERAL_";

fn masked_input(plan: &ParagraphPlan) -> String {
    let mut input = plan.model_input().to_string();
    for (id, marker) in plan
        .markers
        .iter()
        .enumerate()
        .filter(|(_, m)| m.tag == "code")
    {
        let tag = format!(r#"<code data-pc="{id}">"#);
        let value = marker.fixed_label.as_deref().unwrap();
        input = input.replace(
            &format!("{tag}{value}</code>"),
            &format!("{tag}{TOKEN_PREFIX}{id}</code>"),
        );
    }
    input
}

fn unmask(plan: &ParagraphPlan, draft: &str) -> Result<String, &'static str> {
    let mut xml = format!("<envelope>{draft}</envelope>");
    let doc = roxmltree::Document::parse(&xml).map_err(|_| "xml")?;
    let mut replacements = Vec::new();
    for n in doc.descendants().filter(|n| n.is_text()) {
        let parent = n.parent_element().ok_or("literal-identity")?;
        if parent.has_tag_name("code") {
            let id = marker_id(parent).ok_or("literal-identity")?;
            let marker = plan
                .markers
                .get(id)
                .filter(|m| m.tag == "code")
                .ok_or("literal-identity")?;
            if n.text() != Some(&format!("{TOKEN_PREFIX}{id}")) || parent.children().count() != 1 {
                return Err("literal-identity");
            }
            replacements.push((n.range(), marker.fixed_label.as_deref().unwrap()));
        } else if n.text().unwrap_or_default().contains(TOKEN_PREFIX) {
            return Err("literal-duplication");
        }
    }
    for (range, literal) in replacements.into_iter().rev() {
        // The source literal alphabet excludes XML metacharacters.
        xml.replace_range(range, literal);
    }
    Ok(xml["<envelope>".len()..xml.len() - "</envelope>".len()].to_owned())
}

fn restore(plan: &ParagraphPlan, block: &NodeRef, draft: &str) -> Result<NodeRef, &'static str> {
    restore_with_noun_rule(plan, block, draft, false)
}

fn restore_with_noun_rule(
    plan: &ParagraphPlan,
    block: &NodeRef,
    draft: &str,
    allow_noun: bool,
) -> Result<NodeRef, &'static str> {
    let xml = format!("<envelope>{draft}</envelope>");
    let doc = roxmltree::Document::parse(&xml).map_err(|_| "xml")?;
    let ids = plan
        .markers
        .iter()
        .enumerate()
        .filter(|(_, m)| m.tag == "code")
        .map(|(id, _)| Some(id));
    let returned = doc.descendants().filter(|n| n.has_tag_name("code"));
    if !returned.clone().map(marker_id).eq(ids)
        || returned.into_iter().any(|n| {
            let source = &plan.markers[marker_id(n).unwrap()];
            n.children().count() != 1 || n.text() != source.fixed_label.as_deref()
        })
    {
        return Err("literal-identity");
    }
    let copy = parse_html_document(&block.to_string());
    let target = copy.select_first("body > *").unwrap().as_node().clone();
    let originals: Vec<_> = target.select("code").unwrap().collect();
    plan.replace_block(&target, draft)?;
    let source_edges = literal_edges(block, None);
    if source_edges != literal_edges(&target, allow_noun.then_some(source_edges.as_slice())) {
        return Err("literal-punctuation");
    }
    let source_text = block.text_contents();
    let target_text = target.text_contents();
    for marker in plan.markers.iter().filter(|m| m.tag == "code") {
        let value = marker.fixed_label.as_deref().unwrap();
        if source_text.matches(value).count() != target_text.matches(value).count() {
            return Err("literal-duplication");
        }
    }
    // Only validated occurrence order identifies which source subtree belongs here.
    let replacements: Vec<_> = target.select("code").unwrap().collect();
    if originals.len() != replacements.len() {
        return Err("literal-identity");
    }
    for (code, original) in replacements.into_iter().zip(originals) {
        code.as_node().insert_before(original.as_node().clone());
        code.as_node().detach();
    }
    Ok(target)
}

#[test]
fn only_text_wrappers_are_transparent_and_the_original_subtrees_are_restored() {
    for protected in [
        "<span id='dest'>uno</span>",
        "<span lang='es'>uno</span>",
        "<span><a href='#dest'>uno</a></span>",
        "<span><strong>uno</strong></span>",
        "<span><em>uno</em></span>",
        "<span class='term'>uno</span>",
        "<span style='font-style:italic'>uno</span>",
        "<span>u<span>no</span></span>",
    ] {
        let doc = parse_html_document(&format!(
            "<p>Lee <code><span>dos</span></code> y <code>{protected}</code>.</p>"
        ));
        let node = doc.select_first("p").unwrap();
        let before = node.as_node().to_string();
        assert!(
            transparent_span_plan(node.as_node()).is_err(),
            "{protected}"
        );
        assert_eq!(before, node.as_node().to_string());
    }
    let doc = parse_html_document(
        "<p>Lee <code><span>u</span>no</code> y <code>u<span>no</span></code>.</p>",
    );
    let p = doc.select_first("p").unwrap();
    let node = p.as_node();
    let before = node.to_string();
    let plan = transparent_span_plan(node).unwrap();
    let masked = masked_input(&plan)
        .replace("Lee ", "Read ")
        .replace(" y ", " and ");
    let restored = restore(&plan, node, &unmask(&plan, &masked).unwrap()).unwrap();
    assert_eq!(
        restored.to_string(),
        before.replace("Lee ", "Read ").replace(" y ", " and ")
    );
    assert!(unmask(&plan, &masked.replace("PC_LITERAL_1", "PC_LITERAL_0")).is_err());
    assert_eq!(node.to_string(), before);
}

#[test]
fn confines_literal_changes_to_single_prose_blocks() {
    let source = parse_html_document(CONTROLS[2].1);
    let block = source.select_first("p").unwrap();
    let plan = literal_plan(block.as_node()).unwrap();
    assert!(plan_block(block.as_node(), None).is_err());
    let masked = masked_input(&plan);
    let expanded = unmask(&plan, &masked).unwrap();
    assert_eq!(expanded, plan.model_input());
    assert!(unmask(&plan, &masked.replace("PC_LITERAL_1", "PC_LITERAL_2")).is_err());
    assert!(unmask(&plan, &masked.replace("</p>", "PC_LITERAL_1</p>")).is_err());
    let good = r##"<p>Do not use <a data-pc="0"><code data-pc="1">uno</code></a>: type <code data-pc="2">dos</code>.</p>"##;
    let restored = restore(&plan, block.as_node(), good).unwrap();
    assert_eq!(
        restored
            .select_first("a")
            .unwrap()
            .attributes
            .borrow()
            .get("href"),
        Some("#manual")
    );
    for bad in [
        good.replace("uno", "one"),
        good.replace("uno", " uno"),
        good.replace("</a>:", "</a>"),
        good.replace("type ", "type uno "),
        good.replace("type ", "type"),
        good.replace("</a>:", "</a>::"),
        good.replace("pc=\"1\"", "pc=\"2\""),
    ] {
        assert!(restore(&plan, block.as_node(), &bad).is_err(), "{bad}");
    }
    for html in [
        "<pre>run <code>cmd</code></pre>",
        "<p><code>example</code>.</p>",
        "<p>Run <code>a b</code>.</p>",
        "<p>Run <code><b>cmd</b></code>.</p>",
        "<p>Run <code>a</code>, PC_LITERAL_1.</p>",
    ] {
        let doc = parse_html_document(html);
        assert!(literal_plan(doc.select_first("body > *").unwrap().as_node()).is_err());
    }
}

#[test]
fn repeated_literal_ids_identify_their_original_occurrences() {
    let doc = parse_html_document(CONTROLS[0].1);
    let block = doc.select_first("p").unwrap();
    let plan = literal_plan(block.as_node()).unwrap();
    let reordered = r#"<p>If <code data-pc="1">verde</code> fails, do not delete <code data-pc="0">verde</code>. Open <a data-pc="2">the log</a>.</p>"#;
    assert_eq!(
        restore(&plan, block.as_node(), reordered).err(),
        Some("literal-identity")
    );
}

#[test]
#[ignore = "requires public retained MDN snapshots and local Hy on Intel Vulkan"]
fn replay_immutable_code_panel() {
    use crate::translation::hy_mt3::Session;
    let directory = std::path::PathBuf::from(std::env::var_os("PAPERCUT_TEST_MDN_DIR").unwrap());
    let mut rows = Vec::new();
    for (lang, expected) in [("es", 2), ("fr", 7)] {
        let original =
            std::fs::read_to_string(directory.join(format!("{lang}-news.html"))).unwrap();
        let article = parse_html_document(&original);
        let transcripts: Vec<_> = article.select("pre").unwrap().collect();
        assert_eq!(transcripts.len(), if lang == "fr" { 2 } else { 0 });
        for transcript in transcripts {
            let node = transcript.as_node();
            let before = node.to_string();
            assert!(literal_plan(node).is_err());
            assert_eq!(node.to_string(), before);
        }
        let saved = std::fs::read_to_string(directory.join(format!("{lang}-news.saved"))).unwrap();
        let doc = parse_html_document(&saved);
        let retained: Vec<_> = doc
            .select("p, li")
            .unwrap()
            .filter(|b| {
                b.attributes.borrow().get("data-papercut-retention-reason")
                    == Some("unsupported-source")
                    && !b
                        .as_node()
                        .descendants()
                        .any(|n| n.as_element().is_some_and(|e| e.name.local.as_ref() == "p"))
                    && b.as_node().select_first("code").is_ok()
            })
            .collect();
        assert_eq!(retained.len(), expected);
        for block in retained {
            let node = block.as_node();
            node.select_first("span[data-papercut-translation-review=label]")
                .unwrap()
                .as_node()
                .detach();
            let mut attrs = block.attributes.borrow_mut();
            attrs.remove("data-papercut-translation-review");
            attrs.remove("data-papercut-retention-reason");
            drop(attrs);
            rows.push((lang.to_string(), node.to_string()));
        }
    }
    rows.extend(
        CONTROLS
            .iter()
            .map(|(lang, html)| (lang.to_string(), html.to_string())),
    );
    let path = std::path::PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap());
    let model = Session::load(&path, true).unwrap();
    assert!(
        model.device.contains("Intel") && model.device.contains("Vulkan"),
        "{}",
        model.device
    );
    eprintln!("device={}", model.device);
    let masked = std::env::var("PAPERCUT_TEST_LITERAL_ARM").as_deref() == Ok("masked");
    for (lang, html) in rows {
        let source = parse_html_document(&html);
        let block = source.select_first("body > *").unwrap();
        let plan = literal_plan(block.as_node())
            .unwrap()
            .with_source_language(&lang);
        assert!(plan.keeps_destinations(block.as_node()));
        let input = if masked {
            masked_input(&plan)
        } else {
            plan.model_input().to_string()
        };
        let draft = model.generate(&lang, &input, || Ok(())).unwrap().unwrap();
        let expanded = if masked {
            unmask(&plan, &draft)
        } else {
            Ok(draft.clone())
        };
        let result = expanded
            .and_then(|raw| restore(&plan, block.as_node(), &raw))
            .map(|n| n.to_string());
        println!("row={}", serde_json::json!([lang, input, draft, result]));
    }
}

/// Freeze the masked rule and all source selections before looking at any draft.
/// Run on authored markup, keeping importer and planner refusals in the denominator.
#[test]
#[ignore = "requires the four public article snapshots and a local Intel Vulkan model"]
fn replay_masked_code_holdout() {
    use crate::document_uploads::prepare_html_document;
    use crate::translation::hy_mt3::Session;
    let dir = std::path::PathBuf::from(std::env::var_os("PAPERCUT_TEST_HOLDOUT_DIR").unwrap());
    let path = std::path::PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap());
    let model = Session::load(&path, true).unwrap();
    assert!(model.device.contains("Intel") && model.device.contains("Vulkan"));
    let mut panel = Vec::new();
    for (file, lang, indices) in [
        ("es-array", "es", &[0, 1, 2, 3, 4][..]),
        ("fr-number", "fr", &[0, 1, 2, 3, 4][..]),
        ("es", "es", &[0, 1, 2, 3, 4, 5][..]),
        ("fr", "fr", &[9, 12, 14, 15, 20, 21][..]),
    ] {
        let raw = std::fs::read_to_string(dir.join(format!("{file}.html"))).unwrap();
        let article = parse_html_document(&raw);
        let rows: Vec<_> = article
            .select("main p, div[role=main] p")
            .unwrap()
            .filter(|p| p.as_node().select_first("code").is_ok())
            .collect();
        for &i in indices {
            panel.push((format!("{file}-{i}"), lang, rows[i].as_node().to_string()));
        }
    }
    for (id, lang, body) in [
        ("es-writer", "es", "Antes de que <code>uno</code> lea el registro, <a href='#two'><code>dos</code></a> debe <em>escribirlo</em>."),
        ("es-reader", "es", "Antes de que <code>uno</code> escriba el registro, <a href='#two'><code>dos</code></a> debe <em>leerlo</em>."),
        ("fr-source", "fr", "Copiez le contenu de <code>nord</code> vers <a href='#south'><code>sud</code></a> sans <strong>effacer la source</strong>."),
        ("fr-target", "fr", "Remplacez le contenu de <code>nord</code> par celui de <a href='#south'><code>sud</code></a> sans <strong>effacer la source</strong>."),
    ] {
        panel.push((id.into(), lang, format!("<p>{body}</p>")));
    }
    use sha2::{Digest, Sha256};
    let spans_only =
        std::env::var("PAPERCUT_TEST_LITERAL_ARM").as_deref() == Ok("transparent-spans");
    let mut candidates = Vec::new();
    let mut fingerprint = Sha256::new();
    for (index, (id, lang, markup)) in panel.into_iter().enumerate() {
        let prepared = prepare_html_document(&markup);
        let source = parse_html_document(&prepared.view_html);
        let node = source.select_first("p").unwrap();
        let node = node.as_node();
        assert!(
            plan_block(node, None).is_err(),
            "{id}: unexpected baseline acceptance"
        );
        if index < 22 {
            fingerprint.update(node.to_string().as_bytes());
            fingerprint.update([0]);
        }
        let probe = transparent_span_plan(node);
        let wrapper_probe = probe.is_ok();
        let plan = if spans_only {
            if !wrapper_probe || literal_plan(node).is_ok() {
                continue;
            }
            candidates.push(id.clone());
            probe
        } else {
            literal_plan(node)
        };
        let result = plan.and_then(|plan| {
            let plan = plan.with_source_language(lang);
            if !plan.keeps_destinations(node) {
                return Err("destination".into());
            }
            let draft = model
                .generate(lang, &masked_input(&plan), || Ok(()))
                .unwrap()
                .unwrap();
            let restored = unmask(&plan, &draft)
                .and_then(|raw| restore(&plan, node, &raw))
                .map(|n| n.to_string());
            Ok((draft, restored))
        });
        println!(
            "holdout={}",
            serde_json::json!([id, lang, node.to_string(), result, wrapper_probe])
        );
    }
    if spans_only {
        assert_eq!(candidates, ["es-3", "fr-9", "fr-14"]);
    }
    assert_eq!(
        format!("{:x}", fingerprint.finalize()),
        "6e15f05b6fd953e4f6500f8220de27d7cac16b90ab3395f73605ff35d0d2978b",
        "the published selection or import markup has changed"
    );
}

#[test]
fn replay_punctuation_on_saved_drafts_and_contrast_cases() {
    #[derive(serde::Deserialize)]
    struct Row {
        id: String,
        source: String,
        draft: String,
    }
    let rows: Vec<Row> =
        serde_json::from_str(include_str!("fixtures/inline_code_drafts.json")).unwrap();
    const P: Option<&str> = Some("literal-punctuation");
    const D: Option<&str> = Some("literal-duplication");
    let expect = |id: &str, source: &str, draft: &str, baseline, candidate| {
        let doc = parse_html_document(source);
        let block = doc.select_first("p").unwrap();
        let block = block.as_node();
        let plan = transparent_span_plan(block)
            .unwrap()
            .with_source_language(if id.starts_with("fr") { "fr" } else { "es" });
        for (allow, expected) in [(false, baseline), (true, candidate)] {
            let result = unmask(&plan, draft)
                .and_then(|expanded| restore_with_noun_rule(&plan, block, &expanded, allow));
            assert_eq!(result.err(), expected, "{id}, noun rule enabled: {allow}");
        }
    };
    assert_eq!(
        rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["es-3", "fr-9", "fr-14"]
    );
    for (row, expected) in rows.iter().zip([P, P, D]) {
        expect(&row.id, &row.source, &row.draft, P, expected);
    }

    // Start adverse variants from an accepted English paraphrase; otherwise
    // each mutation would be refused for the same unrelated punctuation.
    let es = &rows[0];
    let positive = es
        .draft
        .replace("you might find the", "you might benefit from the")
        .replace("statement useful.", "statement.");
    expect("one noun", &es.source, &positive, P, None);
    let change = |id, from: &str, to: &str, outcome| {
        assert!(positive.contains(from));
        expect(id, &es.source, &positive.replacen(from, to, 1), P, outcome);
    };
    change("changed condition", "same value", "different value", None);
    change(
        "wrong clause",
        "you might benefit from the",
        "you might benefit from this comparison. Disable the",
        None,
    );
    change("missing period", "statement.", "statement", P);
    change("changed punctuation", "statement.", "statement;", P);
    let fr = &rows[1];
    let note = r#"<a data-pc="4">[1]</a>"#;
    let regular_list = fr.draft.replace("</code>, or", "</code> or");
    expect(
        "fr-wrong-return-claim",
        &fr.source,
        &regular_list,
        None,
        None,
    );
    let corrected = regular_list.replace("do not return a value", "do not display a return value");
    expect("fr-note-in-place", &fr.source, &corrected, None, None);
    let moved = corrected
        .replace(&format!(" {note}."), ".")
        .replace("Python.", &format!("Python {note}."));
    assert_ne!(corrected, moved);
    expect("fr-moved-note", &fr.source, &moved, P, P);
    let fr = &rows[2];
    expect(
        "fr-inequality-paraphrase",
        &fr.source,
        &fr.draft
            .replace("if they are not equal", "when the elements are unequal"),
        P,
        None,
    );
}

#[path = "publisher_link_trial.rs"]
mod publisher_link_trial;
