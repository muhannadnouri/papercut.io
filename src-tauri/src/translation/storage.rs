//! Saved translations share the Library's reader, search and asset writer.
use super::{
    source::TranslationSourceDocument,
    types::{TranslatedDocumentInfo, TranslationDeleteResponse, TranslationStartRequest},
};
use crate::document_uploads::{
    delete_derived_document, open_document_uploads_db, persist_derived_document, validate_upload_id,
};
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Runtime;

const TRANSLATION_SCHEMA_VERSION: &str = "4";

pub(super) fn require_original_document<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
) -> Result<(), String> {
    let db = open_translation_db(app)?;
    let is_draft: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM translated_documents t
             JOIN uploaded_documents u ON u.id = t.id WHERE u.url = ?1)",
            [document_url],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    if is_draft {
        return Err("Translation does not support using a saved translation draft as its source. Choose the original document.".into());
    }
    Ok(())
}

pub(super) fn list_translated_documents<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<Vec<TranslatedDocumentInfo>, String> {
    let db = open_translation_db(app)?;
    refresh_recovery_counts(app, &db, None)?;
    let mut stmt = db
        .prepare(
            "SELECT id, source_path, source_document_url, title, source_language, target_language, \
                    model_id, status, created_at_ms, updated_at_ms, quality_mode, settings_json, source_document_id \
             FROM translated_documents ORDER BY updated_at_ms DESC",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map([], |row| {
            let settings: serde_json::Value =
                serde_json::from_str(&row.get::<_, String>(11)?).unwrap_or_default();
            Ok(TranslatedDocumentInfo {
                quality_mode: row.get(10)?,
                translated_passages: settings["translatedPassages"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok()),
                retained_originals: settings["retainedOriginals"].as_u64().unwrap_or(0) as usize,
                retryable_originals: row
                    .get::<_, Option<String>>(12)?
                    .and_then(|_| settings["retryableOriginals"].as_u64())
                    .map(|count| count as usize),
                id: row.get(0)?,
                document_url: row.get(1)?,
                source_document_url: row.get(2)?,
                title: row.get(3)?,
                source_language: row.get(4)?,
                target_language: row.get(5)?,
                model_id: row.get(6)?,
                status: row.get(7)?,
                created_at_ms: row.get::<_, i64>(8)? as u128,
                updated_at_ms: row.get::<_, i64>(9)? as u128,
            })
        })
        .map_err(db_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::translation) enum RetryScope {
    All,
    Manual,
    TerminalNote,
    PlainTerminal,
    InteriorNote,
    MultipleNotes,
    EdgeAnchors,
    TableCells,
}

pub(crate) struct RetrySnapshot {
    pub(crate) html: String,
    pub(super) scope: RetryScope,
    title: String,
    pub(crate) translated: usize,
    pub(crate) retained: usize,
    settings: String,
    saved_at: i64,
    source_imported_at: i64,
}

pub(super) fn retryable_reason(reason: &str) -> bool {
    matches!(
        reason,
        "input-limit" | "output-limit" | "invalid-draft" | "reference-label" | "formatting"
    )
}

// Old releases recorded zero after automatic recovery. Re-evaluate those drafts
// once when the planner gains new capabilities, without reading model weights.
fn refresh_recovery_counts<R: Runtime>(
    app: &tauri::AppHandle<R>,
    db: &rusqlite::Connection,
    draft_id: Option<&str>,
) -> Result<(), String> {
    let mut stmt = db
        .prepare(
            "SELECT id, source_path, settings_json, updated_at_ms, model_id, source_language, source_document_url FROM translated_documents
             WHERE (?1 IS NULL OR id=?1) AND status='ready' AND engine_id='llama.cpp'
             AND source_document_id IS NOT NULL AND json_valid(settings_json)
             AND coalesce(json_extract(settings_json,'$.recoveryRevision'),0) < 13
             AND json_type(settings_json,'$.sourceReaderSha256')='text'
             AND json_type(settings_json,'$.translatedPassages')='integer'
             AND json_extract(settings_json,'$.retainedOriginals') > 0",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map([draft_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        })
        .map_err(db_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_err)?;
    for (id, url, previous, updated, model, language, original_url) in rows {
        let Ok(saved) = super::source::load_paragraph_preview_source(app, &url) else {
            continue;
        };
        let doc = super::html::parse_html_document(saved.view_html);
        let settings: serde_json::Value =
            serde_json::from_str(&previous).map_err(|e| e.to_string())?;
        let exhausted = settings["retryableOriginals"].as_u64() == Some(0);
        let revision = settings["recoveryRevision"].as_u64();
        let plain = revision == Some(8) && exhausted;
        let terminal_only = revision == Some(7) && exhausted
            || revision == Some(8) && settings["terminalNoteOnly"].as_u64() == Some(1);
        let scope = if revision == Some(12) && exhausted {
            RetryScope::TableCells
        } else if revision == Some(11) && exhausted {
            RetryScope::EdgeAnchors
        } else if revision == Some(10) && exhausted {
            RetryScope::MultipleNotes
        } else if matches!(revision, Some(9..=12)) {
            if exhausted {
                RetryScope::InteriorNote
            } else {
                serde_json::from_value(settings["retryScope"].clone()).map_err(|e| e.to_string())?
            }
        } else if plain {
            RetryScope::PlainTerminal
        } else if terminal_only {
            RetryScope::TerminalNote
        } else if revision == Some(8) && settings["manualReviewOnly"].as_u64() == Some(1)
            || revision == Some(7) && settings["sizeReviewOnly"].as_u64() == Some(1)
            || revision == Some(6) && exhausted
        {
            RetryScope::Manual
        } else {
            RetryScope::All
        };
        // Other models can retry intact edge anchors, but cannot offer Q4 review candidates.
        let scope = if model != super::models::catalog::HY_MT3_ID
            && !matches!(scope, RetryScope::All | RetryScope::TableCells)
        {
            RetryScope::EdgeAnchors
        } else {
            scope
        };
        let count = if scope == RetryScope::All {
            retryable_originals(&doc).count()
        } else {
            review_candidate_count(&doc, &language, scope)
        };
        let cells = if doc
            .select_first("td span[data-papercut-retention-reason='unsupported-source']")
            .is_ok()
        {
            let Ok(source) = super::source::load_reader_snapshot(app, &original_url) else {
                continue;
            };
            if settings["sourceReaderSha256"]
                != format!("{:x}", Sha256::digest(source.view_html.as_bytes()))
            {
                continue;
            }
            super::table_cells::candidates(
                &super::html::parse_html_document(source.view_html),
                &doc,
                &language,
            )
            .len()
        } else {
            0
        };
        db.execute(
            "UPDATE translated_documents SET settings_json=json_set(settings_json,
             '$.retryableOriginals',?1,'$.recoveryRevision',13,'$.retryScope',json(?5))
             WHERE id=?2 AND settings_json=?3 AND updated_at_ms=?4",
            params![
                count + cells,
                id,
                previous,
                updated,
                serde_json::to_string(&scope).map_err(|e| e.to_string())?
            ],
        )
        .map_err(db_err)?;
    }
    Ok(())
}

fn review_candidate_count(doc: &kuchikiki::NodeRef, language: &str, scope: RetryScope) -> usize {
    let notes = super::passage_markup::Footnotes::from_reader(doc);
    retryable_originals(doc)
        .filter(|el| review_candidate(&notes, el, language, scope))
        .count()
}

pub(super) fn review_candidate(
    notes: &super::passage_markup::Footnotes,
    el: &kuchikiki::NodeRef,
    language: &str,
    scope: RetryScope,
) -> bool {
    if scope == RetryScope::TableCells {
        return false;
    }
    match el
        .as_element()
        .unwrap()
        .attributes
        .borrow()
        .get("data-papercut-retention-reason")
    {
        // retryable_originals has already verified that these destinations survive.
        Some("protected-destination") => true,
        Some("unsupported-source") => false,
        _ => {
            scope != RetryScope::EdgeAnchors
                && super::passage_markup::recovery::saved_review_candidate(
                    notes, el, language, scope,
                )
        }
    }
}

pub(super) fn retryable_originals(
    document: &kuchikiki::NodeRef,
) -> impl Iterator<Item = kuchikiki::NodeRef> + '_ {
    let notes = super::passage_markup::Footnotes::from_reader(document);
    document
        .select("[data-papercut-translation-review='original']")
        .expect("static selector")
        .filter(move |el| {
            el.attributes
                .borrow()
                .get("data-papercut-retention-reason")
                .is_some_and(|reason| {
                    retryable_reason(reason)
                        || (reason == "protected-destination"
                            && el.name.local.as_ref() == "p"
                            && el.as_node().select_first("a[id]:not([href])").is_ok()
                            && super::passage_markup::recovery::supported_saved_inline(
                                el.as_node(),
                                &notes,
                            ))
                        || (reason == "unsupported-source"
                            && el
                                .as_node()
                                .select_first("s, u a, a[role=doc-backlink]")
                                .is_ok()
                            && super::passage_markup::recovery::supported_saved_inline(
                                el.as_node(),
                                &notes,
                            ))
                })
        })
        .map(|el| el.as_node().clone())
}

pub(super) fn load_retry<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: &TranslationStartRequest,
    source: &TranslationSourceDocument,
) -> Result<Option<RetrySnapshot>, String> {
    let Some(id) = &request.retry_variant_id else {
        return Ok(None);
    };
    let stale = "Cannot retry because the saved translation or its original reader has changed.";
    if id != &request.settings_id(&source.document_id) {
        return Err(stale.into());
    }
    let db = open_translation_db(app)?;
    refresh_recovery_counts(app, &db, Some(id))?;
    let url = format!("/uploads/{id}.html");
    let (settings, saved_at, source_imported_at): (String, i64, i64) = db
        .query_row(
            "SELECT settings_json, updated_at_ms,
         (SELECT imported_at_ms FROM uploaded_documents WHERE id=source_document_id)
         FROM translated_documents WHERE id=?1 AND source_document_id=?2
         AND source_document_url=?3 AND source_language=?4 AND target_language=?5 AND model_id=?6
         AND quality_mode=?7 AND source_path=?8 AND status='ready' AND engine_id='llama.cpp'",
            params![
                id,
                source.document_id,
                request.document_url,
                request.source_language,
                request.target_language,
                request.model_id,
                request.quality_mode,
                url
            ],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(db_err)?
        .ok_or(stale)?;
    let metadata: serde_json::Value = serde_json::from_str(&settings).map_err(|_| stale)?;
    if metadata["sourceReaderSha256"]
        != format!("{:x}", Sha256::digest(source.view_html.as_bytes()))
        || metadata["retryableOriginals"].as_u64().unwrap_or(0) == 0
    {
        return Err(stale.into());
    }
    let saved = super::source::load_paragraph_preview_source(app, &url)?;
    Ok(Some(RetrySnapshot {
        html: saved.view_html,
        scope: serde_json::from_value(metadata["retryScope"].clone()).map_err(|_| stale)?,
        title: saved.title,
        translated: metadata["translatedPassages"].as_u64().ok_or(stale)? as usize,
        retained: metadata["retainedOriginals"].as_u64().ok_or(stale)? as usize,
        settings,
        saved_at,
        source_imported_at,
    }))
}

/// Caller holds an immediate write transaction, so validation also covers the following update.
fn check_retry_snapshot(
    db: &rusqlite::Connection,
    id: &str,
    source: &TranslationSourceDocument,
    previous: &RetrySnapshot,
) -> Result<(), String> {
    let same: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM translated_documents WHERE id=?1 AND settings_json=?2
            AND source_document_id=?3 AND updated_at_ms=?4 AND EXISTS(
                SELECT 1 FROM uploaded_documents WHERE id=?3 AND imported_at_ms=?5))",
            params![
                id,
                previous.settings,
                source.document_id,
                previous.saved_at,
                previous.source_imported_at
            ],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    if !same {
        return Err("The saved translation changed during the retry.".into());
    }
    Ok(())
}

/// Record an exhausted retry without promoting reader files or regenerating index rows.
pub(super) fn finish_unchanged<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: &TranslationStartRequest,
    source: &TranslationSourceDocument,
    previous: &RetrySnapshot,
) -> Result<(), String> {
    let mut db = open_document_uploads_db(app)?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(db_err)?;
    let id = request.settings_id(&source.document_id);
    check_retry_snapshot(&tx, &id, source, previous)?;
    tx.execute(
        "UPDATE translated_documents SET settings_json=json_set(settings_json, '$.retryableOriginals', 0)
         WHERE id=?1",
        [id],
    ).map_err(db_err)?;
    super::runtime::checkpoint::finish_in(&tx, request)?;
    tx.commit().map_err(db_err)
}

/// Commit variant provenance in the same transaction as its reader and search rows.
#[allow(clippy::too_many_arguments)]
pub(super) fn persist_rendered<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: &TranslationStartRequest,
    source: &TranslationSourceDocument,
    job_id: &str,
    title: String,
    view_html: String,
    translated: usize,
    retained: usize,
    retry: Option<&RetrySnapshot>,
) -> Result<TranslatedDocumentInfo, String> {
    let now = now_ms()?;
    let title = retry
        .map(|previous| previous.title.clone())
        .unwrap_or(title);
    let id = request.settings_id(&source.document_id);
    let document_url = format!("/uploads/{id}.html");
    // Automatic recovery stops at 190. Only an explicit retry may offer the wider plan.
    let scope = if request.model_id == super::models::catalog::HY_MT3_ID {
        RetryScope::Manual
    } else {
        RetryScope::EdgeAnchors
    };
    let review_count = if retry.is_none() && retained > 0 {
        let doc = super::html::parse_html_document(&view_html);
        let cells = if doc.select_first("td").is_ok() {
            super::table_cells::candidates(
                &super::html::parse_html_document(&source.view_html),
                &doc,
                &request.source_language,
            )
            .len()
        } else {
            0
        };
        review_candidate_count(&doc, &request.source_language, scope) + cells
    } else {
        0
    };
    let fingerprint = format!("{:x}", Sha256::digest(source.view_html.as_bytes()));
    let settings_json = serde_json::json!({
        "jobId": job_id, "qualityMode": request.quality_mode, "sourceFormat": source.format,
        "retainedOriginals": retained, "translatedPassages": translated,
        "sourceReaderSha256": fingerprint,
        "retryableOriginals": review_count, "retryScope": scope, "recoveryRevision": 13, "sourceFormatting": source.source_formatting,
    })
    .to_string();
    let mut db = open_translation_db(app)?;
    let replaced = persist_derived_document(
        app,
        &mut db,
        &id,
        &document_url,
        &title,
        "html",
        view_html,
        &source.assets,
        now,
        |tx| {
            if let Some(previous) = retry {
                check_retry_snapshot(tx, &id, source, previous)?;
            } else {
                // Compare under the writer lock. An error rolls back both the index and reader files.
                let regresses: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM translated_documents WHERE id=?1 AND status='ready'
                     AND json_valid(settings_json)
                     AND json_extract(settings_json, '$.sourceReaderSha256')=?2
                     AND json_type(settings_json, '$.translatedPassages')='integer'
                     AND json_extract(settings_json, '$.translatedPassages')>?3)",
                    params![id, fingerprint, translated], |row| row.get(0),
                ).map_err(db_err)?;
                if regresses {
                    return Err(super::types::LOWER_COVERAGE.into());
                }
            }
            tx.execute(
                "INSERT INTO translated_documents
                  (id, source_document_id, source_document_url, title, source_language, target_language,
                   model_id, engine_id, quality_mode, settings_json, status, source_path,
                   created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'llama.cpp', ?8, ?9, 'ready', ?10, ?11, ?11)
                 ON CONFLICT(id) DO UPDATE SET
                   source_document_id = excluded.source_document_id,
                   source_document_url = excluded.source_document_url, title = excluded.title,
                   source_language = excluded.source_language, target_language = excluded.target_language,
                   model_id = excluded.model_id, engine_id = excluded.engine_id,
                   quality_mode = excluded.quality_mode, settings_json = excluded.settings_json,
                   status = excluded.status, source_path = excluded.source_path,
                   updated_at_ms = excluded.updated_at_ms",
                params![id, source.document_id, source.document_url, title, request.source_language,
                    request.target_language, request.model_id, request.quality_mode, settings_json,
                    document_url, now as i64],
            ).map_err(db_err)?;
            super::runtime::checkpoint::finish_in(tx, request)
        },
    )?;
    if replaced {
        log::info!(
            "translation: replaced translated variant {id} for identical document and settings"
        );
    }

    Ok(TranslatedDocumentInfo {
        id,
        quality_mode: request.quality_mode.clone(),
        translated_passages: Some(translated),
        retained_originals: retained,
        retryable_originals: Some(review_count),
        document_url,
        source_document_url: source.document_url.clone(),
        title,
        source_language: request.source_language.clone(),
        target_language: request.target_language.clone(),
        model_id: request.model_id.clone(),
        status: "ready".into(),
        created_at_ms: now,
        updated_at_ms: now,
    })
}

/// Delete one translated variant without touching the original source document.
///
/// Translation variants are derived artifacts: deleting one should behave like
/// deleting saved audiobook audio, not like deleting the imported HTML/EPUB.
/// The row deletion and directory deletion are deliberately scoped to the
/// translation id. A source upload can outlive all variants, and a missing row
/// is treated as an idempotent no-op so UI cleanup can retry safely.
pub(super) fn delete_translated_document<R: Runtime>(
    app: &tauri::AppHandle<R>,
    id: &str,
) -> Result<TranslationDeleteResponse, String> {
    validate_upload_id(id)?;
    // Bootstrap the translation schema before the shared derived-document
    // helper opens its own connection and transaction.
    drop(open_translation_db(app)?);
    let bytes_freed = delete_derived_document(app, id, |tx| {
        tx.execute("DELETE FROM translated_documents WHERE id = ?1", [id])
            .map(|rows| rows > 0)
            .map_err(db_err)
    })?;

    Ok(TranslationDeleteResponse {
        id: id.into(),
        deleted: bytes_freed.is_some(),
        bytes_freed: bytes_freed.unwrap_or(0),
        message: if bytes_freed.is_some() {
            "Deleted translated document variant".into()
        } else {
            "Translated document variant was not found".into()
        },
    })
}

pub(super) fn open_translation_db<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<rusqlite::Connection, String> {
    let db = open_document_uploads_db(app)?;
    ensure_translation_schema(&db)?;
    Ok(db)
}

/// Migrate translation metadata in the upload database so saving a variant can commit
/// provenance and reader index changes in one transaction.
pub(super) fn ensure_translation_schema(db: &rusqlite::Connection) -> Result<(), String> {
    db.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(db_err)?;
    // Check and advance together; a newer schema must reject instead of being silently downgraded.
    let tx = rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)
        .map_err(db_err)?;
    let version: Option<String> = tx
        .query_row(
            "SELECT value FROM upload_schema_metadata WHERE key = 'translation_schema_version'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(db_err)?;
    if !matches!(
        version.as_deref(),
        None | Some("1") | Some("2") | Some("3") | Some("4")
    ) {
        return Err("Unsupported translation schema version; a newer app may be required".into());
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS translated_documents (
           id TEXT PRIMARY KEY,
           source_document_id TEXT,
           source_document_url TEXT NOT NULL,
           title TEXT NOT NULL,
           source_language TEXT NOT NULL,
           target_language TEXT NOT NULL,
           model_id TEXT NOT NULL,
           engine_id TEXT NOT NULL,
           quality_mode TEXT NOT NULL,
           settings_json TEXT NOT NULL,
           glossary_hash TEXT,
           status TEXT NOT NULL,
           source_path TEXT NOT NULL,
           created_at_ms INTEGER NOT NULL,
           updated_at_ms INTEGER NOT NULL,
           FOREIGN KEY(source_document_id) REFERENCES uploaded_documents(id) ON DELETE SET NULL
         );
         CREATE INDEX IF NOT EXISTS translated_documents_source_idx
           ON translated_documents(source_document_id, target_language, updated_at_ms);
         CREATE INDEX IF NOT EXISTS translated_documents_status_idx
           ON translated_documents(status, updated_at_ms);",
    )
    .map_err(db_err)?;
    tx.execute(
        "INSERT INTO upload_schema_metadata(key, value) VALUES ('translation_schema_version', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [TRANSLATION_SCHEMA_VERSION],
    )
    .map_err(db_err)?;
    tx.commit().map_err(db_err)
}

fn now_ms() -> Result<u128, String> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| format!("System clock error: {err}"))?
        .as_millis())
}

fn db_err(err: rusqlite::Error) -> String {
    format!("Translation database error: {err}")
}

#[cfg(test)]
mod tests {
    use super::ensure_translation_schema;
    use rusqlite::Connection;

    #[test]
    fn schema_bootstrap_is_idempotent() {
        let db = Connection::open_in_memory().expect("db");
        db.execute_batch(
            "CREATE TABLE upload_schema_metadata (
               key TEXT PRIMARY KEY,
               value TEXT NOT NULL
             );
             CREATE TABLE uploaded_documents (
               id TEXT PRIMARY KEY,
               url TEXT NOT NULL UNIQUE,
               title TEXT NOT NULL,
               format TEXT NOT NULL,
               imported_at_ms INTEGER NOT NULL,
               bytes INTEGER NOT NULL,
               sections INTEGER NOT NULL
             );",
        )
        .expect("base schema");

        ensure_translation_schema(&db).expect("first bootstrap");
        ensure_translation_schema(&db).expect("second bootstrap");

        let version: String = db
            .query_row(
                "SELECT value FROM upload_schema_metadata WHERE key = 'translation_schema_version'",
                [],
                |row| row.get(0),
            )
            .expect("version");
        assert_eq!(version, "4");
    }

    #[test]
    fn schema_v1_migration_preserves_legacy_variant_and_audio_rows() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE upload_schema_metadata(key TEXT PRIMARY KEY,value TEXT NOT NULL);
             CREATE TABLE uploaded_documents(id TEXT PRIMARY KEY);
             CREATE TABLE audio(id TEXT PRIMARY KEY,document_url TEXT NOT NULL,payload BLOB NOT NULL);
             INSERT INTO audio VALUES('old-audio','/uploads/a1b2.html',x'010203');",
        ).unwrap();
        ensure_translation_schema(&db).unwrap();
        db.execute_batch(
            "UPDATE upload_schema_metadata SET value='1' WHERE key='translation_schema_version';
             INSERT INTO translated_documents(id,source_document_url,title,source_language,target_language,
               model_id,engine_id,quality_mode,settings_json,status,source_path,created_at_ms,updated_at_ms)
             VALUES('a1b2','/uploads/source1.html','Legacy','fr','en','old-model','old-engine','balanced',
               '{}','ready','/uploads/a1b2.html',1,2);",
        ).unwrap();
        ensure_translation_schema(&db).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT title,source_path,created_at_ms,updated_at_ms FROM translated_documents",
                [],
                |r| Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?
                ))
            )
            .unwrap(),
            ("Legacy".into(), "/uploads/a1b2.html".into(), 1, 2)
        );
        assert_eq!(
            db.query_row("SELECT payload FROM audio", [], |r| r.get::<_, Vec<u8>>(0))
                .unwrap(),
            vec![1, 2, 3]
        );
    }

    #[test]
    fn upgrading_preserves_historical_drafts_without_opening_them() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE upload_schema_metadata(key TEXT PRIMARY KEY,value TEXT NOT NULL);
            CREATE TABLE uploaded_documents(id TEXT PRIMARY KEY);
            INSERT INTO upload_schema_metadata VALUES ('translation_schema_version','3');
            CREATE TABLE translation_review(variant_id TEXT PRIMARY KEY,document_json TEXT NOT NULL);
            INSERT INTO translation_review VALUES ('old-variant','saved draft');").unwrap();
        ensure_translation_schema(&db).unwrap();
        let draft: String = db
            .query_row(
                "SELECT document_json FROM translation_review WHERE variant_id='old-variant'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(draft, "saved draft");
    }

    #[test]
    fn future_or_invalid_schema_version_is_never_downgraded_or_partially_bootstrapped() {
        for version in ["5", "broken", "0"] {
            let db = Connection::open_in_memory().unwrap();
            db.execute_batch("CREATE TABLE upload_schema_metadata(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE uploaded_documents(id TEXT PRIMARY KEY);").unwrap();
            db.execute(
                "INSERT INTO upload_schema_metadata VALUES('translation_schema_version',?1)",
                [version],
            )
            .unwrap();
            assert!(ensure_translation_schema(&db).is_err());
            assert_eq!(
                db.query_row("SELECT value FROM upload_schema_metadata", [], |r| r
                    .get::<_, String>(0))
                    .unwrap(),
                version
            );
            assert_eq!(db.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('translated_documents','translation_review')", [], |r| r.get::<_,i64>(0)).unwrap(), 0);
        }
    }

    #[test]
    fn failed_migration_rolls_back_table_creation_and_keeps_the_prior_version() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE upload_schema_metadata(key TEXT PRIMARY KEY,value TEXT NOT NULL);
             CREATE TABLE uploaded_documents(id TEXT PRIMARY KEY);
             INSERT INTO upload_schema_metadata VALUES('translation_schema_version','1');
             CREATE TRIGGER reject_version BEFORE UPDATE ON upload_schema_metadata
               BEGIN SELECT RAISE(ABORT,'migration failure'); END;",
        )
        .unwrap();
        assert!(ensure_translation_schema(&db).is_err());
        assert_eq!(
            db.query_row("SELECT value FROM upload_schema_metadata", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "1"
        );
        assert_eq!(db.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('translated_documents','translation_review')", [], |r| r.get::<_,i64>(0)).unwrap(), 0);
    }
}
