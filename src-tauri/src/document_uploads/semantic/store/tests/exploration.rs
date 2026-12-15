use super::*;

#[test]
fn conceptual_exploration_matches_ranked_winners_and_preserves_evidence() {
    let library = Library::new();
    let mut db = library.db();
    let key = identity();
    for (id, text) in [
        ("000000", "Coral bleaching appeared in another survey."),
        ("a00000", "Coral bleaching affects shallow reefs."),
        ("b00000", "Seed dispersal supports forest growth."),
        ("c00000", "Coral bleaching harms reef cover."),
        ("d00000", "Seed dispersal relies on insects."),
        ("e00000", "Coral bleaching appeared in a separate survey."),
    ] {
        let context = if id == "e00000" {
            "Other dates."
        } else {
            "Field records give the dates."
        };
        put(&mut db, id, "Field records", &[text, context]);
    }
    initialize(&mut db, &key).unwrap();
    for id in document_ids(&db).unwrap() {
        let indexed_source = source(&mut db, &id).unwrap().unwrap();
        synchronize(
            &mut db,
            &key,
            &indexed_source,
            |_, _, text| Ok(vec![0..text.len()]),
            |input| {
                Ok(if input.contains("Section 1") {
                    vec![-1.0, 0.0]
                } else if input.contains("Seed dispersal") {
                    vec![0.0, 1.0]
                } else {
                    vec![1.0, 0.0]
                })
            },
            || Ok(()),
            |_| {},
        )
        .unwrap();
    }
    let input = request(json!({
        "query":"Coral bleaching and seed dispersal",
        "exactPhrases":["field records"],
        "documentUrls":["/uploads/a00000.html","/uploads/b00000.html","/uploads/c00000.html","/uploads/d00000.html","/uploads/e00000.html"],
        "limit":4
    }));
    let run = |db: &mut Connection, allow: &mut dyn FnMut() -> bool| {
        let encodes = Cell::new(0);
        let response = retrieve_with_budget(
            db,
            &key,
            &input,
            |_| {
                encodes.set(encodes.get() + 1);
                Ok(vec![std::f32::consts::FRAC_1_SQRT_2; 2])
            },
            || Ok(()),
            allow,
        )
        .unwrap();
        assert_eq!(encodes.get(), 1);
        serde_json::to_value(response).unwrap()
    };
    let baseline = run(&mut db, &mut || false);
    let mut mapped = run(&mut db, &mut || true);
    let exploration = mapped
        .as_object_mut()
        .unwrap()
        .remove("exploration")
        .unwrap();
    assert_eq!(
        mapped
            .as_object_mut()
            .unwrap()
            .remove("passageNeighborhoods"),
        Some(json!([[2], [3], [0], [1]]))
    );
    assert_eq!(baseline["explorationUnavailableReason"], "time-budget");
    assert!(mapped.get("explorationUnavailableReason").is_none());
    let mut ranked = baseline.clone();
    ranked
        .as_object_mut()
        .unwrap()
        .remove("explorationUnavailableReason");
    assert_eq!(mapped, ranked);
    assert_eq!(mapped["scannedPassages"], 8);
    assert_eq!(mapped["eligibleDocuments"], 5);
    assert_eq!(mapped["indexedDocuments"], 5);
    for (index, expected) in ["a00000", "b00000", "c00000", "d00000"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(mapped["results"][index]["documentId"], expected);
        assert_eq!(mapped["results"][index]["sectionIndex"], 0);
        assert_eq!(
            mapped["results"][index]["context"][0]["text"],
            "Field records give the dates."
        );
    }
    assert_eq!(
        exploration,
        json!({
            "groups":[
                {"id":0, "label":"Coral bleaching", "resultIndices":[0,2]},
                {"id":1, "label":"Seed dispersal", "resultIndices":[1,3]}
            ],
            "ungroupedResultIndices":[]
        })
    );
    println!("{}", serde_json::to_string_pretty(&exploration).unwrap());
    let mut first_check = true;
    assert_eq!(
        baseline,
        run(&mut db, &mut || std::mem::take(&mut first_check))
    );

    let mut first_check = true;
    let mut writer = library.db();
    let result = retrieve_with_budget(
        &mut db,
        &key,
        &input,
        |_| Ok(vec![std::f32::consts::FRAC_1_SQRT_2; 2]),
        || Ok(()),
        || {
            if !std::mem::take(&mut first_check) {
                update_document_title(&mut writer, "/uploads/a00000.html", "Changed").unwrap();
            }
            true
        },
    );
    assert!(result.err().unwrap().contains("library changed"));
    let partial = run(&mut db, &mut || true);
    assert_eq!(partial["availability"], "partial");
    assert!(partial.get("exploration").is_none());
    assert!(partial.get("explorationUnavailableReason").is_none());
    assert!(partial.get("passageNeighborhoods").is_none());
}

/// Compare the same bounded results with and without exploration in the real
/// read-only query path while scaling the number of scanned documents.
#[test]
#[ignore = "development-host scale probe: 550 documents and 55,000 synthetic vectors"]
fn conceptual_exploration_scale() {
    use std::{hint::black_box, time::Instant};

    const DOCUMENTS: usize = 550;
    const SECTIONS: usize = 100;
    const DIMENSIONS: usize = 384;
    const TOPICS: [&str; 6] = [
        "Electric buses connect downtown.",
        "Harbor ferries cross the bay.",
        "Native pollination supports diversity.",
        "Coral bleaching damages reefs.",
        "Seed dispersal supports forests.",
        "River erosion shapes valleys.",
    ];

    let library = Library::new();
    let mut db = library.db();
    let key = Identity::new("synthetic-exploration-scale", DIMENSIONS).unwrap();
    let title = "Field guide";
    for doc in 0..DOCUMENTS {
        put(
            &mut db,
            &format!("doc{doc:03}"),
            title,
            &[TOPICS[doc % TOPICS.len()]; SECTIONS],
        );
    }
    initialize(&mut db, &key).unwrap();
    let tx = db.transaction().unwrap();
    {
        let mut insert = tx
            .prepare(
                "INSERT INTO upload_semantic_passages
             (document_id,section_ordinal,byte_start,byte_end,content_hash,vector,vector_hash)
             VALUES (?1,?2,0,?3,?4,?5,?6)",
            )
            .unwrap();
        for (topic, text) in TOPICS.iter().enumerate() {
            let mut vector = [0.0f32; DIMENSIONS];
            vector[topic + 1] = 1.0;
            let bytes: Vec<u8> = vector.into_iter().flat_map(f32::to_le_bytes).collect();
            let checksum = format!("{:x}", Sha256::digest(&bytes));
            for section in 0..SECTIONS {
                let input = passage_input(title, Some(&format!("Section {section}")), text);
                let hash = format!("{:x}", Sha256::digest(input));
                for doc in (topic..DOCUMENTS).step_by(TOPICS.len()) {
                    insert
                        .execute(params![
                            format!("doc{doc:03}"),
                            section,
                            text.len(),
                            hash,
                            bytes,
                            checksum
                        ])
                        .unwrap();
                }
            }
        }
    }
    tx.execute("UPDATE upload_semantic_documents SET ready=1", [])
        .unwrap();
    tx.commit().unwrap();
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    drop(db);
    let path = library.0.join("search.sqlite3");
    let mut db =
        Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let input = request(json!({"query":"How do electric buses serve field routes?"}));
    let mut query_vector = vec![0.0; DIMENSIONS];
    query_vector[0] = 1.0;
    let mut run = |collect, build| {
        let mut first = true;
        let mut encodes = 0;
        let start = Instant::now();
        let response = retrieve_with_budget(
            &mut db,
            &key,
            &input,
            |_| {
                encodes += 1;
                Ok(query_vector.clone())
            },
            || Ok(()),
            || {
                if std::mem::take(&mut first) {
                    collect
                } else {
                    build
                }
            },
        )
        .unwrap();
        let micros = start.elapsed().as_micros() as i64;
        assert_eq!(encodes, 1);
        (response, micros)
    };
    let (baseline, _) = run(false, false);
    let mut baseline = serde_json::to_value(baseline).unwrap();
    baseline
        .as_object_mut()
        .unwrap()
        .remove("explorationUnavailableReason");
    let (mapped, _) = run(true, true);
    let mut mapped = serde_json::to_value(mapped).unwrap();
    let exploration = mapped
        .as_object_mut()
        .unwrap()
        .remove("exploration")
        .unwrap();
    mapped
        .as_object_mut()
        .unwrap()
        .remove("explorationRankRejectedPairs");
    mapped
        .as_object_mut()
        .unwrap()
        .remove("passageNeighborhoods");
    assert_eq!(baseline, mapped);
    assert_eq!(mapped["scannedPassages"], DOCUMENTS * SECTIONS);
    assert_eq!(mapped["indexedDocuments"], DOCUMENTS);
    assert_eq!(mapped["results"].as_array().unwrap().len(), 50);
    assert_eq!(exploration["groups"].as_array().unwrap().len(), 1);
    assert_eq!(exploration["groups"][0]["resultIndices"], json!([0, 6]));
    let mut samples = [[0; 32]; 5];
    for trial in 0..32 {
        let mut measured = [0; 3];
        for offset in 0..3 {
            let mode = (trial + offset) % 3;
            let (response, micros) = run(mode > 0, mode == 2);
            black_box(response);
            measured[mode] = micros;
        }
        let [baseline, retained, mapped] = measured;
        for (sample, value) in samples.iter_mut().zip([
            baseline,
            retained,
            mapped,
            retained - baseline,
            mapped - baseline,
        ]) {
            sample[trial] = value;
        }
    }
    for (phase, sample) in [
        "baseline",
        "retain only",
        "explore",
        "retention delta",
        "exploration delta",
    ]
    .into_iter()
    .zip(&mut samples)
    {
        sample.sort_unstable();
        println!(
            "{phase}: p50={} p95={} max={} µs",
            sample[15], sample[30], sample[31]
        );
    }
}
