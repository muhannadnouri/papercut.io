//! Compare grouping methods on the same ranked passages from public HTML sources.
use super::*;
use crate::document_uploads::{
    html::parse_html_document,
    semantic::exploration::{compare, Candidate},
};
use crate::search_embeddings::{ModelSelection, SearchEmbeddingState};
use serde::Deserialize;
use std::{fs, fs::OpenOptions, time::Instant};

#[derive(Deserialize)]
struct Corpus {
    documents: Vec<Document>,
    queries: Vec<Query>,
}

#[derive(Deserialize)]
struct Document {
    id: String,
    domain: String,
    source: String,
    html: String,
}

#[derive(Deserialize)]
struct Query {
    id: String,
    query: String,
    scope: Option<String>,
}

#[test]
#[ignore = "requires a prepared public HTML corpus and the verified Small INT8 model cache"]
fn compare_real_exploration_methods() {
    let input = std::env::var_os("PAPERCUT_EXPLORATION_REAL_CORPUS").unwrap();
    let output = std::env::var_os("PAPERCUT_EXPLORATION_EVAL_OUTPUT").unwrap();
    let models = PathBuf::from(std::env::var_os("PAPERCUT_EMBEDDING_TEST_MODELS").unwrap());
    let corpus: Corpus = serde_json::from_slice(&fs::read(input).unwrap()).unwrap();
    let provider = SearchEmbeddingState::default();
    provider
        .activate(&models.join("dynamic-int8"), ModelSelection::DynamicInt8)
        .unwrap();
    let (encoder, dimensions) = provider.index_encoder_identity().unwrap();
    let identity = Identity::new(&encoder, dimensions).unwrap();
    let library = Library::new();
    let mut db = library.db();
    for doc in &corpus.documents {
        let parsed = parse_html_document(&doc.html);
        assert!(!parsed.sections.is_empty(), "{}", doc.id);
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
    for doc in &corpus.documents {
        let snapshot = source(&mut db, &doc.id).unwrap().unwrap();
        synchronize(
            &mut db,
            &identity,
            &snapshot,
            |title, heading, text| provider.index_passage_ranges(&encoder, title, heading, text),
            |text| provider.index_encode(&encoder, text),
            || Ok(()),
            |_| {},
        )
        .unwrap();
    }

    let mut reports = Vec::new();
    for query in corpus.queries {
        let urls = query.scope.as_ref().map(|scope| {
            corpus
                .documents
                .iter()
                .filter(|doc| &doc.domain == scope)
                .map(|doc| format!("/uploads/{}.html", doc.id))
                .collect::<Vec<_>>()
        });
        let start = Instant::now();
        let response = retrieve(
            &mut db,
            &identity,
            &request(json!({
                "query": query.query, "documentUrls": urls, "limit": 50
            })),
            |text| provider.index_encode(&encoder, text),
            || {
                if start.elapsed().as_secs() >= 10 {
                    return Err("Native query timed out".into());
                }
                Ok(())
            },
        )
        .unwrap();
        let response = serde_json::to_value(response).unwrap();
        assert_eq!(response["availability"], "ready");
        let results = response["results"].as_array().unwrap();
        let mut stmt = db
            .prepare(
                "SELECT vector, vector_hash FROM upload_semantic_passages
             WHERE document_id=?1 AND section_ordinal=?2 AND byte_start=?3 AND byte_end=?4",
            )
            .unwrap();
        let vectors: Vec<_> = results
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
            .collect();
        let candidates: Vec<_> = results
            .iter()
            .zip(&vectors)
            .map(|(result, vector)| Candidate {
                vector,
                text: result["text"].as_str().unwrap(),
                heading: result["sectionTitle"].as_str(),
            })
            .collect();
        let methods = compare(&candidates, &query.query);
        assert_eq!(methods["anchoredNeighbors"]["Ok"], response["exploration"]);
        assert_eq!(
            methods["anchoredNeighbors"]["Err"],
            response["explorationUnavailableReason"]
        );
        reports.push(
            json!({"id": query.id, "query": query.query, "response": response,
            "methods": methods}),
        );
    }
    let sources: Vec<_> = corpus
        .documents
        .iter()
        .map(|doc| json!({"id":doc.id, "source":doc.source, "domain":doc.domain}))
        .collect();
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .unwrap();
    serde_json::to_writer_pretty(file, &json!({"sources":sources,"queries":reports})).unwrap();
}
