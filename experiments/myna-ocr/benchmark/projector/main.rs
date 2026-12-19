#![allow(dead_code)]

#[path = "../../../../src-tauri/src/document_uploads/pdf/narration.rs"]
mod narration;
#[path = "../../../../src-tauri/src/document_uploads/pdf/page_text.rs"]
mod page_text;

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;

use page_text::PageTextLayer;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    id: String,
    native_pages: Vec<PageTextLayer>,
    pages: Vec<PageTextLayer>,
}

#[derive(Deserialize)]
struct Input {
    documents: Vec<Document>,
}

fn projection(layers: &[PageTextLayer]) -> Value {
    let mut counts = HashMap::new();
    for (index, layer) in layers.iter().enumerate() {
        assert_eq!(layer.page_index, index as u32);
        for key in narration::edge_keys(layer.clone()) {
            *counts.entry(key).or_insert(0usize) += 1;
        }
    }
    let repeated = counts
        .into_iter()
        .filter(|(_, count)| *count >= 3)
        .map(|(key, _)| key)
        .collect();
    let pages = layers
        .iter()
        .map(|layer| {
            let (text, body_ranges) = narration::search_content(layer.clone(), &repeated);
            json!({"index": layer.page_index, "text": text, "body_ranges_utf8": body_ranges})
        })
        .collect::<Vec<_>>();
    let narration = narration::reconstruct_narration_segments(layers.len() as u32, |index| {
        Ok::<_, std::convert::Infallible>(layers[index as usize].clone())
    })
    .unwrap();
    json!({"pages": pages, "narration": narration})
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = if let Some(path) = std::env::args_os().nth(1) {
        serde_json::from_reader(std::fs::File::open(PathBuf::from(path))?)?
    } else {
        serde_json::from_reader(io::stdin().lock())?
    };
    let Input { documents } = input;
    let output = documents
        .iter()
        .map(|document| {
            json!({
                "id": document.id,
                "native": projection(&document.native_pages),
                "current": projection(&document.pages),
            })
        })
        .collect::<Vec<_>>();
    serde_json::to_writer_pretty(io::stdout().lock(), &output)?;
    Ok(())
}
