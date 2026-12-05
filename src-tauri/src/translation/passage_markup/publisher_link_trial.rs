//! Paired offline replay. Publisher URLs come from the recorded downloads.
use super::*;
use crate::document_uploads::prepare_html_document;
use tauri::Url;

// Only the link attribute is changed, ahead of the ordinary import boundary.
// Fragments belong to the local reader. The experiment has no resource loader.
fn prepare(markup: &str, publisher: Option<&Url>) -> NodeRef {
    let source = parse_html_document(markup);
    if let Some(base) = publisher {
        for link in source.select("a[href]").unwrap() {
            let mut attrs = link.attributes.borrow_mut();
            let href = attrs.get("href").unwrap();
            if href.is_empty()
                || href.starts_with(['#', '\\'])
                || href.starts_with("//")
                || href.trim() != href
                || Url::parse(href).is_ok()
            {
                continue;
            }
            if let Ok(url) = base.join(href) {
                if url.origin() == base.origin() {
                    attrs.insert("href", url.to_string());
                }
            }
        }
    }
    parse_html_document(&prepare_html_document(&source.to_string()).view_html)
}

fn links(node: &NodeRef) -> Vec<(String, Option<String>)> {
    node.select("a")
        .unwrap()
        .map(|a| {
            (
                a.text_contents(),
                a.attributes.borrow().get("href").map(str::to_owned),
            )
        })
        .collect()
}

#[test]
fn publisher_base_only_resolves_relative_links_on_the_recorded_origin() {
    let base = Url::parse("https://publisher.example/books/start").unwrap();
    let html = r##"<base href="https://other.example/"><p><a href="../guide#part">Guide</a><a href="#local">Note</a><a href="https://other.example/ref">Reference</a><a href="file:///absent">File</a><a>Label</a></p>"##;
    let targets = |base| {
        links(&prepare(html, base))
            .into_iter()
            .map(|(_, url)| url)
            .collect::<Vec<_>>()
    };
    let wrong_page = Url::parse("https://publisher.example/archive/old/start").unwrap();
    assert_eq!(
        targets(Some(&wrong_page))[0].as_deref(),
        Some("https://publisher.example/archive/guide#part")
    );
    assert_eq!(
        targets(None),
        [
            None,
            Some("#local".into()),
            Some("https://other.example/ref".into()),
            None,
            None
        ]
    );
    assert_eq!(
        targets(Some(&base)),
        [
            Some("https://publisher.example/guide#part".into()),
            Some("#local".into()),
            Some("https://other.example/ref".into()),
            None,
            None
        ]
    );
}

#[test]
#[ignore = "uses the frozen offline publisher snapshots and local Hy on Intel Vulkan"]
fn replay_publisher_links() {
    use crate::translation::hy_mt3::Session;
    use sha2::{Digest, Sha256};
    let dir = std::path::PathBuf::from(std::env::var_os("PAPERCUT_TEST_HOLDOUT_DIR").unwrap());
    let model = Session::load(
        &std::path::PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    assert!(model.device.contains("Intel") && model.device.contains("Vulkan"));
    let mut fingerprint = Sha256::new();
    let selections: [(&str, &str, &str, &[usize]); 4] = [
        (
            "es-array",
            "es",
            "https://developer.mozilla.org/es/docs/Web/JavaScript/Reference/Global_Objects/Array/isArray",
            &[0, 1, 2],
        ),
        (
            "fr-number",
            "fr",
            "https://developer.mozilla.org/fr/docs/Web/JavaScript/Reference/Global_Objects/Number/isInteger",
            &[2, 3, 4],
        ),
        (
            "es",
            "es",
            "https://docs.python.org/es/3.13/tutorial/controlflow.html",
            &[0, 1, 2, 4, 5],
        ),
        (
            "fr",
            "fr",
            "https://docs.python.org/fr/3.13/tutorial/datastructures.html",
            &[12, 15, 20, 21],
        ),
    ];
    for (file, lang, url, indices) in selections {
        let base = Url::parse(url).unwrap();
        let article = parse_html_document(
            &std::fs::read_to_string(dir.join(format!("{file}.html"))).unwrap(),
        );
        let rows: Vec<_> = article
            .select("main p, div[role=main] p")
            .unwrap()
            .filter(|p| p.as_node().select_first("code").is_ok())
            .collect();
        for &i in indices {
            let authored = rows[i].as_node().to_string();
            let local = prepare(&authored, None);
            let known = prepare(&authored, Some(&base));
            let local = local.select_first("p").unwrap();
            let known = known.select_first("p").unwrap();
            let (local, known) = (local.as_node(), known.as_node());
            assert_eq!(local.text_contents(), known.text_contents());
            let expected = links(known);
            assert!(!expected.is_empty());
            assert_eq!(
                links(local),
                expected
                    .iter()
                    .map(|(label, _)| (label.clone(), None))
                    .collect::<Vec<_>>()
            );
            // Pin the baseline markup and independent URL/label inventory together.
            fingerprint.update(local.to_string().as_bytes());
            fingerprint.update([0]);
            for (label, url) in &expected {
                fingerprint.update(label.as_bytes());
                fingerprint.update([0]);
                fingerprint.update(url.as_deref().unwrap().as_bytes());
                fingerprint.update([0]);
            }
            assert!(plan_block(local, None).is_err() && plan_block(known, None).is_err());
            assert!(literal_plan(local).is_err() && transparent_span_plan(local).is_err());
            let direct = literal_plan(known);
            let direct_eligible = direct.is_ok();
            let result = direct
                .or_else(|_| transparent_span_plan(known))
                .and_then(|p| {
                    let p = p.with_source_language(lang);
                    if !p.keeps_destinations(known) {
                        return Err("destination".into());
                    }
                    let input = masked_input(&p);
                    assert!(!input.contains("https://"));
                    let draft = model.generate(lang, &input, || Ok(())).unwrap().unwrap();
                    let saved = unmask(&p, &draft)
                        .and_then(|expanded| restore(&p, known, &expanded))
                        .map(|node| {
                            // Each link label in this panel consists solely of an identifier.
                            assert_eq!(links(&node), expected);
                            node.to_string()
                        });
                    Ok((draft, saved))
                });
            println!(
                "base={}",
                serde_json::json!([file, i, known.to_string(), direct_eligible, result])
            );
        }
    }
    assert_eq!(
        format!("{:x}", fingerprint.finalize()),
        "f4dd6130365bc649334599c771bdcef45d06ef84b28c7391a3bacb1d40d70088",
        "article selection, link label or absolute destination changed"
    );
}
