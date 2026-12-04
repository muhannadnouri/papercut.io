//! Offline comparison only. Keep marker identities while removing quoted attributes.
use super::*;
use regex::Regex;
use std::sync::LazyLock;

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
static OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^<(strong|em|small|sup|a) data-pc="([0-9]+)">$"#).unwrap());

/// The input is canonical source markup from ParagraphPlan. A distinct tag name
/// binds each closing delimiter to its original opening even for nested styles.
fn compact(input: &str) -> (String, Vec<(String, String)>) {
    let mut bindings = Vec::new();
    let mut stack = Vec::new();
    let result = TAG.replace_all(input, |m: &regex::Captures| {
        let tag = &m[0];
        if let Some(c) = OPEN.captures(tag) {
            let short = format!("{}{}", &c[1], &c[2]);
            stack.push(short.clone());
            bindings.push((short.clone(), tag.to_owned()));
            format!("<{short}>")
        } else if tag.starts_with("</") && tag != "</p>" {
            format!("</{}>", stack.pop().unwrap())
        } else {
            tag.to_owned()
        }
    });
    assert!(stack.is_empty());
    (result.into_owned(), bindings)
}

/// Validate compact nesting before expansion: two mismatched numbered closing
/// tags could otherwise collapse to the same canonical closing tag.
fn expand(draft: &str, bindings: &[(String, String)]) -> Result<String, &'static str> {
    let wrapped = format!("<root>{draft}</root>");
    roxmltree::Document::parse(&wrapped).map_err(|_| "compact-invalid-xml")?;
    let mut result = String::new();
    let mut end = 0;
    for token in TAG.find_iter(draft) {
        result.push_str(&draft[end..token.start()]);
        let tag = token.as_str();
        if matches!(tag, "<p>" | "</p>") {
            result.push_str(tag);
        } else {
            let close = tag.starts_with("</");
            let name = &tag[if close { 2 } else { 1 }..tag.len() - 1];
            let (_, canonical) = bindings
                .iter()
                .find(|(short, _)| short == name)
                .ok_or("compact-unknown-tag")?;
            if close {
                result.push_str("</");
                result.push_str(canonical[1..].split_once(' ').unwrap().0);
                result.push('>');
            } else {
                result.push_str(canonical);
            }
        }
        end = token.end();
    }
    result.push_str(&draft[end..]);
    Ok(result)
}

#[test]
fn compact_markers_preserve_nested_ids_and_reject_a_mismatched_close() {
    let src = r#"<p>&lt;em0&gt; <em data-pc="0">A <em data-pc="1">B</em></em></p>"#;
    let (short, bindings) = compact(src);
    assert_eq!(expand(&short, &bindings).unwrap(), src);
    assert!(expand(&short.replacen("</em1>", "</em0>", 1), &bindings).is_err());
    assert!(expand("<em9>A</em9>", &bindings).is_err());
}

#[test]
fn restored_compact_tags_still_require_every_expected_marker_exactly_once() {
    let doc = parse_html_document("<p><em>un</em> et <strong>deux</strong></p>");
    let block = doc.select_first("p").unwrap();
    let plan = plan_block(block.as_node(), None).unwrap();
    let (_, bindings) = compact(plan.model_input());
    for draft in [
        "<p>one and <strong1>two</strong1></p>",
        "<p><em0>one</em0> and <em0>two</em0></p>",
    ] {
        let canonical = expand(draft, &bindings).unwrap();
        assert!(plan.replace_block(block.as_node(), &canonical).is_err());
    }
}

/// Compare both encodings on identical groups. A rejected group can supply text
/// for a diagnostic meaning grade but disqualifies the paragraph for saving.
#[test]
#[ignore = "requires local Hy and Qwen weights and reader paragraphs on stdin"]
fn compare_compact_markers() {
    let language = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let doc = parse_html_document(input);
    let model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    let mut pairs = Vec::new();
    for (index, block) in reader_block_nodes(&doc).iter().enumerate() {
        for simple in [false, true] {
            let mut refused = Vec::new();
            let mut groups = 0;
            let mut english = Vec::new();
            let started = Instant::now();
            let planned = recovery::inspect_retry_groups(
                block,
                &language,
                &|s| model.prompt_fits(s),
                |group, plan| {
                    groups += 1;
                    let (prompt, bindings) = if simple {
                        compact(plan.model_input())
                    } else {
                        (plan.model_input().to_owned(), Vec::new())
                    };
                    let result = match model.generate(&language, &prompt, || Ok(()))? {
                        Ok(raw) => {
                            let canonical = if simple {
                                expand(&raw, &bindings)
                            } else {
                                Ok(raw.clone())
                            };
                            let verdict = canonical.and_then(|s| plan.replace_block(group, &s));
                            // Keep unvalidated text only in this process. Never render or publish it.
                            english.push(if verdict.is_ok() {
                                group.to_string()
                            } else {
                                raw
                            });
                            verdict
                        }
                        Err(e) => Err(recovery::limit_reason(e)),
                    };
                    if let Err(reason) = result {
                        refused.push((groups, reason));
                    }
                    Ok(())
                },
            )
            .unwrap();
            assert!(planned && groups > 0);
            let id = 2 * index + usize::from(simple);
            println!(
                "arm={id} compact={simple} groups={groups} refused={refused:?} ms={}",
                started.elapsed().as_millis()
            );
            if english.len() == groups {
                let draft = english.join(" ");
                if refused.is_empty() {
                    let (matched, total) = check_marked_phrases(
                        &model,
                        &language,
                        &block.to_string(),
                        &parse_html_document(&draft),
                    );
                    println!("arm={id} literal_same_style={matched}/{total}");
                }
                pairs.push((id, block.to_string(), draft));
            }
        }
    }
    drop(model);
    grade_pairs(&language, pairs);
}

/// The constrained arm copies the source tag sequence and permits free English
/// between delimiters. Reordering the marked spans is outside this grammar.
fn skeleton(input: &str) -> String {
    let tags: Vec<_> = TAG
        .find_iter(input)
        .map(|t| serde_json::to_string(t.as_str()).unwrap())
        .collect();
    format!("root ::= {}\n", tags.join(" prose "))
        + r#"prose ::= ([^<>&\x00-\x1f] | "&amp;" | "&lt;" | "&gt;" | "&quot;" | "&apos;")*"#
}

// Drop the request closure to close stdin before waiting for the offline worker.
fn alignment_worker() -> (
    std::process::Child,
    impl FnMut(&str, &str) -> Result<serde_json::Value, String>,
) {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    let mut worker = Command::new(std::env::var_os("PAPERCUT_TEST_ALIGNMENT_PYTHON").unwrap())
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../scripts/experiments/align_translation_marks.py"
        ))
        .env("HF_HUB_OFFLINE", "1")
        .env("HF_HUB_DISABLE_TELEMETRY", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut writer = worker.stdin.take().unwrap();
    let mut reader = BufReader::new(worker.stdout.take().unwrap());
    let align = move |src: &str, en: &str| -> Result<serde_json::Value, String> {
        writeln!(writer, "{}", serde_json::json!([src, en]))
            .and_then(|_| writer.flush())
            .map_err(|_| "alignment worker write failed")?;
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|_| "alignment worker read failed")?;
        serde_json::from_str(&line).map_err(|_| "alignment worker returned no result".into())
    };
    (worker, align)
}

#[test]
#[ignore = "requires local Hy, Qwen, SimAlign Python and a local alignment checkpoint"]
fn compare_grammar_and_alignment() {
    let language = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let doc = parse_html_document(input);
    let mut model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    let (mut worker, mut align) = alignment_worker();
    // Check placement against known English. Counting the emitted tags alone
    // cannot expose a shift from a quantity to its noun.
    for (s, t, expected) in [
        (
            r#"<p>Entregó <em data-pc="0">tres</em> cajas.</p>"#,
            "She delivered three boxes.",
            "three",
        ),
        (
            r#"<p>Entregó tres <em data-pc="0">cajas</em>.</p>"#,
            "She delivered three boxes.",
            "boxes",
        ),
    ] {
        let r = align(s, t).unwrap();
        let hit = r["draft"].as_str().is_some_and(|d| {
            parse_html_document(d)
                .select_first("em")
                .is_ok_and(|n| n.text_contents() == expected)
        });
        println!("alignment_control={hit}");
    }
    let mut pairs = Vec::new();
    for (i, block) in reader_block_nodes(&doc).iter().enumerate() {
        for alignment in [false, true] {
            model.trial_grammar = (!alignment).then_some(skeleton);
            let mut refused = Vec::new();
            let mut english = Vec::new();
            let (mut projected, mut total, mut calls) = (0, 0, 0);
            let start = Instant::now();
            let planned = recovery::inspect_retry_groups(
                block,
                &language,
                &|s| model.prompt_fits(s),
                |group, plan| {
                    calls += 1;
                    let plain = if alignment {
                        let p = element("p");
                        p.append(NodeRef::new_text(group.text_contents()));
                        p.to_string()
                    } else {
                        plan.model_input().to_owned()
                    };
                    match model.generate(&language, &plain, || Ok(()))? {
                        Ok(raw) => {
                            let result = if alignment {
                                let parsed = parse_html_document(&raw);
                                let text = parsed.select_first("body").unwrap().text_contents();
                                let reply = align(plan.model_input(), &text)?;
                                projected += reply["projected"].as_u64().unwrap();
                                total += reply["total"].as_u64().unwrap();
                                reply["draft"]
                                    .as_str()
                                    .ok_or("alignment-unresolved")
                                    .and_then(|d| plan.replace_block(group, d))
                            } else {
                                plan.replace_block(group, &raw)
                            };
                            if let Err(reason) = result {
                                refused.push((calls, reason));
                            }
                            english.push(if result.is_ok() {
                                group.to_string()
                            } else {
                                raw
                            });
                        }
                        Err(e) => refused.push((calls, recovery::limit_reason(e))),
                    }
                    Ok(())
                },
            )
            .unwrap();
            assert!(planned);
            let id = 2 * i + usize::from(alignment);
            println!("arm={id} alignment={alignment} groups={calls} projected={projected}/{total} refused={refused:?} ms={}",start.elapsed().as_millis());
            model.trial_grammar = None;
            let draft = english.join(" ");
            if refused.is_empty() {
                let (m, n) = check_marked_phrases(
                    &model,
                    &language,
                    &block.to_string(),
                    &parse_html_document(&draft),
                );
                println!("arm={id} literal_same_style={m}/{n}");
            }
            if english.len() == calls {
                pairs.push((id, block.to_string(), draft));
            }
        }
    }
    drop(align);
    assert!(worker.wait().unwrap().success());
    drop(model);
    grade_pairs(&language, pairs);
}

/// Fixed-order grammars allow a stricter check than comparing unordered style
/// lists. Judge each source span against the English span at that same position.
#[test]
#[ignore = "requires local Hy and Qwen weights and reader HTML on stdin"]
fn grade_grammar_span_scope() {
    let lang = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
    let mut source = String::new();
    std::io::stdin().read_to_string(&mut source).unwrap();
    let doc = parse_html_document(source);
    let mut model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    model.trial_grammar = Some(skeleton);
    let mut pairs = Vec::new();
    for (i, block) in reader_block_nodes(&doc).iter().enumerate() {
        let spans = |n: &NodeRef| {
            n.select("strong,b,em,i")
                .unwrap()
                .map(|el| {
                    (
                        matches!(el.name.local.as_ref(), "b" | "strong"),
                        el.text_contents(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let before = spans(block);
        let outcome = recovery::retry_paragraph(block, &lang, &|s| model.prompt_fits(s), |s| {
            model.generate(&lang, s, || Ok(()))
        })
        .unwrap();
        if outcome != Some(Ok(())) {
            println!("scope={i} paragraph-refused");
            continue;
        }
        let after = spans(block);
        assert_eq!(before.len(), after.len());
        pairs.push((i, before, after));
    }
    drop(model);
    let judge = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_TEST_QWEN3_REVIEW_MODEL").unwrap()),
        true,
    )
    .unwrap();
    let criterion="These excerpts contain ONLY the words emphasized in their respective sentences. Is the English excerpt a translation of the ENTIRE source excerpt with the same semantic focus? Reject added or missing modifiers and shifts to a neighboring noun. Allow equivalent wording.";
    let evaluate = |s: &str, t: &str| grade(&judge, s, t, criterion);
    let controls = [
        ("solo dos", "only two", "pass"),
        ("dejó de trabajar", "stopped working", "pass"),
        ("tres", "crates", "fail"),
        ("solo dos", "two", "fail"),
    ];
    for (s, t, want) in controls {
        let actual = evaluate(s, t);
        println!("scope_control expected={want} actual={actual}");
        if actual != want {
            println!("scope_grade=uncalibrated");
            return;
        }
    }
    for (i, before, after) in pairs {
        let mut counts = [0; 3];
        for ((style, s), (target_style, t)) in before.iter().zip(&after) {
            assert_eq!(style, target_style);
            counts[match evaluate(s, t) {
                "pass" => 0,
                "fail" => 1,
                _ => 2,
            }] += 1;
        }
        println!(
            "scope={i} pass={} fail={} uncertain={}",
            counts[0], counts[1], counts[2]
        );
    }
}

mod adjacent;
mod gold_scope;

/// Keep accepted groups in memory. Spend a second generation only on a refused
/// group, then measure how much source would remain under group-level retention.
#[test]
#[ignore = "requires local Hy, alignment worker, Qwen and source HTML on stdin"]
fn benchmark_refused_group_alignment() {
    let language = std::env::var("PAPERCUT_HY_TEST_LANGUAGE").unwrap();
    let selected = std::env::var("PAPERCUT_TEST_PARAGRAPHS").unwrap();
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let reader = crate::document_uploads::prepare_html_document(&input);
    let doc = parse_html_document(reader.view_html);
    let model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    let paragraphs: Vec<_> = doc.select("p").unwrap().collect();
    let (mut worker, mut align) = alignment_worker();
    let mut pairs = Vec::new();
    let mut partials = Vec::new();
    for ordinal in selected.split(',').map(|v| v.parse::<usize>().unwrap()) {
        let block = paragraphs[ordinal - 1].as_node();
        let mut groups = 0;
        let mut fallback = 0;
        let mut retained_words = 0;
        let mut english = Vec::new();
        let mut mixed = Vec::new();
        let mut accepted_sources = Vec::new();
        let mut accepted_drafts = Vec::new();
        let start = Instant::now();
        let eligible = recovery::inspect_retry_groups(
            block,
            &language,
            &|s| model.prompt_fits(s),
            |group, plan| {
                groups += 1;
                let source = group.to_string();
                let words = group.text_contents().split_whitespace().count();
                let normal = model
                    .generate(&language, plan.model_input(), || Ok(()))?
                    .map_err(recovery::limit_reason)
                    .and_then(|d| plan.replace_block(group, &d));
                if let Err(reason) = normal {
                    fallback += 1;
                    let plain = element("p");
                    plain.append(NodeRef::new_text(group.text_contents()));
                    let raw = model.generate(&language, &plain.to_string(), || Ok(()))?;
                    let projected = if let Ok(raw) = raw {
                        let target = parse_html_document(raw)
                            .select_first("body")
                            .unwrap()
                            .text_contents();
                        let reply = align(plan.model_input(), &target)?;
                        println!(
                            "group={groups} cause={reason} projected={}/{}",
                            reply["projected"], reply["total"]
                        );
                        english.push(target);
                        reply["draft"]
                            .as_str()
                            .is_some_and(|d| plan.replace_block(group, d).is_ok())
                    } else {
                        false
                    };
                    if !projected {
                        assert!(source == group.to_string(), "refusal mutated source");
                        mark_original(group, "Original (untranslated)", &language, reason);
                        retained_words += words;
                        mixed.push(group.to_string());
                        return Ok(());
                    }
                } else {
                    english.push(group.text_contents());
                }
                accepted_sources.push(source);
                accepted_drafts.push(group.to_string());
                mixed.push(group.to_string());
                Ok(())
            },
        )
        .unwrap();
        assert!(eligible);
        println!("paragraph={ordinal} words={} groups={groups} fallback={fallback} retained_words={retained_words} ms={}",block.text_contents().split_whitespace().count(), start.elapsed().as_millis());
        if english.len() == groups {
            // Only meaning is relevant to this all-English, unformatted candidate.
            // The second pair below grades the source spans actually restored.
            pairs.push((ordinal * 2, block.to_string(), english.join(" ")));
        }
        if !accepted_sources.is_empty() {
            pairs.push((
                ordinal * 2 + 1,
                accepted_sources.join(" "),
                accepted_drafts.join(" "),
            ));
        }
        if retained_words > 0 {
            partials.push((ordinal, block.to_string(), mixed.join(" ")));
        }
    }
    drop(align);
    assert!(worker.wait().unwrap().success());
    drop(model);
    grade_pairs(&language, pairs);
    if partials.is_empty() {
        return;
    }
    // A bilingual draft can preserve source words yet reverse a relationship
    // across the language switch. Check the judge on that error before grading.
    let judge = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_TEST_QWEN3_REVIEW_MODEL").unwrap()),
        true,
    )
    .unwrap();
    let control = if language == "es" {
        "Le dieron dos llaves. Devolvió solo una."
    } else {
        "On lui a donné deux clés. Elle en a rendu une seule."
    };
    let original = control.split_once(". ").unwrap().0;
    let criterion = "A bilingual reader sees consecutive English and original-language groups. Ignore review labels. Are the claims complete and faithful and do the subjects, quantities and connections still make sense across the language switch?";
    let good = format!("{original}. Only one was returned.");
    let bad = format!("{original}. Both were returned.");
    let calibrated = grade(&judge, control, &good, criterion) == "pass"
        && grade(&judge, control, &bad, criterion) == "fail";
    for (id, source, mixed) in partials {
        let result = if calibrated {
            grade(&judge, &source, &mixed, criterion)
        } else {
            "uncalibrated"
        };
        println!("paragraph={id} mixed_readability_and_meaning={result}");
    }
}
