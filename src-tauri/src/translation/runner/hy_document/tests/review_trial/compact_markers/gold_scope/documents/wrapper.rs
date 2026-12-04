//! Audit complete public drafts before Papercut replaces a rejected passage with its source.
use super::*;

/// Try only a prose-shaped opening and let the usual save checks judge the result.
/// XML accepts a numeric nonbreaking space but does not define HTML's named entity.
fn repair_candidate(raw: &str) -> Option<String> {
    let body = raw.strip_prefix("<p ")?.strip_suffix("</p>")?;
    let (first, _) = body.split_once(' ')?;
    if !first.starts_with(|c: char| c.is_ascii_uppercase())
        || !first.chars().all(|c| c.is_ascii_alphabetic())
        || body.split('<').next()?.contains(['=', '>'])
    {
        return None;
    }
    Some(format!("<p>{}</p>", body.replace("&nbsp;", "&#160;")))
}

#[test]
fn wrapper_repair_preserves_emphasis_or_refuses() {
    let source = parse_html_document("<p>La <em>ville</em>.</p>");
    let node = source.select_first("p").unwrap();
    let plan = plan_block(node.as_node(), None).unwrap();
    for raw in [
        "<p The <em data-pc=\"0\">town</strong>.</p>",
        "<p The town.</p>",
        "<p The <em data-pc=\"0\">town",
        "<p Class =\"other\">The town.</p>",
    ] {
        let original = node.as_node().to_string();
        assert!(repair_candidate(raw)
            .is_none_or(|fixed| plan.replace_block(node.as_node(), &fixed).is_err()));
        assert_eq!(original, node.as_node().to_string());
    }
    let fixed = repair_candidate("<p The <em data-pc=\"0\">town</em>.</p>").unwrap();
    plan.replace_block(node.as_node(), &fixed).unwrap();
    assert_eq!(node.as_node().to_string(), "<p>The <em>town</em>.</p>");
}

#[test]
fn archived_plain_news_requires_both_wrapper_and_entity_repair() {
    let grades: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/translation/published-reference/plain-model-grades.json"
    )))
    .unwrap();
    let raw = grades
        .as_array()
        .unwrap()
        .iter()
        .find_map(|g| g["raw"].as_str())
        .unwrap();
    let target = element("p");
    target.append(NodeRef::new_text("Palabras."));
    let plan = plan_block(&target, None).unwrap();
    assert!(plan
        .replace_block(&target, &raw.replacen("<p ", "<p>", 1))
        .is_err());
    plan.replace_block(&target, &repair_candidate(raw).unwrap())
        .unwrap();
    assert_eq!(
        target.text_contents(),
        raw[3..raw.len() - 4].replace("&nbsp;", "\u{a0}")
    );
}

#[test]
#[ignore = "loads local Hy and replays the checked-in public reference documents"]
fn audit_tagged_reference_wrappers() {
    let model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    for lang in ["es", "fr"] {
        for file in ["articles.html", "book.epub", "news.html"] {
            let name = format!("{lang}-{file}");
            let bytes = std::fs::read(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/translation/published-reference")
                    .join(&name),
            )
            .unwrap();
            let doc = if file.ends_with(".epub") {
                parse_epub_document(&bytes, "Book").unwrap()
            } else {
                prepare_html_document(std::str::from_utf8(&bytes).unwrap())
            };
            // Replacing a block detaches nodes used by a live DOM iterator.
            let document = parse_html_document(&doc.view_html);
            let blocks: Vec<_> = document.select("p").unwrap().collect();
            assert_eq!(blocks.len(), 2, "{name}");
            for (index, block) in blocks.into_iter().enumerate() {
                let target = block.as_node();
                let plan = plan_block(target, None).unwrap();
                let Ok(raw) = model.generate(lang, plan.model_input(), || Ok(())).unwrap() else {
                    println!("{name}/{} incomplete", index + 1);
                    continue;
                };
                let result = plan.replace_block(target, &raw);
                if let Err(reason) = result {
                    let repaired = repair_candidate(&raw)
                        .is_some_and(|fixed| plan.replace_block(target, &fixed).is_ok());
                    println!(
                        "{name}/{} {reason} repaired={repaired} raw={raw:?}",
                        index + 1
                    );
                } else {
                    println!("{name}/{} accepted", index + 1);
                }
            }
        }
    }
}
