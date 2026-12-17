//! Saved translations share the Library's reader, search and asset writer.
use super::retry_plan;
use super::retry_plan::RetryScope;
use super::{
    source::TranslationSourceDocument,
    types::{TranslatedDocumentInfo, TranslationDeleteResponse, TranslationStartRequest},
};
use crate::document_uploads::{
    delete_derived_document, get_source_locked, open_document_uploads_db, persist_derived_document,
    validate_upload_id, with_document_reference_lock, UploadedDocumentSourceRequest,
};
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Runtime;

const TRANSLATION_SCHEMA_VERSION: &str = "4";
const RECOVERY_REVISION: u64 = 14;

pub(super) fn is_original_document<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
) -> Result<bool, String> {
    open_translation_db(app)?
        .query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM translated_documents WHERE source_path=?1)",
            [document_url],
            |row| row.get(0),
        )
        .map_err(db_err)
}

pub(super) fn require_original_document<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
) -> Result<(), String> {
    if !is_original_document(app, document_url)? {
        return Err("Translation does not support using a saved translation draft as its source. Choose the original document.".into());
    }
    Ok(())
}

/// Preflight avoids loading weights for a duplicate. The writer repeats the check inside its transaction.
pub(super) fn require_new_draft(db: &rusqlite::Connection, id: &str) -> Result<(), String> {
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM translated_documents WHERE id=?1)",
            [id],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    if exists {
        return Err(super::types::DRAFT_EXISTS.into());
    }
    Ok(())
}

pub(super) fn list_translated_documents<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<Vec<TranslatedDocumentInfo>, String> {
    let db = open_translation_db(app)?;
    refresh_recovery_counts(app, &db, None)?;
    query_saved_documents(&db, None)
}

/// Reader lookup stays read-only with respect to draft metadata, including in libraries with no drafts yet.
pub(super) fn saved_document_info<R: Runtime>(
    app: &tauri::AppHandle<R>,
    document_url: &str,
) -> Result<Option<TranslatedDocumentInfo>, String> {
    let db = open_document_uploads_db(app)?;
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='translated_documents')",
        [], |row| row.get(0),
    ).map_err(db_err)?;
    if !exists {
        return Ok(None);
    }
    Ok(query_saved_documents(&db, Some(document_url))?.pop())
}

fn query_saved_documents(
    db: &rusqlite::Connection,
    url: Option<&str>,
) -> Result<Vec<TranslatedDocumentInfo>, String> {
    let selection = "SELECT id, source_path, source_document_url, title, source_language, target_language,
                            model_id, status, created_at_ms, updated_at_ms, quality_mode, settings_json, source_document_id
                     FROM translated_documents";
    let filter = if url.is_some() {
        "WHERE id=?1 AND source_path=?2"
    } else {
        "ORDER BY updated_at_ms DESC"
    };
    let parameters = url
        .map(|url| crate::document_uploads::upload_id_from_url(url).map(|id| [id, url.to_owned()]))
        .transpose()?;
    let mut stmt = db
        .prepare(&format!("{selection} {filter}"))
        .map_err(db_err)?;
    let rows = stmt
        .query_map(
            rusqlite::params_from_iter(parameters.iter().flatten()),
            |row| {
                let settings: serde_json::Value =
                    serde_json::from_str(&row.get::<_, String>(11)?).unwrap_or_default();
                Ok(TranslatedDocumentInfo {
                    quality_mode: row.get(10)?,
                    translated_passages: settings["translatedPassages"]
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok()),
                    retained_originals: settings["retainedOriginals"].as_u64().unwrap_or(0)
                        as usize,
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
            },
        )
        .map_err(db_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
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

/// A detached draft can regain Retry after its canonical source returns. Verify
/// the current reader under the reference lock before restoring the foreign key.
fn reconnect_retry_sources<R: Runtime>(
    app: &tauri::AppHandle<R>,
    db: &rusqlite::Connection,
    draft_id: Option<&str>,
) -> Result<(), String> {
    let mut stmt = db.prepare(
        "SELECT DISTINCT u.id, u.url, u.format
         FROM uploaded_documents u JOIN translated_documents t ON t.source_document_url=u.url
         WHERE t.source_document_id IS NULL AND (?1 IS NULL OR t.id=?1)
           AND t.status='ready' AND t.engine_id='llama.cpp'
           AND u.url=('/uploads/' || u.id || '.html')
           AND json_type(CASE WHEN json_valid(t.settings_json) THEN t.settings_json END, '$.sourceReaderSha256')='text'
           AND NOT EXISTS(SELECT 1 FROM translated_documents WHERE id=u.id)",
    ).map_err(db_err)?;
    let sources = stmt
        .query_map([draft_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
        })
        .map_err(db_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_err)?;
    for (id, url, format) in sources {
        if !super::source::supports_translation(&format) {
            continue;
        }
        with_document_reference_lock(|| {
            let Ok(reader) = get_source_locked(
                app,
                UploadedDocumentSourceRequest { document_url: url.clone() },
                false,
            ) else {
                return Ok(());
            };
            let fingerprint = format!("{:x}", Sha256::digest(reader.html.as_bytes()));
            db.execute(
                "UPDATE translated_documents SET source_document_id=?1
                 WHERE source_document_id IS NULL AND source_document_url=?2
                   AND (?4 IS NULL OR id=?4) AND status='ready' AND engine_id='llama.cpp'
                   AND json_extract(CASE WHEN json_valid(settings_json) THEN settings_json END, '$.sourceReaderSha256')=?3
                   AND EXISTS(SELECT 1 FROM uploaded_documents WHERE id=?1 AND url=?2)
                   AND NOT EXISTS(SELECT 1 FROM translated_documents WHERE id=?1)",
                params![id, url, fingerprint, draft_id],
            ).map_err(db_err)?;
            Ok(())
        })?;
    }
    Ok(())
}

/// Re-evaluate old drafts when the recovery planner gains a capability.
fn refresh_recovery_counts<R: Runtime>(
    app: &tauri::AppHandle<R>,
    db: &rusqlite::Connection,
    draft_id: Option<&str>,
) -> Result<(), String> {
    reconnect_retry_sources(app, db, draft_id)?;
    let mut stmt = db
        .prepare(
            "SELECT id, source_path, settings_json, updated_at_ms, model_id, source_language, source_document_url FROM translated_documents
             WHERE (?1 IS NULL OR id=?1) AND status='ready' AND engine_id='llama.cpp'
             AND source_document_id IS NOT NULL AND json_valid(settings_json)
             AND coalesce(json_extract(settings_json,'$.recoveryRevision'),0) < ?2
             AND (coalesce(json_extract(settings_json,'$.recoveryRevision'),0) != 13
                  OR coalesce(json_extract(settings_json,'$.retryableOriginals'),0) > 0)
             AND json_type(settings_json,'$.sourceReaderSha256')='text'
             AND json_type(settings_json,'$.translatedPassages')='integer'
             AND json_extract(settings_json,'$.retainedOriginals') > 0",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map(params![draft_id, RECOVERY_REVISION], |row| {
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
        let Ok(saved) = super::source::load_reader_html(app, &url) else {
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
        let scope = if revision == Some(13) {
            match serde_json::from_value(settings["retryScope"].clone()) {
                Ok(scope) => scope,
                Err(_) => continue,
            }
        } else if revision == Some(12) && exhausted {
            RetryScope::TableCells
        } else if revision == Some(11) && exhausted {
            RetryScope::EdgeAnchors
        } else if revision == Some(10) && exhausted {
            RetryScope::MultipleNotes
        } else if matches!(revision, Some(9..=12)) {
            if exhausted {
                RetryScope::InteriorNote
            } else {
                match serde_json::from_value(settings["retryScope"].clone()) {
                    Ok(scope) => scope,
                    Err(_) => continue,
                }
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
        let Ok(source) = super::source::load_reader_html(app, &original_url) else {
            continue;
        };
        if settings["sourceReaderSha256"]
            != format!("{:x}", Sha256::digest(source.view_html.as_bytes()))
        {
            continue;
        }
        let original = super::html::parse_html_document(source.view_html);
        let Ok(plan) = retry_plan::plan(&original, &doc, &language, scope) else {
            continue;
        };
        let count = plan.len();
        db.execute(
            "UPDATE translated_documents SET settings_json=json_set(settings_json,
             '$.retryableOriginals',?1,'$.recoveryRevision',?6,'$.retryScope',json(?5))
             WHERE id=?2 AND settings_json=?3 AND updated_at_ms=?4",
            params![
                count,
                id,
                previous,
                updated,
                serde_json::to_string(&scope).map_err(|e| e.to_string())?,
                RECOVERY_REVISION
            ],
        )
        .map_err(db_err)?;
    }
    Ok(())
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
    let saved = super::source::load_reader_html(app, &url)?;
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
/// Publish a fresh variant or replace exactly the generation captured by an explicit Retry.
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
        let original = super::html::parse_html_document(&source.view_html);
        retry_plan::plan(&original, &doc, &request.source_language, scope)?.len()
    } else {
        0
    };
    let fingerprint = format!("{:x}", Sha256::digest(source.view_html.as_bytes()));
    let settings_json = serde_json::json!({
        "jobId": job_id, "qualityMode": request.quality_mode, "sourceFormat": source.format,
        "retainedOriginals": retained, "translatedPassages": translated,
        "sourceReaderSha256": fingerprint,
        "retryableOriginals": review_count, "retryScope": scope, "recoveryRevision": RECOVERY_REVISION, "sourceFormatting": source.source_formatting,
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
                require_new_draft(tx, &id)?;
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
#[path = "tests/transfer_recovery.rs"]
mod transfer_recovery_tests;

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
