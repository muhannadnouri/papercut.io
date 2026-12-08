//! Private translation progress shares the upload database so publishing the draft
//! and deleting its checkpoint can commit in the same transaction.
use crate::document_uploads::open_document_uploads_db;
use crate::translation::types::TranslationStartRequest;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use tauri::Runtime;

pub(crate) struct Checkpoint {
    db: Connection,
    id: i64,
    pub(super) resumed_total: usize,
}

pub(crate) struct Record {
    pub(crate) html: String,
    pub(crate) reason: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Summary {
    pub(crate) request: TranslationStartRequest,
    pub(crate) title: String,
    pub(crate) completed: usize,
    pub(crate) total: usize,
}

fn schema(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS translation_checkpoints (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             settings TEXT NOT NULL UNIQUE,
             active_job_id TEXT NOT NULL,
             document_url TEXT NOT NULL REFERENCES uploaded_documents(url) ON DELETE CASCADE,
             request TEXT NOT NULL,
             title TEXT NOT NULL,
             fingerprint TEXT NOT NULL,
             completed INTEGER NOT NULL DEFAULT 0,
             total INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE IF NOT EXISTS translation_checkpoint_blocks (
             checkpoint_id INTEGER NOT NULL REFERENCES translation_checkpoints(id) ON DELETE CASCADE,
             ordinal INTEGER NOT NULL,
             html TEXT NOT NULL,
             reason TEXT,
             PRIMARY KEY(checkpoint_id, ordinal)
         ) WITHOUT ROWID;",
    ).map_err(db_error)
}

fn settings(request: &TranslationStartRequest) -> String {
    // Serialize a tuple to keep an absent retry distinct from any supplied variant ID.
    serde_json::json!([
        request.settings_id(&request.document_url),
        request.retry_variant_id
    ])
    .to_string()
}

impl Checkpoint {
    pub(crate) fn open<R: Runtime>(
        app: &tauri::AppHandle<R>,
        request: &TranslationStartRequest,
        title: &str,
        fingerprint: &str,
        resume: bool,
    ) -> Result<Self, String> {
        Self::open_db(
            open_document_uploads_db(app)?,
            request,
            title,
            fingerprint,
            resume,
        )
    }

    pub(in crate::translation) fn open_db(
        mut db: Connection,
        request: &TranslationStartRequest,
        title: &str,
        fingerprint: &str,
        resume: bool,
    ) -> Result<Self, String> {
        let key = settings(request);
        let default_id = request.settings_id(&request.document_url);
        let active_id = request
            .job_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .unwrap_or(&default_id);
        let mut saved_request = request.clone();
        saved_request.job_id = None;
        saved_request.resume = false;
        let encoded = serde_json::to_string(&saved_request).map_err(|e| e.to_string())?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        schema(&tx)?;
        let (id, resumed_total) = if resume {
            tx.query_row(
                "UPDATE translation_checkpoints SET active_job_id=?4
                 WHERE settings=?1 AND request=?2 AND fingerprint=?3 RETURNING id,total",
                params![key, encoded, fingerprint, active_id], |row| Ok((row.get(0)?, row.get(1)?)),
            ).optional().map_err(db_error)?
             .ok_or("This translation checkpoint no longer matches its source, saved draft or settings.")?
        } else {
            tx.execute(
                "DELETE FROM translation_checkpoints WHERE settings=?1 AND completed=0",
                [&key],
            )
            .map_err(db_error)?;
            let inserted = tx.execute(
                "INSERT INTO translation_checkpoints (settings, document_url, request, title, fingerprint, active_job_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT(settings) DO NOTHING",
                params![key, request.document_url, encoded, title, fingerprint, active_id],
            ).map_err(db_error)?;
            if inserted == 0 {
                return Err(
                    "Resume or discard the interrupted translation before starting again.".into(),
                );
            }
            (tx.last_insert_rowid(), 0)
        };
        tx.commit().map_err(db_error)?;
        Ok(Self {
            db,
            id,
            resumed_total,
        })
    }

    /// A saved retry may append newly supported cells after all legacy ordinals.
    pub(super) fn extend_retry_total(&self, total: usize) -> Result<(), String> {
        let changed = self
            .db
            .execute(
                "UPDATE translation_checkpoints SET total=?1 WHERE id=?2 AND total=?3",
                params![total, self.id, self.resumed_total],
            )
            .map_err(db_error)?;
        if changed != 1 {
            return Err("Saved retry progress changed.".into());
        }
        Ok(())
    }

    pub(crate) fn get(&self, ordinal: usize) -> Result<Option<Record>, String> {
        self.db.query_row(
            "SELECT html, reason FROM translation_checkpoint_blocks WHERE checkpoint_id=?1 AND ordinal=?2",
            params![self.id, ordinal], |row| Ok(Record { html: row.get(0)?, reason: row.get(1)? }),
        ).optional().map_err(db_error)
    }

    pub(crate) fn put(
        &self,
        ordinal: usize,
        html: &str,
        reason: Option<&str>,
        total: usize,
    ) -> Result<(), String> {
        let tx = rusqlite::Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let updated = tx
            .execute(
                "UPDATE translation_checkpoints SET completed=completed+1, total=?1
             WHERE id=?2 AND completed=?3 AND ?3 < ?1 AND (total=0 OR total=?1)",
                params![total, self.id, ordinal],
            )
            .map_err(db_error)?;
        if updated != 1 {
            return Err("Translation checkpoint was removed or its passage order changed.".into());
        }
        tx.execute(
            "INSERT INTO translation_checkpoint_blocks(checkpoint_id, ordinal, html, reason)
                    VALUES (?1, ?2, ?3, ?4)",
            params![self.id, ordinal, html, reason],
        )
        .map_err(db_error)?;
        tx.commit().map_err(db_error)
    }

    pub(crate) fn finish(&self) -> Result<(), String> {
        self.db
            .execute("DELETE FROM translation_checkpoints WHERE id=?1", [self.id])
            .map_err(db_error)?;
        Ok(())
    }
}

pub(crate) fn list<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<Vec<Summary>, String> {
    summaries(&open_document_uploads_db(app)?)
}

fn summaries(db: &Connection) -> Result<Vec<Summary>, String> {
    schema(db)?;
    let mut stmt = db
        .prepare(
            "SELECT request, title, completed, total FROM translation_checkpoints
                               WHERE completed > 0 ORDER BY id DESC",
        )
        .map_err(db_error)?;
    let mut rows = stmt.query([]).map_err(db_error)?;
    let mut result = Vec::new();
    while let Some(row) = rows.next().map_err(db_error)? {
        let request: String = row.get(0).map_err(db_error)?;
        result.push(Summary {
            request: serde_json::from_str(&request)
                .map_err(|e| format!("Invalid translation checkpoint settings: {e}"))?,
            title: row.get(1).map_err(db_error)?,
            completed: row.get(2).map_err(db_error)?,
            total: row.get(3).map_err(db_error)?,
        });
    }
    Ok(result)
}

pub(crate) fn discard<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: &TranslationStartRequest,
) -> Result<(), String> {
    finish_in(&open_document_uploads_db(app)?, request)
}

fn checkpoint_table_exists(db: &Connection) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type='table' AND name='translation_checkpoints')",
        [], |row| row.get(0)
    ).map_err(db_error)
}

pub(crate) fn discard_active<R: Runtime>(
    app: &tauri::AppHandle<R>,
    job_id: &str,
) -> Result<(), String> {
    discard_active_in(&open_document_uploads_db(app)?, job_id)
}

fn discard_active_in(db: &Connection, job_id: &str) -> Result<(), String> {
    if checkpoint_table_exists(db)? {
        db.execute(
            "DELETE FROM translation_checkpoints WHERE active_job_id=?1",
            [job_id],
        )
        .map_err(db_error)?;
    }
    Ok(())
}

pub(crate) fn finish_in(db: &Connection, request: &TranslationStartRequest) -> Result<(), String> {
    if checkpoint_table_exists(db)? {
        db.execute(
            "DELETE FROM translation_checkpoints WHERE settings=?1",
            [settings(request)],
        )
        .map_err(db_error)?;
    }
    Ok(())
}

fn db_error(err: rusqlite::Error) -> String {
    format!("Translation checkpoint database error: {err}")
}

#[cfg(test)]
fn seed_source(db: &Connection, request: &TranslationStartRequest) -> rusqlite::Result<()> {
    db.execute_batch(
        "PRAGMA foreign_keys=ON; CREATE TABLE uploaded_documents(url TEXT PRIMARY KEY);",
    )?;
    db.execute(
        "INSERT INTO uploaded_documents(url) VALUES (?1)",
        [&request.document_url],
    )?;
    Ok(())
}

#[cfg(test)]
impl Checkpoint {
    pub(in crate::translation) fn memory(
        request: &TranslationStartRequest,
        title: &str,
        fingerprint: &str,
    ) -> Self {
        let db = Connection::open_in_memory().unwrap();
        seed_source(&db, request).unwrap();
        Self::open_db(db, request, title, fingerprint, false).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> TranslationStartRequest {
        serde_json::from_value(serde_json::json!({
            "documentUrl": "/uploads/abc.html", "sourceLanguage": "es", "targetLanguage": "en",
            "qualityMode": "balanced", "modelId": "hy-mt3-1.8b-q4-k-m"
        }))
        .unwrap()
    }

    #[test]
    fn a_new_connection_resumes_only_the_matching_source_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.db");
        let request = request();
        let db = Connection::open(&path).unwrap();
        seed_source(&db, &request).unwrap();
        let first = Checkpoint::open_db(db, &request, "Library", "first", false).unwrap();
        first.put(0, "<p><b>The library</b></p>", None, 3).unwrap();
        drop(first);
        let db = || Connection::open(&path).unwrap();
        let duplicate = Checkpoint::open_db(db(), &request, "Library", "first", false);
        assert_eq!(
            duplicate.err().as_deref(),
            Some("Resume or discard the interrupted translation before starting again.")
        );
        assert!(Checkpoint::open_db(db(), &request, "Library", "changed", true).is_err());
        let next = Checkpoint::open_db(db(), &request, "Library", "first", true).unwrap();
        assert_eq!(
            next.get(0).unwrap().unwrap().html,
            "<p><b>The library</b></p>"
        );
        assert!(next.get(1).unwrap().is_none());
        let summary = summaries(&db()).unwrap().pop().unwrap();
        assert_eq!(
            (summary.title.as_str(), summary.completed, summary.total),
            ("Library", 1, 3)
        );
        next.finish().unwrap();
        assert!(summaries(&db()).unwrap().is_empty());
    }
    #[test]
    fn publication_rollback_keeps_progress_and_source_deletion_clears_it() {
        let request = request();
        let checkpoint = Checkpoint::memory(&request, "Library", "input");
        checkpoint
            .put(0, "<p>Source</p>", Some("input-limit"), 2)
            .unwrap();
        assert!(checkpoint.put(0, "<p>Overwrite</p>", None, 2).is_err());
        assert!(checkpoint
            .put(1, "<p>Unexpected total</p>", None, 4)
            .is_err());
        let tx = checkpoint.db.unchecked_transaction().unwrap();
        finish_in(&tx, &request).unwrap();
        tx.rollback().unwrap();
        assert_eq!(
            checkpoint.get(0).unwrap().unwrap().reason.as_deref(),
            Some("input-limit")
        );
        assert_eq!(summaries(&checkpoint.db).unwrap()[0].completed, 1);
        checkpoint
            .db
            .execute(
                "DELETE FROM uploaded_documents WHERE url=?1",
                [&request.document_url],
            )
            .unwrap();
        assert!(summaries(&checkpoint.db).unwrap().is_empty());
        assert!(checkpoint.get(0).unwrap().is_none());
        assert!(checkpoint.put(1, "<p>Late</p>", None, 2).is_err());
    }
    #[test]
    fn late_cancel_from_an_interrupted_job_does_not_erase_the_resumed_checkpoint() {
        let mut request = request();
        request.job_id = Some("old".into());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.db");
        let db = || Connection::open(&path).unwrap();
        seed_source(&db(), &request).unwrap();
        let first = Checkpoint::open_db(db(), &request, "Book", "input", false).unwrap();
        first.put(0, "<p>One</p>", None, 2).unwrap();
        drop(first);
        request.job_id = Some("resumed".into());
        let next = Checkpoint::open_db(db(), &request, "Book", "input", true).unwrap();
        discard_active_in(&next.db, "old").unwrap();
        assert!(next.get(0).unwrap().is_some());
        discard_active_in(&next.db, "resumed").unwrap();
        assert!(summaries(&next.db).unwrap().is_empty());
        assert!(next.put(1, "<p>Late</p>", None, 2).is_err());
    }
}
