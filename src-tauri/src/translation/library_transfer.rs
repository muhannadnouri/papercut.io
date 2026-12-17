//! Portable provenance for a saved English draft. Restore writes the reader, its
//! owned assets and the translation row as one derived-document generation.
use super::storage::open_translation_db;
use crate::document_uploads::{restore_derived_document, upload_id_from_url, ParsedDocumentAsset};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use tauri::Runtime;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DraftRecord {
    pub(crate) source_url: String,
    title: String,
    source_language: String,
    target_language: String,
    model_id: String,
    engine_id: String,
    quality_mode: String,
    settings: String,
    glossary_hash: Option<String>,
    created_at_ms: i64,
    updated_at_ms: i64,
}

impl DraftRecord {
    pub(crate) fn source_id(&self) -> Result<String, String> {
        let id = upload_id_from_url(&self.source_url)?;
        if self.source_url != format!("/uploads/{id}.html") {
            return Err("Invalid translated document source URL".into());
        }
        Ok(id)
    }

    pub(crate) fn validate(&self, draft_id: &str) -> Result<(), String> {
        let source = self.source_id()?;
        let settings: serde_json::Value = serde_json::from_str(&self.settings)
            .map_err(|_| "Invalid transferred translation settings")?;
        if source.eq_ignore_ascii_case(draft_id)
            || self.target_language != "en"
            || self.created_at_ms < 0
            || self.updated_at_ms < 0
            || !settings.is_object()
            || !self.valid_identity(&source, draft_id, &settings)
        {
            return Err("Invalid transferred translation metadata".into());
        }
        Ok(())
    }

    /// Draft IDs and original upload IDs occupy separate namespaces. Verify the
    /// saved settings against the writer's ID convention, including drafts from
    /// 32-bit devices. Older glossary records lack the words needed for a full replay.
    fn valid_identity(&self, source: &str, id: &str, settings: &serde_json::Value) -> bool {
        // Historical assisted drafts appended a randomly generated 32-hex review generation.
        let policy = settings["formattingPolicy"].as_str();
        let assisted = policy == Some("ctranslate2-sentences-review-v1");
        if id.len() != (if assisted { 48 } else { 16 })
            || !id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return false;
        }
        let repair = settings["repairMode"].as_str().unwrap_or("off");
        let matches = |suffix: &[&str]| {
            [4, 8].into_iter().any(|width| {
                let mut hash = super::hash::draft_identity_hasher(
                    source,
                    &self.source_language,
                    &self.target_language,
                    &self.model_id,
                    &self.quality_mode,
                    repair,
                    width,
                );
                for part in policy.into_iter().chain(suffix.iter().copied()) {
                    hash.write_with_length(part, width);
                }
                hash.finish_hex() == id[..16]
            })
        };
        if matches(&[]) {
            return true;
        }
        // Earlier releases stored a timestamp-derived job identity. Glossary jobs
        // also hashed the words themselves, which were never retained in the DB.
        let Some(job) = settings["jobId"].as_str() else {
            return false;
        };
        if !settings["sourceReaderSha256"].is_null() || !settings["sourceFormat"].is_string() {
            return false;
        }
        let glossary = self.glossary_hash.as_deref().is_some_and(|hash| {
            hash.len() == 16
                && hash
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        });
        if glossary && settings["glossaryEntries"].as_u64().is_some_and(|n| n > 0) {
            return true;
        }
        if assisted {
            return false;
        }
        let timestamp = self.created_at_ms.to_string();
        if matches(&[job, &timestamp]) {
            return true;
        }

        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        for part in [
            source,
            &self.source_language,
            &self.target_language,
            &self.model_id,
            &self.quality_mode,
        ]
        .into_iter()
        .chain(settings["repairMode"].as_str())
        .chain([job])
        {
            part.hash(&mut hash);
        }
        (self.created_at_ms as u128).hash(&mut hash);
        format!("{:016x}", hash.finish()) == id
    }

    pub(crate) fn restore<R: Runtime>(
        &self,
        app: &tauri::AppHandle<R>,
        id: &str,
        title: &str,
        html: String,
        assets: &[ParsedDocumentAsset],
        imported_at_ms: u64,
    ) -> Result<bool, String> {
        self.validate(id)?;
        let source_id = self.source_id()?;
        let mut db = open_translation_db(app)?;
        let url = format!("/uploads/{id}.html");
        restore_derived_document(
            app,
            &mut db,
            id,
            title,
            &html,
            assets,
            imported_at_ms,
            |db| {
                db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM translated_documents WHERE id=?1)",
                    [id],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())
            },
            |tx| {
                // A subset may omit the source. Retain its canonical URL so restoring
                // the original later can re-enable comparison and exact-file export.
                tx.execute("INSERT INTO translated_documents
                (id,source_document_id,source_document_url,title,source_language,target_language,model_id,
                 engine_id,quality_mode,settings_json,glossary_hash,status,source_path,created_at_ms,updated_at_ms)
                VALUES (?1,(SELECT id FROM uploaded_documents WHERE id=?2 AND url=?3),?3,?4,?5,?6,?7,?8,?9,?10,?11,'ready',?12,?13,?14)",
                params![id,source_id,self.source_url,self.title,self.source_language,self.target_language,self.model_id,
                        self.engine_id,self.quality_mode,self.settings,self.glossary_hash,url,self.created_at_ms,self.updated_at_ms])
                .map_err(|e| format!("Could not restore translation metadata: {e}"))?;
                Ok(())
            },
        )
    }
}

/// Look up only explicitly selected uploads. A draft may refer to a source outside
/// that selection, so callers must still check selection before including its bytes.
pub(crate) fn selected_drafts<R: Runtime>(
    app: &tauri::AppHandle<R>,
    ids: &HashSet<String>,
) -> Result<HashMap<String, DraftRecord>, String> {
    let db = open_translation_db(app)?;
    let mut drafts = HashMap::new();
    for id in ids {
        if let Some(record) = ready_draft(&db, id)? {
            drafts.insert(id.clone(), record);
        }
    }
    Ok(drafts)
}

/// Read provenance on the same upload connection used to capture the committed reader.
pub(crate) fn ready_draft(
    db: &rusqlite::Connection,
    id: &str,
) -> Result<Option<DraftRecord>, String> {
    db.prepare_cached(
        "SELECT source_document_url,title,source_language,target_language,model_id,engine_id,
                quality_mode,settings_json,glossary_hash,created_at_ms,updated_at_ms
         FROM translated_documents WHERE id=? AND status='ready'",
    )
    .and_then(|mut query| {
        query
            .query_row([id], |r| {
                Ok(DraftRecord {
                    source_url: r.get(0)?,
                    title: r.get(1)?,
                    source_language: r.get(2)?,
                    target_language: r.get(3)?,
                    model_id: r.get(4)?,
                    engine_id: r.get(5)?,
                    quality_mode: r.get(6)?,
                    settings: r.get(7)?,
                    glossary_hash: r.get(8)?,
                    created_at_ms: r.get(9)?,
                    updated_at_ms: r.get(10)?,
                })
            })
            .optional()
    })
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_draft_identity_accepts_both_word_sizes_and_excludes_imports_and_aliases() {
        let draft: DraftRecord = serde_json::from_value(serde_json::json!({
            "sourceUrl":"/uploads/abcd.html", "title":"English", "sourceLanguage":"fr",
            "targetLanguage":"en", "modelId":"model", "engineId":"llama.cpp", "qualityMode":"balanced",
            "settings":"{}", "createdAtMs":1, "updatedAtMs":1,
        })).unwrap();
        let request: super::super::types::TranslationStartRequest =
            serde_json::from_value(serde_json::json!({
                "documentUrl": draft.source_url,
                "sourceLanguage": draft.source_language,
                "targetLanguage": draft.target_language,
                "modelId": draft.model_id,
                "qualityMode": draft.quality_mode,
            }))
            .unwrap();
        let written_id = request.settings_id("abcd");
        assert_eq!(
            written_id,
            if usize::BITS == 32 {
                "5372378031763984"
            } else {
                "f8e92353e937f4d4"
            }
        );
        draft.validate(&written_id).unwrap();
        for id in ["5372378031763984", "f8e92353e937f4d4"] {
            draft.validate(id).unwrap();
        }
        for id in [
            "f8e92353e937f4d4".to_ascii_uppercase(),
            "f".repeat(16),
            "a".repeat(64),
        ] {
            assert!(draft.validate(&id).is_err());
        }
    }

    #[test]
    fn accepts_legacy_timestamp_and_assisted_draft_ids() {
        let mut draft: DraftRecord = serde_json::from_value(serde_json::json!({
            "sourceUrl":"/uploads/abcd.html", "title":"English", "sourceLanguage":"fr",
            "targetLanguage":"en", "modelId":"model", "engineId":"llama.cpp", "qualityMode":"balanced",
            "settings":r#"{"jobId":"job-1","sourceFormat":"html"}"#, "createdAtMs":1, "updatedAtMs":1,
        })).unwrap();
        for id in ["06aa7420429b1e0e", "ee5a6dca83d2695e"] {
            draft.validate(id).unwrap();
        }
        draft.created_at_ms = 2;
        assert!(draft.validate("ee5a6dca83d2695e").is_err());

        draft.settings =
            r#"{"repairMode":"experimental","formattingPolicy":"ctranslate2-sentences-review-v1"}"#
                .into();
        let assisted = "2c6b30c9d7628252";
        draft
            .validate(&format!("{assisted}{}", "a".repeat(32)))
            .unwrap();
        assert!(draft.validate(assisted).is_err());
    }
}
