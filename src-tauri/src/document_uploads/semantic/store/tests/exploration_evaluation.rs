//! Offline evaluation over authored test passages and a checksum-verified app model.
use super::*;
use crate::document_uploads::semantic::exploration::{diagnose_holdout, Candidate};
use crate::search_embeddings::{ModelSelection, SearchEmbeddingState};
use serde::Deserialize;
use std::{fs::OpenOptions, path::PathBuf, time::Instant};

#[derive(Deserialize)]
struct FixtureDocument {
    id: String,
    domain: String,
    topic: Option<String>,
    language: String,
    title: String,
    heading: Option<String>,
    text: String,
}

#[derive(Deserialize)]
struct FixtureQuery {
    id: String,
    query: String,
    domains: Option<Vec<String>>,
    topics: Option<Vec<String>>,
    relevant: Vec<String>,
}

#[derive(Deserialize)]
struct Fixture {
    documents: Vec<FixtureDocument>,
    queries: Vec<FixtureQuery>,
}

#[test]
#[ignore = "uses an explicit verified Small model cache and local ONNX Runtime"]
fn held_out_exploration_evaluation() {
    let models = PathBuf::from(
        std::env::var_os("PAPERCUT_EMBEDDING_TEST_MODELS").expect("set the local model cache root"),
    );
    let output = PathBuf::from(
        std::env::var_os("PAPERCUT_EXPLORATION_EVAL_OUTPUT").expect("set a new report path"),
    );
    let fixture: Fixture = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../scripts/fixtures/search-exploration/held-out.json"
    )))
    .unwrap();
    let format =
        std::env::var("PAPERCUT_EMBEDDING_TEST_FORMAT").unwrap_or_else(|_| "dynamic-int8".into());
    let selection = match format.as_str() {
        "float32" => ModelSelection::Float32,
        "dynamic-int8" => ModelSelection::DynamicInt8,
        _ => panic!("choose float32 or dynamic-int8 for the held-out evaluation"),
    };
    let provider = SearchEmbeddingState::default();
    provider.activate(&models.join(&format), selection).unwrap();
    let (encoder, dimensions) = provider.index_encoder_identity().unwrap();
    let identity = Identity::new(&encoder, dimensions).unwrap();
    let mut runs = Vec::new();
    for keep_metadata in [true, false] {
        let library = Library::new();
        let mut db = library.db();
        for doc in &fixture.documents {
            let parsed = ParsedDocument {
                title: if keep_metadata { &doc.title } else { "Source" }.into(),
                format: "html".into(),
                view_html: String::new(),
                sections: vec![ParsedSection {
                    heading: if keep_metadata {
                        doc.heading.clone()
                    } else {
                        None
                    },
                    text: doc.text.clone(),
                    page_index: None,
                    body_ranges: None,
                }],
                cover: None,
                outline: Vec::new(),
                assets: Vec::new(),
            };
            upsert_document(
                &mut db,
                &doc.id,
                &format!("/uploads/{}.html", doc.id),
                &parsed,
                None,
                StoredSourceKind::Html,
                1,
                1,
                PdfTextStatus::Ready,
            )
            .unwrap();
        }
        initialize(&mut db, &identity).unwrap();
        for doc in &fixture.documents {
            let snapshot = source(&mut db, &doc.id).unwrap().unwrap();
            synchronize(
                &mut db,
                &identity,
                &snapshot,
                |title, heading, text| {
                    provider.index_passage_ranges(&encoder, title, heading, text)
                },
                |text| provider.index_encode(&encoder, text),
                || Ok(()),
                |_| {},
            )
            .unwrap();
        }
        let mut responses = Vec::new();
        for query in &fixture.queries {
            let urls = query.domains.as_ref().map(|domains| {
                fixture
                    .documents
                    .iter()
                    .filter(|doc| {
                        domains.contains(&doc.domain)
                            && query.topics.as_ref().is_none_or(|topics| {
                                doc.topic
                                    .as_ref()
                                    .is_some_and(|topic| topics.contains(topic))
                            })
                    })
                    .map(|doc| format!("/uploads/{}.html", doc.id))
                    .collect::<Vec<_>>()
            });
            let start = Instant::now();
            let response = retrieve(
                &mut db,
                &identity,
                &request(json!({"query": query.query, "documentUrls": urls, "limit": 50})),
                |input| provider.index_encode(&encoder, input),
                || {
                    if start.elapsed().as_secs() >= 10 {
                        Err("Evaluation query exceeded the native query budget".into())
                    } else {
                        Ok(())
                    }
                },
            )
            .unwrap();
            let response = serde_json::to_value(response).unwrap();
            assert_eq!(response["availability"], "ready");
            let diagnostics = diagnose(&db, &identity, &fixture, query, &response);
            responses.push(json!({
                "id": query.id,
                "response": response,
                "diagnostics": diagnostics,
            }));
        }
        runs.push(json!({
            "metadata": if keep_metadata { "authored" } else { "neutral" },
            "queries": responses,
        }));
    }
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .unwrap();
    serde_json::to_writer_pretty(
        file,
        &json!({"model": format!("multilingual-e5-small/{format}"), "runs": runs}),
    )
    .unwrap();
}

// The fixture database is immutable during this probe. Read only the vectors
// for the exact source spans already validated by the production query.
fn diagnose(
    db: &Connection,
    identity: &Identity,
    fixture: &Fixture,
    query: &FixtureQuery,
    response: &Value,
) -> Value {
    let results = response["results"].as_array().unwrap();
    let mut stmt = db
        .prepare(
            "SELECT vector,vector_hash FROM upload_semantic_passages
         WHERE document_id=?1 AND section_ordinal=?2 AND byte_start=?3 AND byte_end=?4",
        )
        .unwrap();
    let vectors = results
        .iter()
        .map(|result| {
            let (bytes, hash): (Vec<u8>, String) = stmt
                .query_row(
                    params![
                        result["documentId"].as_str().unwrap(),
                        result["sectionIndex"].as_i64().unwrap(),
                        result["byteStart"].as_i64().unwrap(),
                        result["byteEnd"].as_i64().unwrap(),
                    ],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            decode(&bytes, identity.dimensions, &hash).unwrap()
        })
        .collect::<Vec<_>>();
    let candidates = results
        .iter()
        .zip(&vectors)
        .map(|(result, vector)| Candidate {
            vector,
            text: result["text"].as_str().unwrap(),
            heading: result["sectionTitle"].as_str(),
        })
        .collect::<Vec<_>>();
    let annotations = results
        .iter()
        .map(|result| {
            let document = fixture
                .documents
                .iter()
                .find(|doc| result["documentId"] == doc.id)
                .unwrap();
            let relevant = document
                .topic
                .as_ref()
                .filter(|topic| query.relevant.contains(topic));
            relevant.map(|topic| (topic.as_str(), document.language.as_str()))
        })
        .collect::<Vec<_>>();
    diagnose_holdout(&candidates, &annotations)
}
