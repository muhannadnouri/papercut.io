//! Test-only trial for explicitly protected spelling examples in a disposable reader DOM.
use super::*;
use crate::translation::hy_mt3::PassageDraft;

const PREFIX: &str = "PCEXAMPLE";

/// The caller discards the entire planning DOM on refusal. Keep the real subtree in
/// memory and accept only a unique, unchanged stand-in in its validated marker.
fn trial(
    p: &NodeRef,
    translate: impl FnOnce(&str) -> Result<PassageDraft, String>,
) -> Result<Option<usize>, String> {
    let source = p.text_contents();
    if source.contains(PREFIX) || source.len() > MAX_BYTES || p.descendants().count() > MAX_MARKERS
    {
        return Ok(None);
    }
    let examples: Vec<_> = p
        .select("[translate='no']")
        .unwrap()
        .map(|e| e.as_node().clone())
        .collect();
    if examples.is_empty() {
        return Ok(None);
    }
    let boundaries: std::collections::BTreeSet<_> = source
        .split_word_bound_indices()
        .map(|(start, _)| start)
        .chain([source.len()])
        .collect();
    let mut saved = Vec::new();
    let offsets: Vec<usize> = examples
        .iter()
        .map(|e| {
            e.preceding_siblings()
                .map(|n| n.text_contents().len())
                .sum()
        })
        .collect();
    for (index, (example, start)) in examples.into_iter().zip(offsets).enumerate() {
        let text = example.text_contents();
        if !boundaries.contains(&start)
            || !boundaries.contains(&(start + text.len()))
            || example.parent().as_ref() != Some(p)
            || text.is_empty()
            || text.chars().count() > 64
            || text.chars().any(char::is_whitespace)
            || !text.chars().any(char::is_alphabetic)
            || !example.inclusive_descendants().all(|node| {
                node.as_text().is_some()
                    || node.as_element().is_some_and(|el| {
                        matches!(el.name.local.as_ref(), "i" | "em" | "b" | "strong" | "span")
                            && (node == example
                                || el.attributes.borrow().get("translate").is_none())
                    })
            })
        {
            return Ok(None);
        }
        let token = format!("{PREFIX}{index}X");
        let doc = parse_html_document(&format!("<sup>{token}</sup>"));
        let stand_in = doc.select_first("sup").unwrap();
        example.insert_before(stand_in.as_node().clone());
        example.detach();
        saved.push((token, example));
    }
    // An all-example passage has no surrounding prose to translate.
    let mut prose = p.text_contents();
    for (token, _) in &saved {
        prose = prose.replace(token, "");
    }
    if !prose.chars().any(char::is_alphabetic) {
        return Ok(None);
    }
    let Ok(plan) = plan_block(p, None) else {
        return Ok(None);
    };
    if !plan.keeps_destinations(p) {
        return Ok(None);
    }
    let Ok(draft) = translate(plan.model_input())? else {
        return Ok(None);
    };
    if plan.replace_block(p, &draft).is_err() {
        return Ok(None);
    }
    let text = p.text_contents();
    if text.matches(PREFIX).count() != saved.len() {
        return Ok(None);
    }
    let count = saved.len();
    for (token, original) in saved {
        let Some(marker) = p
            .select("sup")
            .unwrap()
            .find(|el| el.text_contents() == token)
        else {
            return Ok(None);
        };
        marker.as_node().insert_before(original);
        marker.as_node().detach();
    }
    Ok(Some(count))
}

#[test]
fn restores_the_source_example_and_translates_the_surrounding_prose() {
    let source = "<p>Dans <i id='mot' translate='no'>r<b>ou</b>ge</i>, cherchez la voyelle. Le <em>mur</em> est rouge.</p>";
    let reader = crate::document_uploads::prepare_html_document(source);
    let doc = parse_html_document(&reader.view_html);
    let p = doc.select_first("p").unwrap();
    let original = p
        .as_node()
        .select_first("#mot")
        .unwrap()
        .as_node()
        .to_string();
    let result = trial(p.as_node(), |input| {
        assert!(!input.contains("ou</") && !input.contains("mot"));
        Ok(Ok(input
            .replace("Dans ", "In ")
            .replace("cherchez la voyelle", "find the vowel")
            .replace("Le ", "The ")
            .replace("mur", "wall")
            .replace("est rouge", "is red")))
    });
    assert_eq!(result, Ok(Some(1)));
    assert_eq!(
        p.text_contents(),
        "In rouge, find the vowel. The wall is red."
    );
    assert_eq!(
        p.as_node()
            .select_first("#mot")
            .unwrap()
            .as_node()
            .to_string(),
        original
    );
    assert_eq!(
        p.as_node().select_first("em").unwrap().text_contents(),
        "wall"
    );
}

#[test]
fn skips_ordinary_emphasis_and_refuses_damaged_example_markers() {
    for html in [
        "<p>La <em lang='es'>luna</em> aparece.</p>",
        "<p>La l<em translate='no'>u</em>na aparece.</p>",
        "<p>La <i>l<b>u</b>na</i> aparece.</p>",
        "<p><em translate='no'>luna</em>.</p>",
        "<section translate='no'><p>La <i translate='no'>luna</i> aparece.</p></section>",
        "<p>La <i translate='no'>l<b translate='yes'>u</b>na</i> aparece.</p>",
        "<p>La <span translate='no'><a href='#n'>luna</a></span> aparece.</p>",
    ] {
        let doc = parse_html_document(html);
        assert_eq!(
            trial(doc.select_first("p").unwrap().as_node(), |_| panic!(
                "unexpected inference"
            )),
            Ok(None)
        );
    }
    for bad in [
        "The moon appears.",
        "The <sup data-pc='0'>PCEXAMPLE9X</sup> appears.",
        "PCEXAMPLE0X <sup data-pc='0'>PCEXAMPLE0X</sup> appears.",
    ] {
        let doc = parse_html_document("<p>La <em translate='no'>luna</em> aparece.</p>");
        assert_eq!(
            trial(doc.select_first("p").unwrap().as_node(), |_| Ok(Ok(
                bad.into()
            ))),
            Ok(None)
        );
    }
}

#[cfg(all(not(mobile), feature = "native-translation-llama"))]
#[test]
#[ignore = "requires local weights and reader HTML on stdin"]
fn replay_explicit_examples() {
    use std::io::Read;
    let mut html = String::new();
    std::io::stdin().read_to_string(&mut html).unwrap();
    let doc = parse_html_document(&html);
    let path = std::path::PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap());
    let lang = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
    let model = crate::translation::hy_mt3::Session::load(&path, true).unwrap();
    let baseline = parse_html_document(&html);
    let public = std::env::var_os("PAPERCUT_PUBLIC_EXAMPLE_OUTPUT").is_some();
    // Restoration replaces child nodes and invalidates a live selector traversal.
    let paragraphs: Vec<_> = doc
        .select("p")
        .unwrap()
        .zip(baseline.select("p").unwrap())
        .collect();
    for (index, (p, base)) in paragraphs.into_iter().enumerate() {
        let whole = match plan_block(base.as_node(), None) {
            Ok(plan) if plan.keeps_destinations(base.as_node()) => model
                .generate(&lang, plan.model_input(), || Ok(()))
                .unwrap()
                .map_err(super::recovery::limit_reason)
                .and_then(|draft| plan.replace_block(base.as_node(), &draft)),
            _ => Err("protected-source"),
        };
        if whole.is_ok() && public {
            println!("baseline output: {}", base.as_node());
        }
        let mut calls = 0;
        let result = trial(p.as_node(), |input| {
            calls += 1;
            model.generate(&lang, input, || Ok(()))
        })
        .unwrap();
        println!("block={index} whole={whole:?} calls={calls} restored={result:?}");
        if result.is_some() && public {
            println!("example output: {}", p.as_node());
        }
    }
}
