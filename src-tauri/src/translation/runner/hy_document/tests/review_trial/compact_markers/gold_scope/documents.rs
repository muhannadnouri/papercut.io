//! One fresh process per document/arm so model startup and peak memory are attributable.
use super::*;
use crate::document_uploads::{parse_epub_document, prepare_html_document};
use crate::translation::runner::hy_document::render as render_document;

#[test]
#[ignore = "requires public document, output path, local Hy and optional alignment worker"]
fn benchmark_unseen_document() {
    let input = PathBuf::from(std::env::var_os("PAPERCUT_TEST_DOCUMENT").unwrap());
    let bytes = std::fs::read(&input).unwrap();
    let source = match input.extension().and_then(|s| s.to_str()).unwrap() {
        "epub" => parse_epub_document(&bytes, "Book").unwrap(),
        "html" => prepare_html_document(std::str::from_utf8(&bytes).unwrap()),
        ext => panic!("unsupported document: {ext}"),
    };
    let lang = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
    let model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    let generate = |s: &str| model.generate(&lang, s, || Ok(()));
    let (html, counts) = match std::env::var("PAPERCUT_TEST_DOCUMENT_ARM")
        .unwrap()
        .as_str()
    {
        "desktop" => render_document(
            &source.view_html,
            &source.title,
            &lang,
            || false,
            generate,
            |_| unreachable!(),
            |target, _, _, _| {
                recovery::retry_paragraph(target, &lang, &|s| model.prompt_fits(s), generate)
            },
            |_, _, _, _| Ok(()),
        )
        .unwrap(),
        "alignment" => {
            // Stage drafts so the aligner and Hy never compete for shared memory.
            let mut drafts = std::collections::HashMap::new();
            for block in reader_block_nodes(&parse_html_document(&source.view_html)) {
                let Ok(plan) = plan_block(&block, None) else {
                    continue;
                };
                if !plan.keeps_destinations(&block) {
                    continue;
                }
                let plain = element("p");
                plain.append(NodeRef::new_text(
                    parse_html_document(plan.model_input())
                        .select_first("body")
                        .unwrap()
                        .text_contents(),
                ));
                let draft = generate(&plain.to_string()).unwrap();
                drafts.insert(plan.model_input().to_owned(), draft);
            }
            drop(model);
            let (mut worker, mut align) = alignment_worker();
            let result = render_document(
                &source.view_html,
                &source.title,
                &lang,
                || false,
                |s| {
                    let raw = match &drafts[s] {
                        Ok(d) => d,
                        Err(e) => return Ok(Err(*e)),
                    };
                    let en = parse_html_document(raw)
                        .select_first("body")
                        .unwrap()
                        .text_contents();
                    let reply = align(s, &en)?;
                    // A missing projection is rejected by the normal restoration check.
                    Ok(Ok(reply["draft"].as_str().unwrap_or_default().to_owned()))
                },
                |_| unreachable!(),
                |_, _, _, _| Ok(None),
                |_, _, _, _| Ok(()),
            )
            .unwrap();
            drop(align);
            assert!(worker.wait().unwrap().success());
            result
        }
        arm => panic!("unknown arm {arm}"),
    };
    std::fs::write(
        std::env::var_os("PAPERCUT_TEST_DOCUMENT_OUTPUT").unwrap(),
        html,
    )
    .unwrap();
    println!(
        "translated={} retained={}",
        counts.translated, counts.retained
    );
}

mod notes;

/// Apply the same experimental instruction to controls and tagged articles.
fn trial_prompt(input: &str) -> String {
    match std::env::var("PAPERCUT_TEST_TRANSLATION_HINT") {
        Ok(hint) => format!("{hint}\nTranslate only the following HTML:\n{input}"),
        Err(_) => input.to_owned(),
    }
}

/// Keep raw model English available for blind grading, including drafts that
/// the document renderer might decline. Input is public (language, text) pairs.
#[test]
#[ignore = "requires local Hy weights and plain public passages on stdin"]
fn benchmark_plain_reference_panel() {
    let rows: Vec<(String, String)> = serde_json::from_reader(std::io::stdin()).unwrap();
    let model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    for (lang, text) in rows {
        let plain = element("p");
        plain.append(NodeRef::new_text(text));
        let raw = model
            .generate(&lang, &trial_prompt(&plain.to_string()), || Ok(()))
            .unwrap()
            .ok();
        println!("draft={}", serde_json::to_string(&raw).unwrap());
    }
}
mod ordinal;
mod organizations;
mod terminology;
mod wrapper;

/// Replay one public paragraph through the desktop validator before refusal codes are grouped.
#[test]
#[ignore = "reads a public HTML paragraph on stdin and requires local Hy weights"]
fn diagnose_public_paragraph() {
    use std::io::Read;
    let mut html = String::new();
    std::io::stdin().read_to_string(&mut html).unwrap();
    let source = prepare_html_document(&html);
    let doc = parse_html_document(&source.view_html);
    let blocks = reader_block_nodes(&doc);
    assert_eq!(blocks.len(), 1);
    let node = &blocks[0];
    let lang = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
    let plan = plan_block(node, None).unwrap().with_source_language(&lang);
    assert!(plan.keeps_destinations(node));
    // Freeze the English while varying a single source boundary; this arm needs no inference.
    if let Some(path) = std::env::var_os("PAPERCUT_TEST_FROZEN_DRAFT") {
        let draft = std::fs::read_to_string(path).unwrap();
        println!(
            "whole={:?}\nreader={node}",
            plan.replace_block(node, &draft)
        );
        return;
    }
    let model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    let generate = |input: &str| {
        let draft = model.generate(&lang, &trial_prompt(input), || Ok(()))?;
        println!("input={input}\ndraft={draft:?}");
        Ok(draft)
    };
    let draft = generate(plan.model_input()).unwrap().unwrap();
    let result = plan.replace_block(node, &draft);
    println!("whole={result:?}");
    if result.is_err() {
        let retry =
            recovery::retry_paragraph(node, &lang, &|s| model.prompt_fits(s), generate).unwrap();
        println!("recovery={retry:?}");
    }
    println!("reader={node}");
}
