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
