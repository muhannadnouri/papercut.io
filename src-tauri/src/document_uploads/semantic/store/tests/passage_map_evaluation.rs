//! Export ranked passages and their map links from a public HTML corpus.
use super::*;
use crate::document_uploads::{html::parse_html_document, search::search_uploads_with_db};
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
    language: Option<String>,
    html: String,
}

#[derive(Deserialize)]
struct Query {
    id: String,
    query: String,
    scope: Option<String>,
    document_ids: Option<Vec<String>>,
    #[serde(default)]
    exact_phrases: Vec<String>,
}

#[test]
#[ignore = "requires a prepared public HTML corpus and the verified Small INT8 model cache"]
fn evaluate_passage_map() {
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

    let export_search = std::env::var_os("PAPERCUT_EXPLORATION_EXPORT_SEARCH").is_some();
    let mut reports = Vec::new();
    for query in corpus.queries {
        assert!(query.scope.is_none() || query.document_ids.is_none());
        let urls = query
            .document_ids
            .as_ref()
            .map(|ids| {
                ids.iter()
                    .map(|id| {
                        assert!(corpus.documents.iter().any(|doc| &doc.id == id), "{id}");
                        format!("/uploads/{id}.html")
                    })
                    .collect::<Vec<_>>()
            })
            .or_else(|| {
                query.scope.as_ref().map(|scope| {
                    corpus
                        .documents
                        .iter()
                        .filter(|doc| &doc.domain == scope)
                        .map(|doc| format!("/uploads/{}.html", doc.id))
                        .collect::<Vec<_>>()
                })
            });
        let start = Instant::now();
        let response = retrieve(
            &mut db,
            &identity,
            &request(json!({
                "query": query.query, "documentUrls": urls, "exactPhrases": query.exact_phrases, "limit": 50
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
        let mut report = json!({"id": query.id, "query": query.query, "response": response});
        if export_search {
            report["conceptualMs"] = json!(start.elapsed().as_secs_f64() * 1000.0);
            for mode in ["all", "broader"] {
                let input = serde_json::from_value(json!({
                    "query": query.query, "documentUrls": urls, "exactPhrases": query.exact_phrases,
                    "mode": mode, "limit": 50,
                }))
                .unwrap();
                let (result, measurements) =
                    search_uploads_with_db(input, || Ok(library.db()), |_| {}).unwrap();
                report[mode] = json!({"response": result, "measurements": measurements});
            }
        }
        reports.push(report);
    }
    let sources: Vec<_> = corpus
        .documents
        .iter()
        .map(|doc| {
            let mut source = json!({"id":doc.id, "source":doc.source, "domain":doc.domain});
            if let Some(language) = &doc.language {
                source["language"] = json!(language);
            }
            source
        })
        .collect();
    let mut report = json!({"sources":sources,"queries":reports});
    if export_search {
        report["sourceSections"] = json!(corpus
            .documents
            .iter()
            .map(|doc| {
                let snapshot = source(&mut db, &doc.id).unwrap().unwrap();
                (
                    doc.id.as_str(),
                    snapshot
                        .sections
                        .iter()
                        .map(|section| {
                            json!({
                                "sectionIndex": section.ordinal,
                                "text": section.text, "bodyRanges": section.body_ranges.iter()
                                    .map(|range| [range.start, range.end]).collect::<Vec<_>>(),
                            })
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<std::collections::BTreeMap<_, _>>());
    }
    if std::env::var_os("PAPERCUT_EXPLORATION_EXPORT_BODY").is_some() {
        report["bodyPassages"] = json!(export_body_passages(&mut db, &corpus.documents));
    }
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .unwrap();
    serde_json::to_writer_pretty(file, &report).unwrap();
}

// Use the existing source reader and role ranges from the test's disposable index.
fn export_body_passages(db: &mut Connection, documents: &[Document]) -> Vec<Value> {
    let mut body = Vec::new();
    for document in documents {
        let snapshot = source(db, &document.id).unwrap().unwrap();
        let mut statement = db
            .prepare(
                "SELECT section_ordinal,byte_start,byte_end,content_hash
                 FROM upload_semantic_passages WHERE document_id=?1
                 ORDER BY section_ordinal,byte_start,byte_end",
            )
            .unwrap();
        let mut rows = statement.query([&document.id]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let ordinal: usize = row.get(0).unwrap();
            let start: usize = row.get(1).unwrap();
            let end: usize = row.get(2).unwrap();
            let expected_hash: String = row.get(3).unwrap();
            let section = snapshot
                .sections
                .iter()
                .find(|s| s.ordinal == ordinal)
                .unwrap();
            if !section
                .body_ranges
                .iter()
                .any(|range| range.start <= start && end <= range.end)
            {
                continue;
            }
            let text = section.text.get(start..end).unwrap();
            let input = passage_input(&snapshot.title, section.heading.as_deref(), text);
            assert_eq!(
                format!("{:x}", Sha256::digest(input.as_bytes())),
                expected_hash
            );
            body.push(json!({
                "documentId": document.id, "sectionIndex": ordinal, "sectionTitle": section.heading,
                "byteStart": start, "byteEnd": end, "contentHash": expected_hash, "text": text,
            }));
        }
    }
    body
}
