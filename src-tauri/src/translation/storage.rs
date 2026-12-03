//! Saved translations share the Library's reader, search and asset writer.
use super::{
    source::TranslationSourceDocument,
    types::{TranslatedDocumentInfo, TranslationDeleteResponse, TranslationStartRequest},
};
use crate::document_uploads::{
    delete_derived_document, open_document_uploads_db, persist_derived_document, validate_upload_id,
};
use rusqlite::{params, OptionalExtension};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Runtime;

const TRANSLATION_SCHEMA_VERSION: &str = "4";

pub(super) fn list_translated_documents<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<Vec<TranslatedDocumentInfo>, String> {
    let db = open_translation_db(app)?;
    let mut stmt = db
        .prepare(
            "SELECT id, source_path, source_document_url, title, source_language, target_language, \
                    model_id, status, created_at_ms, updated_at_ms \
             FROM translated_documents ORDER BY updated_at_ms DESC",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(TranslatedDocumentInfo {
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

/// Commit variant provenance in the same transaction as its reader and search rows.
pub(super) fn persist_rendered<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: &TranslationStartRequest,
    source: &TranslationSourceDocument,
    job_id: &str,
    title: String,
    view_html: String,
    retained: usize,
) -> Result<TranslatedDocumentInfo, String> {
    let now = now_ms()?;
    let id = request.settings_id(&source.document_id);
    let document_url = format!("/uploads/{id}.html");
    let settings_json = serde_json::json!({
        "jobId": job_id, "qualityMode": request.quality_mode, "sourceFormat": source.format,
        "retainedOriginals": retained, "sourceFormatting": source.source_formatting,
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
            Ok(())
        },
    )?;
    if replaced {
        log::info!(
            "translation: replaced translated variant {id} for identical document and settings"
        );
    }

    Ok(TranslatedDocumentInfo {
        id,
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
