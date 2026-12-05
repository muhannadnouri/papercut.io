use super::*;

/// Read a sanitized reader snapshot from stdin. Only counts and reason codes leave
/// the process, so local coverage checks need no fixture, library import, or saved draft.
#[test]
#[ignore = "requires a local model and reader HTML on stdin"]
fn replay_reader_coverage() {
    use std::{collections::BTreeMap, io::Read, path::PathBuf};
    let mut source = String::new();
    std::io::stdin().read_to_string(&mut source).unwrap();
    let path = PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap());
    let language = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
    assert!(matches!(language.as_str(), "fr" | "es"));
    let model = Session::load(&path, true).unwrap();
    let mut reasons = BTreeMap::new();
    let (html, counts) = render(
        &source,
        "Coverage",
        &language,
        || false,
        |input| model.generate(&language, input, || Ok(())),
        |_| unreachable!(),
        |_, _, _, _| Ok(None),
        |done, total, _, passage| {
            if let Some(reason) = passage.into_iter().next().and_then(|p| p.retention_reason) {
                *reasons.entry(reason.clone()).or_insert(0_usize) += 1;
                println!("passage {done}/{total}: {reason}");
            }
            Ok(())
        },
    )
    .unwrap();
    let result = parse_html_document(crate::document_uploads::sanitize_html(&html));
    let original = parse_html_document(&source);
    assert_eq!(
        result
            .select("[data-papercut-retention-reason]")
            .unwrap()
            .count(),
        counts.retained
    );
    fn backlinks(doc: &NodeRef) -> Vec<(String, String, bool)> {
        let ids: HashSet<_> = doc
            .select("[id]")
            .unwrap()
            .filter_map(|n| n.attributes.borrow().get("id").map(str::to_owned))
            .collect();
        doc.select("a[role=doc-backlink]")
            .unwrap()
            .map(|a| {
                let href = a.attributes.borrow().get("href").unwrap_or("").to_owned();
                let resolves = href.strip_prefix('#').is_some_and(|id| ids.contains(id));
                (href, a.text_contents(), resolves)
            })
            .collect()
    }
    let links = backlinks(&result);
    assert!(
        links == backlinks(&original),
        "backlink target, label or destination changed"
    );
    println!(
        "device={} translated={} retained={} backlinks={} resolving={} reasons={reasons:?}",
        model.device,
        counts.translated,
        counts.retained,
        links.len(),
        links.iter().filter(|l| l.2).count()
    );
}

/// Compare candidate weights on the same public inputs using the desktop single-slot
/// recovery policy. Print only these built-in fixtures' drafts for bilingual review.
#[test]
#[ignore = "requires local candidate weights and manual grading of the rendered passages"]
fn compare_public_reader_drafts() {
    let path = std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap();
    let model = Session::load(std::path::Path::new(&path), true).unwrap();
    for (lang, label, source) in [
        (
            "es",
            "editorial",
            include_str!("../fixtures/editorial-es.html"),
        ),
        (
            "fr",
            "editorial",
            include_str!("../fixtures/editorial-fr.html"),
        ),
        (
            "es",
            "news",
            include_str!("../../../../tests/fixtures/translation/published-reference/es-news.html"),
        ),
        (
            "fr",
            "news",
            include_str!("../../../../tests/fixtures/translation/published-reference/fr-news.html"),
        ),
    ] {
        let started = std::time::Instant::now();
        let generate = |input: &str| model.generate(lang, input, || Ok(()));
        let (html, counts) = render(
            source,
            "Comparison",
            lang,
            || false,
            generate,
            |_| unreachable!(),
            |target, _, _, _| {
                recovery::recover_paragraph(
                    target,
                    lang,
                    false,
                    &|s| model.prompt_fits(s),
                    generate,
                )
            },
            |_, _, _, _| Ok(()),
        )
        .unwrap();
        let original = parse_html_document(source);
        let saved = parse_html_document(&html);
        assert_eq!(
            counts.translated + counts.retained,
            reader_block_nodes(&original).len()
        );
        let destinations = |doc: &NodeRef| {
            let mut links: Vec<_> = doc
                .select("a[href]")
                .unwrap()
                .map(|a| a.attributes.borrow().get("href").unwrap().to_string())
                .collect();
            links.sort();
            links
        };
        assert_eq!(destinations(&original), destinations(&saved));
        println!(
            "PANEL {lang} {label} {:?} {} {} {:.1} {}",
            model.device,
            counts.translated,
            counts.retained,
            started.elapsed().as_secs_f64(),
            serde_json::to_string(&html).unwrap()
        );
    }
}
