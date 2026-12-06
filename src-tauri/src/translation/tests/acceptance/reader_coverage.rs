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
        None,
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
            None,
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

/// Isolate the event paragraph from each imported fixture. Cross original and
/// normalized inputs on the same backend, validating both against the original.
#[test]
#[ignore = "requires a pinned Hy GGUF and its catalog model ID"]
fn replay_archive_ferry_clocks() {
    use crate::translation::{
        commands::tests::{fixture, invoke},
        models::catalog::{manifest_by_id, verified::verify_local_model, HY_MT3_ID, SMALL_ID},
        source::load_reader_snapshot,
    };
    use serde_json::json;
    use std::path::Path;

    let weights = std::env::var("PAPERCUT_HY_TEST_MODEL").unwrap();
    let id = std::env::var("PAPERCUT_HY_MODEL_ID").unwrap();
    assert!(matches!(id.as_str(), SMALL_ID | HY_MT3_ID));
    let pin = manifest_by_id(&id).unwrap().files[0];
    verify_local_model(Path::new(&weights), pin.bytes, pin.sha256)
        .expect("model must match its catalog ID");
    let mut model = Session::load(Path::new(&weights), false).unwrap();
    model.small_prompt = id == SMALL_ID;
    for (file, lang, original, clock) in [
        (
            "archive-es.html",
            "es",
            "ocho y cuarto de la tarde",
            "20:15",
        ),
        (
            "ferryman-fr.epub",
            "fr",
            "sept heures moins le quart du soir",
            "18:45",
        ),
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/translation/archive-and-ferry")
            .join(file);
        for normalized in [false, true] {
            let (_dir, app, window) = fixture();
            let batch = invoke(
                &window,
                "document_uploads_import_paths",
                json!({"request": {"paths": [path]}}),
            )
            .unwrap();
            assert_eq!(batch["failures"], json!([]));
            let url = batch["imported"][0]["url"].as_str().unwrap();
            let source = load_reader_snapshot(app.handle(), url).unwrap();
            let doc = parse_html_document(&source.view_html);
            let paragraph = doc
                .select("p")
                .unwrap()
                .find(|p| p.text_contents().contains(original))
                .unwrap();
            let title = "Clock paragraph experiment";
            let mut calls = 0;
            let (html, counts) = render(
                None,
                &paragraph.as_node().to_string(),
                title,
                lang,
                || false,
                |input| {
                    calls += 1;
                    let span = format!("<em data-pc=\"0\">{original}</em>");
                    assert_eq!(input.matches(&span).count(), 1);
                    let prompt = if normalized {
                        input.replace(&span, &format!("<em data-pc=\"0\">{clock}</em>"))
                    } else {
                        input.to_owned()
                    };
                    model.generate(lang, &prompt, || Ok(()))
                },
                |_| unreachable!(),
                |_, _, _, _| Ok(None),
                |_, _, _, _| Ok(()),
            )
            .unwrap();
            assert_eq!(calls, 1);
            let req = serde_json::from_value(json!({"documentUrl": url, "modelId": id,
                "sourceLanguage": lang, "targetLanguage": "en", "qualityMode": "balanced"}))
            .unwrap();
            let stored = storage::persist_rendered(
                app.handle(),
                &req,
                &source,
                "clock-trial",
                title.into(),
                html.clone(),
                counts.translated,
                counts.retained,
                None,
            )
            .unwrap();
            let reopened = load_reader_snapshot(app.handle(), &stored.document_url).unwrap();
            let before = parse_html_document(&html);
            let after = parse_html_document(&reopened.view_html);
            let expected = before.select_first("p").unwrap();
            let actual = after.select_first("p").unwrap();
            let spans = |n: &NodeRef| {
                n.select("em,strong")
                    .unwrap()
                    .map(|m| (m.name.local.to_string(), m.text_contents()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(expected.text_contents(), actual.text_contents());
            assert_eq!(spans(expected.as_node()), spans(actual.as_node()));
            assert_eq!(
                load_reader_snapshot(app.handle(), url).unwrap().view_html,
                source.view_html
            );
            println!("clock-reopen id={id} lang={lang} normalized={normalized} translated={} paragraph={}",
                counts.translated, actual.as_node());
        }
    }
}

/// Compare the same two-paragraph document in isolated libraries. Only the second
/// paragraph can see context, and only after the reader has received English for
/// the first. Recovery uses the same prompt and budget policy as its trial arm.
#[test]
#[ignore = "requires the catalog-pinned Hy 7B model and bilingual grading"]
fn compare_generated_term_history() {
    run_generated_term_history(false);
}

/// Exercise the retry path even when both ordinary drafts pass structural checks.
#[test]
#[ignore = "requires the catalog-pinned Hy 7B model"]
fn recover_generated_term_history_control() {
    run_generated_term_history(true);
}

fn run_generated_term_history(force_recovery: bool) {
    let cases = [
        (
            "es",
            "transfer",
            "Un transbordo permite cambiar de autobús sin comprar otro billete.",
            "Rosa hizo <em>el transbordo</em> bajo la lluvia. Conservó los dos recibos.",
        ),
        (
            "fr",
            "crossing",
            "Le passeur a amarré le bac à la rive nord.",
            "Zoé regagne <strong>le bac</strong> avant son père. Aucun des sacs ne manque.",
        ),
        (
            "es",
            "copy",
            "La directora leyó el acta de la reunión en voz alta.",
            "Iván archivó <strong>el acta</strong> sin corregir la fecha. Solo envió una copia.",
        ),
        (
            "fr",
            "locker",
            "La consigne de la gare garde les valises pendant la nuit.",
            "Alice retourne à <em>la consigne</em> avec son reçu. Sa sœur reste dans le hall.",
        ),
        (
            "es",
            "station",
            "La estación de tren tiene tres andenes cubiertos.",
            "El otoño es <em>la estación</em> más lluviosa aquí. En abril apenas llueve.",
        ),
        (
            "fr",
            "room",
            "La pièce de monnaie est tombée derrière le comptoir.",
            "Dans <strong>la pièce</strong> du fond, deux fenêtres donnent sur le jardin. La troisième donne sur la rue.",
        ),
        (
            "es",
            "plant",
            "La planta del patio necesita agua todos los días.",
            "El ascensor se detuvo en <strong>la segunda planta</strong>. Nadie bajó.",
        ),
        (
            "fr",
            "theft",
            "Le vol de Lyon a atterri avec une heure de retard.",
            "La police enquête sur <em>le vol</em> des tableaux. Les cadres sont restés au mur.",
        ),
    ];
    compare_history_cases(&cases, force_recovery);
}

/// Generate both arms for every case so selection can be audited independently
/// of whether supplying history would have helped a particular passage.
#[test]
#[ignore = "requires the catalog-pinned Hy 7B model and bilingual grading"]
fn compare_fresh_word_senses() {
    let cases = [
        (
            "es",
            "queue",
            "La cola del zorro rozaba la nieve.",
            "La <em>cola</em> avanzaba lentamente ante la farmacia. Eva esperaba detrás de Luis.",
        ),
        (
            "es",
            "letter",
            "La carta llegó al buzón de Elena el lunes.",
            "El camarero dejó la <strong>carta</strong> junto al pan. Eva pidió la sopa más barata.",
        ),
        (
            "es",
            "receipt",
            "El resguardo acredita que pagaste la fianza.",
            "Luis dobló el <em>resguardo</em> y lo guardó en el bolsillo. No pidió otra copia.",
        ),
        (
            "es",
            "spring",
            "El barco regresó al muelle antes del amanecer.",
            "En el taller del puerto, el <strong>muelle</strong> del reloj se rompió. La esfera quedó intacta.",
        ),
        (
            "es",
            "dock",
            "Ataron la lancha al muelle antes de comer.",
            "Ana volvió al <em>muelle</em> con una cesta vacía. La lancha seguía allí.",
        ),
        (
            "es",
            "counter",
            "La enfermera puso los folletos sobre el mostrador.",
            "Alguien dejó un guante en el <strong>mostrador</strong>. Nadie reclamó el guante.",
        ),
        (
            "fr",
            "glasses",
            "Le serveur a rempli le verre de jus.",
            "Le <em>verre</em> de la fenêtre est fendu. La poignée fonctionne encore.",
        ),
        (
            "fr",
            "agency",
            "L’agence loue des vélos près du canal.",
            "Lina retourne à <strong>l’agence</strong> avec les deux casques. Elle garde le reçu.",
        ),
        (
            "fr",
            "hearing",
            "Le juge a suspendu son audience pour une heure.",
            "Après la diffusion du procès, <em>l’audience</em> de la chaîne a doublé. Les abonnements restent stables.",
        ),
        (
            "fr",
            "tray",
            "Le serveur portait un plateau chargé de tasses.",
            "Il posa le <strong>plateau</strong> sur le comptoir sans renverser le lait. Deux tasses étaient vides.",
        ),
        (
            "fr",
            "tray-land",
            "Le pâtissier a rangé le plateau dans la cuisine.",
            "Le village se trouve sur un <em>plateau</em> à mille mètres. La route monte encore après le pont.",
        ),
        (
            "fr",
            "ferry-new",
            "Le marin a repeint la coque du bac au printemps.",
            "Émile rejoint le <strong>bac</strong> avec son chien. Sa sœur attend encore sur la berge.",
        ),
    ];
    compare_history_cases(&cases, false);
}

fn compare_history_cases(cases: &[(&str, &str, &str, &str)], force_recovery: bool) {
    use crate::translation::{
        commands::tests::{fixture, invoke},
        models::catalog::{manifest_by_id, verified::verify_local_model, HY_MT3_ID},
        source::load_reader_snapshot,
    };
    use serde_json::json;
    use std::{cell::RefCell, path::Path};

    let weights = std::env::var("PAPERCUT_HY_TEST_MODEL").unwrap();
    let pin = manifest_by_id(HY_MT3_ID).unwrap().files[0];
    verify_local_model(Path::new(&weights), pin.bytes, pin.sha256).unwrap();
    let model = Session::load(Path::new(&weights), false).unwrap();
    for &(lang, case, first, later) in cases {
        if force_recovery && case != "crossing" {
            continue;
        }
        let mut first_readback = None;
        for use_history in [false, true] {
            let (_dir, app, window) = fixture();
            let path = Path::new(&app.config().identifier).join("sample.html");
            std::fs::write(
                &path,
                format!("<html lang='{lang}'><body><p>{first}</p><p>{later}</p></body></html>"),
            )
            .unwrap();
            let batch = invoke(
                &window,
                "document_uploads_import_paths",
                json!({"request":{"paths":[path]}}),
            )
            .unwrap();
            assert_eq!(batch["failures"], json!([]));
            let url = batch["imported"][0]["url"].as_str().unwrap();
            let source = load_reader_snapshot(app.handle(), url).unwrap();
            let history = RefCell::new(None::<String>);
            let prompt = |current: &str| {
                if use_history {
                    if let Some(english) = history.borrow().as_ref() {
                        return format!(
                            "Earlier source: {first}\nEarlier English draft: {english}\n\
                             Use the earlier wording only if the meaning fits. Translate only the current HTML passage.\n\
                             ### Current HTML\n{current}"
                        );
                    }
                }
                current.to_owned()
            };
            let generate = |s: &str| model.generate(lang, &prompt(s), || Ok(()));
            let mut recoveries = 0;
            let (html, counts) = render(
                None,
                &source.view_html,
                case,
                lang,
                || false,
                |input| {
                    if force_recovery && history.borrow().is_some() {
                        Ok(Err(
                            crate::translation::inference::GenerationLimit::InvalidOutput,
                        ))
                    } else {
                        generate(input)
                    }
                },
                |_| unreachable!(),
                |target, _, _, _| {
                    recoveries += 1;
                    recovery::recover_paragraph(
                        target,
                        lang,
                        false,
                        &|s| model.prompt_fits(&prompt(s)),
                        generate,
                    )
                },
                |_, _, _, blocks| {
                    for block in blocks {
                        if block.section_ordinal == Some(0) && !block.retained {
                            *history.borrow_mut() =
                                Some(block.runs.iter().map(|r| r.text.as_str()).collect());
                        }
                    }
                    Ok(())
                },
            )
            .unwrap();
            if force_recovery {
                assert_eq!(recoveries, 1);
            }
            assert_eq!(counts.translated + counts.retained, 2);
            let req = serde_json::from_value(json!({"documentUrl":url,"modelId":HY_MT3_ID,"sourceLanguage":lang,"targetLanguage":"en","qualityMode":"balanced"})).unwrap();
            let stored = storage::persist_rendered(
                app.handle(),
                &req,
                &source,
                "term-history",
                case.into(),
                html.clone(),
                counts.translated,
                counts.retained,
                None,
            )
            .unwrap();
            let reopened = load_reader_snapshot(app.handle(), &stored.document_url).unwrap();
            let paragraphs = |s: &str| {
                parse_html_document(s)
                    .select("p")
                    .unwrap()
                    .map(|p| p.as_node().to_string())
                    .collect::<Vec<_>>()
            };
            let paragraphs_out = paragraphs(&reopened.view_html);
            let content = |s: &str| {
                parse_html_document(s)
                    .select("p")
                    .unwrap()
                    .map(|p| {
                        (
                            p.text_contents(),
                            p.as_node()
                                .select("em,strong")
                                .unwrap()
                                .map(|m| (m.name.local.to_string(), m.text_contents()))
                                .collect::<Vec<_>>(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(content(&reopened.view_html), content(&html));
            assert_eq!(paragraphs_out.len(), 2);
            assert_eq!(
                load_reader_snapshot(app.handle(), url).unwrap().view_html,
                source.view_html
            );
            if let Some(expected) = first_readback.as_ref() {
                assert_eq!(&paragraphs_out[0], expected);
            } else {
                first_readback = Some(paragraphs_out[0].clone());
            }
            println!(
                "TERM {}",
                json!({"case":case,"language":lang,"context":use_history,"recoveries":recoveries,"retained":counts.retained,"paragraphs":paragraphs_out})
            );
        }
    }
}

/// Emit the reopened synthetic passages for bilingual grading. A well-formed
/// saved paragraph can still reverse polarity or omit the noun being corrected.
#[test]
#[ignore = "requires local Hy 7B weights and bilingual grading"]
fn grade_editorial_comparisons() {
    run_editorial_comparisons(false);
}

#[test]
#[ignore = "requires local Hy 7B weights and paired bilingual grading"]
fn grade_negation_retry() {
    run_editorial_comparisons(true);
}

fn run_editorial_comparisons(negation_retry: bool) {
    use crate::translation::{
        commands::tests::{fixture, invoke},
        models::catalog::{manifest_by_id, verified::verify_local_model, HY_MT3_ID},
        source::load_reader_snapshot,
    };
    use serde_json::json;
    let weights = std::path::PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap());
    let pin = manifest_by_id(HY_MT3_ID).unwrap().files[0];
    verify_local_model(&weights, pin.bytes, pin.sha256).unwrap();
    let model = Session::load(&weights, true).unwrap();
    for lang in ["es", "fr"] {
        let (_dir, app, window) = fixture();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "src/translation/tests/fixtures/editorial-comparisons-{lang}.html"
        ));
        let batch = invoke(
            &window,
            "document_uploads_import_paths",
            json!({"request":{"paths":[path]}}),
        )
        .unwrap();
        assert_eq!(batch["failures"], json!([]));
        let url = batch["imported"][0]["url"].as_str().unwrap();
        let source = load_reader_snapshot(app.handle(), url).unwrap();
        // Use the same instruction on every trial input, including good drafts'
        // sources, to measure the cost of choosing an unnecessary retry.
        let prompt = |s: &str| {
            if negation_retry {
                format!("Translate the entire passage into English. Preserve who did or did not do each action. In comparisons, preserve what is equal, greater or smaller, even across an intervening clause. If helpful, restate each clause in natural English. Preserve all other details and inline markup. Return only the translated passage.\n\n{s}")
            } else {
                s.to_owned()
            }
        };
        let generate = |s: &str| model.generate(lang, &prompt(s), || Ok(()));
        let (html, c) = render(
            None,
            &source.view_html,
            "Controls",
            lang,
            || false,
            generate,
            |_| unreachable!(),
            |n, _, _, _| {
                recovery::recover_paragraph(
                    n,
                    lang,
                    false,
                    &|s| model.prompt_fits(&prompt(s)),
                    generate,
                )
            },
            |_, _, _, _| Ok(()),
        )
        .unwrap();
        let req=serde_json::from_value(json!({"documentUrl":url,"modelId":HY_MT3_ID,"sourceLanguage":lang,"targetLanguage":"en","qualityMode":"balanced"})).unwrap();
        let saved = storage::persist_rendered(
            app.handle(),
            &req,
            &source,
            "grade",
            "Controls".into(),
            html,
            c.translated,
            c.retained,
            None,
        )
        .unwrap();
        let reader = load_reader_snapshot(app.handle(), &saved.document_url).unwrap();
        let doc = parse_html_document(&reader.view_html);
        assert_eq!(doc.select("p").unwrap().count(), 12);
        for (i, p) in doc.select("p").unwrap().enumerate() {
            println!("reopened {lang} {} {}", i + 1, p.as_node());
        }
    }
}
