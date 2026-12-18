//! SQLite persistence for uploaded documents.
//!
//! Owns the schema, the connection bootstrap, the index write path, listing,
//! and row deletion. Search-time reads live in [`super::search`]; this module
//! keeps everything that defines or mutates the database layout.

use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use tauri::Runtime;

use super::parsed::ParsedDocument;
use super::search_form;
use super::spelling;
use super::storage::{upload_id_from_url, uploads_root, validate_upload_id, StoredSourceKind};
use super::types::UploadedDocument;

const MAX_TITLE_CHARS: usize = 512;

/// Apply the one title boundary shared by document creation and later edits.
/// Returning an owned trimmed value prevents callers from persisting whitespace
/// that the title editor would remove on its first save.
pub(crate) fn normalize_document_title(title: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Document title cannot be empty".into());
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(format!(
            "Document title cannot exceed {MAX_TITLE_CHARS} characters"
        ));
    }
    Ok(title.to_owned())
}

/// List all stored uploads as DTOs, newest import first.
pub(crate) fn list_uploads<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<Vec<UploadedDocument>, String> {
    let db = open_db(app)?;
    let mut stmt = db
        .prepare(
            "SELECT id, url, title, original_file_name, format, source_kind, imported_at_ms, bytes, sections, cover_media_type, text_status, source_formatting \
             FROM uploaded_documents ORDER BY imported_at_ms DESC",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map([], uploaded_document_from_row)
        .map_err(db_err)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
}

/// Look up an existing upload by its stable source-derived id.
pub(crate) fn find_upload_by_id(
    db: &Connection,
    id: &str,
) -> Result<Option<UploadedDocument>, String> {
    db.query_row(
        "SELECT id, url, title, original_file_name, format, source_kind, imported_at_ms, bytes, sections, cover_media_type, text_status, source_formatting \
         FROM uploaded_documents WHERE id = ?1",
        [id],
        uploaded_document_from_row,
    )
    .optional()
    .map_err(db_err)
}

fn uploaded_document_from_row(row: &Row<'_>) -> rusqlite::Result<UploadedDocument> {
    Ok(UploadedDocument {
        source_formatting: row
            .get::<_, Option<String>>(11)?
            .map(|value| {
                serde_json::from_str(&value).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        11,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })
            })
            .transpose()?,
        import_image_warnings: Default::default(),
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        original_file_name: row.get(3)?,
        format: row.get(4)?,
        source_kind: row.get(5)?,
        imported_at_ms: row.get::<_, i64>(6)? as u128,
        bytes: row.get::<_, i64>(7)? as u64,
        sections: row.get::<_, i64>(8)? as usize,
        cover_media_type: row.get(9)?,
        text_status: row.get(10)?,
    })
}

/// Preserve exact legacy IDs; never let a case alias fall through to unowned-file cleanup.
pub(super) fn validate_upload_deletion_id(db: &Connection, id: &str) -> Result<(), String> {
    validate_upload_id(id)?;
    let has_case_alias: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM uploaded_documents
         WHERE id = ?1 COLLATE NOCASE AND id != ?1 COLLATE BINARY)",
            [id],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    if has_case_alias {
        return Err("Uploaded document id has a conflicting stored letter case".into());
    }
    Ok(())
}

/// Open (creating if needed) the search database and ensure the schema exists.
///
/// Idempotent: creates the storage dir, the metadata and section tables, and the
/// FTS5 virtual table on every call so callers never depend on prior setup.
pub(crate) fn open_db<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<Connection, String> {
    open_db_in(&uploads_root(app)?)
}

/// Use the same schema/migrations for app storage and isolated evaluation data.
pub(super) fn open_db_in(root: &std::path::Path) -> Result<Connection, String> {
    std::fs::create_dir_all(root)
        .map_err(|err| format!("Failed to create upload storage {}: {err}", root.display()))?;
    let mut db = Connection::open(root.join("search.sqlite3")).map_err(db_err)?;
    db.busy_timeout(Duration::from_secs(5)).map_err(db_err)?;
    db.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;",
    )
    .map_err(db_err)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_err)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS upload_schema_metadata (
           key TEXT PRIMARY KEY,
           value TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS uploaded_documents (
           id TEXT PRIMARY KEY,
           url TEXT NOT NULL UNIQUE,
           title TEXT NOT NULL,
           original_file_name TEXT,
           format TEXT NOT NULL,
           source_kind TEXT NOT NULL DEFAULT 'html',
           imported_at_ms INTEGER NOT NULL,
           bytes INTEGER NOT NULL,
           sections INTEGER NOT NULL,
           cover_media_type TEXT,
           text_status TEXT NOT NULL DEFAULT 'ready',
           source_formatting TEXT
         );
         CREATE TABLE IF NOT EXISTS uploaded_sections (
           id INTEGER PRIMARY KEY AUTOINCREMENT,
           document_id TEXT NOT NULL,
           ordinal INTEGER NOT NULL,
           page_index INTEGER,
           heading TEXT,
           text TEXT NOT NULL,
           body_ranges TEXT,
           FOREIGN KEY(document_id) REFERENCES uploaded_documents(id) ON DELETE CASCADE
         );
         CREATE TABLE IF NOT EXISTS uploaded_pdf_reading_layout (
           document_id TEXT NOT NULL,
           page_index INTEGER NOT NULL,
           layout TEXT NOT NULL,
           PRIMARY KEY(document_id, page_index),
           FOREIGN KEY(document_id) REFERENCES uploaded_documents(id) ON DELETE CASCADE
         );
         CREATE VIRTUAL TABLE IF NOT EXISTS uploaded_document_fts USING fts5(
           document_id UNINDEXED,
           section_id UNINDEXED,
           title,
           heading,
           text,
           tokenize = 'porter unicode61 remove_diacritics 1'
         );
         CREATE VIRTUAL TABLE IF NOT EXISTS uploaded_document_search_fts USING fts5(
           document_id UNINDEXED,
           section_id UNINDEXED,
           title,
           heading,
           text,
           tokenize = 'porter unicode61 remove_diacritics 1'
         );
         CREATE TABLE IF NOT EXISTS uploaded_spelling_terms (
           document_id TEXT NOT NULL,
           term TEXT NOT NULL,
           source INTEGER NOT NULL,
           PRIMARY KEY(document_id, term, source),
           FOREIGN KEY(document_id) REFERENCES uploaded_documents(id) ON DELETE CASCADE
         );
         CREATE INDEX IF NOT EXISTS uploaded_spelling_candidates_idx
           ON uploaded_spelling_terms(substr(term, 1, 2), length(term), term);
         CREATE INDEX IF NOT EXISTS uploaded_spelling_exact_idx
           ON uploaded_spelling_terms(term, document_id);
         CREATE TABLE IF NOT EXISTS uploaded_spelling_indexed (
           document_id TEXT PRIMARY KEY,
           FOREIGN KEY(document_id) REFERENCES uploaded_documents(id) ON DELETE CASCADE
         );
         CREATE TABLE IF NOT EXISTS uploaded_folders (
           id TEXT PRIMARY KEY,
           parent_id TEXT,
           name TEXT NOT NULL,
           depth INTEGER NOT NULL,
           sort_order INTEGER NOT NULL,
           created_at_ms INTEGER NOT NULL,
           updated_at_ms INTEGER NOT NULL,
           FOREIGN KEY(parent_id) REFERENCES uploaded_folders(id) ON DELETE CASCADE,
           CHECK(depth >= 0 AND depth <= 4),
           CHECK(length(trim(name)) > 0)
         );
         CREATE INDEX IF NOT EXISTS uploaded_folders_parent_order_idx
           ON uploaded_folders(parent_id, sort_order, name);
         CREATE TABLE IF NOT EXISTS uploaded_document_locations (
           document_id TEXT PRIMARY KEY,
           folder_id TEXT,
           sort_order INTEGER NOT NULL,
           FOREIGN KEY(document_id) REFERENCES uploaded_documents(id) ON DELETE CASCADE,
           FOREIGN KEY(folder_id) REFERENCES uploaded_folders(id) ON DELETE SET NULL
         );
         CREATE INDEX IF NOT EXISTS uploaded_document_locations_folder_order_idx
           ON uploaded_document_locations(folder_id, sort_order);
         INSERT OR IGNORE INTO uploaded_document_locations (document_id, folder_id, sort_order)
           SELECT id, NULL, -imported_at_ms FROM uploaded_documents;",
    )
    .map_err(db_err)?;
    let previous_schema_version = tx
        .query_row(
            "SELECT value FROM upload_schema_metadata WHERE key = 'schema_version'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(db_err)?
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    if previous_schema_version >= 7 {
        let version: String = tx
            .query_row(
                "SELECT value FROM upload_schema_metadata WHERE key = 'search_form_version'",
                [],
                |row| row.get(0),
            )
            .map_err(db_err)?;
        if version != search_form::VERSION {
            return Err(format!(
                "Unsupported uploaded search-form version: {version}"
            ));
        }
    }
    ensure_schema_columns(&tx)?;
    if previous_schema_version < 6 {
        backfill_pdf_text_status(&tx)?;
    }
    if previous_schema_version < 7 {
        // Older apps may edit sources without updating these rows; restart from authored data.
        tx.execute("DELETE FROM uploaded_document_search_fts", [])
            .map_err(db_err)?;
        let has_sections: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM uploaded_sections)",
                [],
                |row| row.get(0),
            )
            .map_err(db_err)?;
        tx.execute(
            "INSERT OR REPLACE INTO upload_schema_metadata (key, value) VALUES ('search_form_ready', ?1)",
            [if has_sections { "0" } else { "1" }],
        ).map_err(db_err)?;
    }
    if previous_schema_version < 8 {
        // Existing vocabulary/checkpoints cannot prove freshness after an older-app round trip.
        tx.execute_batch(
            "DELETE FROM uploaded_spelling_terms;
             DELETE FROM uploaded_spelling_indexed;",
        )
        .map_err(db_err)?;
        let has_sections: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM uploaded_sections)",
                [],
                |row| row.get(0),
            )
            .map_err(db_err)?;
        tx.execute(
            "INSERT OR REPLACE INTO upload_schema_metadata (key, value) VALUES ('spelling_ready', ?1)",
            [if has_sections { "0" } else { "1" }],
        ).map_err(db_err)?;
    }
    if previous_schema_version < 12 {
        // Older roles need full reclassification; schema 11 only needs Unicode-wrap repairs.
        tx.execute(
            "UPDATE uploaded_sections SET body_ranges=NULL WHERE document_id IN
            (SELECT id FROM uploaded_documents WHERE source_kind='pdf')
            AND (?1<11 OR instr(text,?2)>0 OR instr(text,?3)>0)",
            params![previous_schema_version, "\u{2010}\n", "\u{2011}\n"],
        )
        .map_err(db_err)?;
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS upload_search_content_pending (
        document_id TEXT PRIMARY KEY REFERENCES uploaded_documents(id) ON DELETE CASCADE
    )",
    )
    .map_err(db_err)?;
    if previous_schema_version < 13 {
        // Preserve old ranges until the saved HTML is verified against every stored section.
        tx.execute("INSERT OR IGNORE INTO upload_search_content_pending SELECT id FROM uploaded_documents WHERE source_kind='html'", []).map_err(db_err)?;
    }
    tx.execute(
        "INSERT OR REPLACE INTO upload_schema_metadata (key, value) VALUES ('search_form_version', ?1)",
        [search_form::VERSION],
    ).map_err(db_err)?;
    tx.execute(
        "INSERT OR REPLACE INTO upload_schema_metadata (key, value) VALUES ('schema_version', '13')",
        [],
    )
    .map_err(db_err)?;
    tx.commit().map_err(db_err)?;
    Ok(db)
}

/// Incremental and restartable: each batch commits its own rows, and search
/// retains the original index until every legacy section has a projection.
pub(crate) fn rebuild_search_form_batch(db: &mut Connection) -> Result<bool, String> {
    let ready: String = db
        .query_row(
            "SELECT value FROM upload_schema_metadata WHERE key = 'search_form_ready'",
            [],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    if ready == "1" {
        return Ok(false);
    }

    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_err)?;
    let sections = {
        let mut stmt = tx
            .prepare(
                "SELECT s.id, s.document_id, d.title, s.heading, s.text \
             FROM uploaded_sections s JOIN uploaded_documents d ON d.id = s.document_id \
             WHERE NOT EXISTS (SELECT 1 FROM uploaded_document_search_fts f WHERE f.rowid = s.id) \
             ORDER BY s.id LIMIT 64",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .map_err(db_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_err)?
    };
    for (section_id, document_id, title, heading, text) in &sections {
        tx.execute(
            "INSERT INTO uploaded_document_search_fts (rowid, document_id, section_id, title, heading, text) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![section_id, document_id, section_id, search_form::normalize(title),
                heading.as_deref().map(search_form::normalize), search_form::normalize(text)],
        ).map_err(db_err)?;
    }
    if sections.is_empty() {
        tx.execute(
            "UPDATE upload_schema_metadata SET value = '1' WHERE key = 'search_form_ready'",
            [],
        )
        .map_err(db_err)?;
    }
    tx.commit().map_err(db_err)?;
    Ok(!sections.is_empty())
}

pub(crate) fn schedule_search_index_rebuild<R: Runtime>(app: tauri::AppHandle<R>) {
    tauri::async_runtime::spawn_blocking(move || {
        let result = (|| -> Result<(), String> {
            let mut db = open_db(&app)?;
            let root = uploads_root(&app)?;
            while rebuild_search_content_batch(&mut db, &root)? {}
            while rebuild_search_form_batch(&mut db)? {}
            while rebuild_spelling_batch(&mut db)? {}
            Ok(())
        })();
        if let Err(error) = result {
            log::warn!("Uploaded search index rebuild will retry on restart: {error}");
        }
    });
}

/// Repair one derived document while preserving source files and section locators.
/// Lost EPUB roles need re-import; absent/mismatched sidecars conservatively retain all text.
pub(super) fn rebuild_search_content_batch(
    db: &mut Connection,
    root: &std::path::Path,
) -> Result<bool, String> {
    let next: Option<(String, String)> = db.query_row(
        "SELECT d.id,d.source_kind FROM uploaded_documents d WHERE d.text_status<>'processing'
         AND (EXISTS(SELECT 1 FROM uploaded_sections s WHERE s.document_id=d.id AND s.body_ranges IS NULL)
         OR EXISTS(SELECT 1 FROM upload_search_content_pending p WHERE p.document_id=d.id)) ORDER BY d.id LIMIT 1",
        [], |row| Ok((row.get(0)?,row.get(1)?)),
    ).optional().map_err(db_err)?;
    let Some((id, kind)) = next else {
        return Ok(false);
    };
    let rows = |db: &Connection| -> Result<Vec<(i64, usize, String, Option<u32>)>, String> {
        let mut stmt = db.prepare("SELECT id,ordinal,text,page_index FROM uploaded_sections WHERE document_id=?1 ORDER BY ordinal").map_err(db_err)?;
        let values = stmt
            .query_map([&id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(values)
    };
    let original = rows(db)?;
    let dir = root.join(&id);
    let safe_id = !id.is_empty() && id.chars().all(|ch| ch.is_ascii_hexdigit());
    let html = if safe_id && kind == "html" {
        use std::io::Read;
        std::fs::File::open(dir.join(StoredSourceKind::Html.file_name()))
            .ok()
            .and_then(|file| {
                let mut value = String::new();
                file.take(100 * 1024 * 1024 + 1)
                    .read_to_string(&mut value)
                    .ok()?;
                (value.len() <= 100 * 1024 * 1024).then(|| super::html::parse_html_document(&value))
            })
            .filter(|parsed| {
                parsed.sections.len() == original.len()
                    && parsed.sections.iter().zip(&original).enumerate().all(
                        |(index, (section, (_, ordinal, text, _)))| {
                            index == *ordinal && &section.text == text
                        },
                    )
            })
    } else {
        None
    };
    let mut counts = std::collections::HashMap::new();
    if safe_id && kind == "pdf" {
        for (_, _, _, page) in &original {
            if let Some(layer) =
                page.and_then(|page| super::pdf::page_text::read_page_text_layer(&dir, page).ok())
            {
                for key in super::pdf::narration::edge_keys(layer) {
                    *counts.entry(key).or_insert(0usize) += 1;
                }
            }
        }
    }
    let repeated = counts
        .into_iter()
        .filter_map(|(key, count)| (count >= 3).then_some(key))
        .collect();
    let mut updates = Vec::new();
    for (section_id, ordinal, text, page) in &original {
        let mut repaired = text.clone();
        let ranges = if let Some(parsed) = &html {
            parsed.sections[*ordinal]
                .body_ranges
                .clone()
                .unwrap_or_default()
        } else if safe_id && kind == "pdf" {
            page.and_then(|page| super::pdf::page_text::read_page_text_layer(&dir, page).ok())
                .and_then(|layer| {
                    let (source, ranges) =
                        super::pdf::narration::search_content(layer.clone(), &repeated);
                    (source == *text || super::pdf::narration::legacy_search_text(layer) == *text)
                        .then_some((source, ranges))
                })
                .map(|(source, ranges)| {
                    repaired = source;
                    ranges
                })
                .unwrap_or(super::search_content::ranges(text, None)?)
        } else {
            super::search_content::ranges(text, None)?
        };
        updates.push((
            *section_id,
            serde_json::to_string(&ranges).map_err(|err| err.to_string())?,
            repaired,
            text.clone(),
        ));
    }
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_err)?;
    if rows(&tx)? != original {
        return Ok(true);
    }
    let mut text_changed = false;
    for (section, ranges, text, previous) in updates {
        let changed = tx.execute(
            "UPDATE uploaded_sections SET text=?1,body_ranges=?2 WHERE id=?3 AND (body_ranges IS NULL OR ?4)",
            params![text, ranges, section, html.is_some()],
        ).map_err(db_err)?;
        if changed > 0 && text != previous {
            text_changed = true;
            tx.execute(
                "UPDATE uploaded_document_fts SET text=?1 WHERE section_id=?2",
                params![text, section],
            )
            .map_err(db_err)?;
            tx.execute(
                "UPDATE uploaded_document_search_fts SET text=?1 WHERE section_id=?2",
                params![search_form::normalize(&text), section],
            )
            .map_err(db_err)?;
        }
    }
    tx.execute(
        "DELETE FROM upload_search_content_pending WHERE document_id=?1",
        [&id],
    )
    .map_err(db_err)?;
    if text_changed {
        tx.execute(
            "DELETE FROM uploaded_spelling_terms WHERE document_id=?1",
            [&id],
        )
        .map_err(db_err)?;
        tx.execute(
            "DELETE FROM uploaded_spelling_indexed WHERE document_id=?1",
            [&id],
        )
        .map_err(db_err)?;
        tx.execute(
            "UPDATE upload_schema_metadata SET value='0' WHERE key='spelling_ready'",
            [],
        )
        .map_err(db_err)?;
    }
    tx.commit().map_err(db_err)?;
    Ok(true)
}

/// One document per transaction keeps a stopped migration restartable without
/// exposing a partially built spelling dictionary to search.
pub(crate) fn rebuild_spelling_batch(db: &mut Connection) -> Result<bool, String> {
    let ready: String = db
        .query_row(
            "SELECT value FROM upload_schema_metadata WHERE key = 'spelling_ready'",
            [],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    if ready == "1" {
        return Ok(false);
    }
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_err)?;
    let next = tx
        .query_row(
            "SELECT d.id, d.title FROM uploaded_documents d \
         WHERE d.sections > 0 AND NOT EXISTS \
           (SELECT 1 FROM uploaded_spelling_indexed i WHERE i.document_id = d.id) \
         ORDER BY d.id LIMIT 1",
            [],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(db_err)?;
    if let Some((id, title)) = next {
        let mut body = std::collections::HashSet::new();
        {
            let mut stmt = tx.prepare(
                "SELECT heading, text FROM uploaded_sections WHERE document_id = ?1 ORDER BY ordinal"
            ).map_err(db_err)?;
            let rows = stmt
                .query_map([&id], |row| {
                    Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(db_err)?;
            for row in rows {
                let (heading, text) = row.map_err(db_err)?;
                if let Some(heading) = heading {
                    body.extend(spelling::words(&heading));
                }
                body.extend(spelling::words(&text));
            }
        }
        write_spelling_terms(&tx, &id, &title, body)?;
        tx.commit().map_err(db_err)?;
        Ok(true)
    } else {
        tx.execute(
            "UPDATE upload_schema_metadata SET value = '1' WHERE key = 'spelling_ready'",
            [],
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(false)
    }
}

fn write_spelling_terms(
    db: &Connection,
    id: &str,
    title: &str,
    body: std::collections::HashSet<String>,
) -> Result<(), String> {
    let mut insert = db.prepare_cached(
        "INSERT OR IGNORE INTO uploaded_spelling_terms (document_id, term, source) VALUES (?1, ?2, ?3)"
    ).map_err(db_err)?;
    for term in spelling::words(title) {
        insert.execute(params![id, term, 0]).map_err(db_err)?;
    }
    for term in body {
        insert.execute(params![id, term, 1]).map_err(db_err)?;
    }
    db.execute(
        "INSERT OR IGNORE INTO uploaded_spelling_indexed (document_id) VALUES (?1)",
        [id],
    )
    .map_err(db_err)?;
    Ok(())
}

/// Add metadata columns and the reading-order section index in place so
/// existing documents and FTS rows survive upgrades without a rebuild.
fn ensure_schema_columns(db: &Connection) -> Result<(), String> {
    // Nullable import evidence preserves legacy sources/audio and needs no reparse or reindex.
    ensure_column(
        db,
        "uploaded_documents",
        "source_formatting",
        "ALTER TABLE uploaded_documents ADD COLUMN source_formatting TEXT",
    )?;
    ensure_column(
        db,
        "uploaded_sections",
        "body_ranges",
        "ALTER TABLE uploaded_sections ADD COLUMN body_ranges TEXT",
    )?;
    ensure_column(
        db,
        "uploaded_documents",
        "original_file_name",
        "ALTER TABLE uploaded_documents ADD COLUMN original_file_name TEXT",
    )?;
    ensure_column(
        db,
        "uploaded_documents",
        "cover_media_type",
        "ALTER TABLE uploaded_documents ADD COLUMN cover_media_type TEXT",
    )?;
    ensure_column(
        db,
        "uploaded_documents",
        "source_kind",
        "ALTER TABLE uploaded_documents ADD COLUMN source_kind TEXT NOT NULL DEFAULT 'html'",
    )?;
    ensure_column(
        db,
        "uploaded_documents",
        "text_status",
        "ALTER TABLE uploaded_documents ADD COLUMN text_status TEXT NOT NULL DEFAULT 'ready'",
    )?;
    ensure_column(
        db,
        "uploaded_sections",
        "page_index",
        "ALTER TABLE uploaded_sections ADD COLUMN page_index INTEGER",
    )?;
    db.execute(
        "CREATE INDEX IF NOT EXISTS uploaded_sections_document_order_idx \
         ON uploaded_sections(document_id, ordinal)",
        [],
    )
    .map_err(db_err)?;
    Ok(())
}

/// Mark previously indexed PDFs with no extracted text so an upgrade does not
/// leave image-only documents looking searchable. Empty staged PDFs keep their
/// processing state because they have no committed page rows yet.
fn backfill_pdf_text_status(db: &Connection) -> Result<(), String> {
    db.execute(
        "UPDATE uploaded_documents SET text_status = 'recognition-required' \
         WHERE source_kind = 'pdf' AND sections > 0 \
           AND NOT EXISTS (SELECT 1 FROM uploaded_sections \
             WHERE document_id = uploaded_documents.id AND length(trim(text)) > 0)",
        [],
    )
    .map_err(db_err)?;
    Ok(())
}

/// Apply one additive migration while tolerating another connection winning
/// the check-then-ALTER race. Any other SQLite failure remains fatal.
fn ensure_column(
    db: &Connection,
    table: &str,
    column: &str,
    migration: &str,
) -> Result<(), String> {
    if has_column(db, table, column)? {
        return Ok(());
    }
    if let Err(error) = db.execute(migration, []) {
        // Another connection may have completed the same additive migration
        // after our check. Only suppress the error when the desired schema now exists.
        if !has_column(db, table, column)? {
            return Err(db_err(error));
        }
    }
    Ok(())
}

fn has_column(db: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut stmt = db
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(db_err)?;
    let columns = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(db_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_err)?;
    Ok(columns.iter().any(|existing| existing == column))
}

/// Remove a document's metadata, section, and FTS rows in one transaction so
/// the index and metadata can never drift out of sync.
pub(crate) fn delete_document_rows(db: &mut Connection, id: &str) -> Result<(), String> {
    let tx = db.transaction().map_err(db_err)?;
    delete_document_rows_in_transaction(&tx, id)?;
    tx.commit().map_err(db_err)
}

/// Delete one document inside a caller-owned transaction.
///
/// Generated-document features use this to commit their provenance deletion
/// with the shared upload, section, and FTS rows as one database operation.
pub(super) fn delete_document_rows_in_transaction(
    tx: &rusqlite::Transaction<'_>,
    id: &str,
) -> Result<(), String> {
    // A variant can be deleted from the Library before the translation tab opens.
    // Older libraries may have no translation table at all.
    if tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='translated_documents')",
        [], |row| row.get::<_, bool>(0),
    ).map_err(db_err)? {
        tx.execute("DELETE FROM translated_documents WHERE id = ?1", [id]).map_err(db_err)?;
    }
    tx.execute(
        "DELETE FROM uploaded_document_search_fts WHERE document_id = ?1",
        [id],
    )
    .map_err(db_err)?;
    tx.execute(
        "DELETE FROM uploaded_document_fts WHERE document_id = ?1",
        [id],
    )
    .map_err(db_err)?;
    tx.execute("DELETE FROM uploaded_sections WHERE document_id = ?1", [id])
        .map_err(db_err)?;
    tx.execute("DELETE FROM uploaded_documents WHERE id = ?1", [id])
        .map_err(db_err)?;
    Ok(())
}

/// PDF readiness persisted after the frontend has inspected every page.
#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum PdfTextStatus {
    #[default]
    Ready,
    RecognitionAvailable,
    RecognitionRequired,
}

impl PdfTextStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::RecognitionAvailable => "recognition-available",
            Self::RecognitionRequired => "recognition-required",
        }
    }
}

/// Insert or update a parsed document and all of its sections atomically.
///
/// This deliberately avoids `INSERT OR REPLACE` because SQLite implements that
/// as delete-then-insert, which would cascade-delete the document's library
/// location. Exact search projections keep their section/index identities; changed
/// content rebuilds them from the latest parse.
pub(crate) fn upsert_document(
    db: &mut Connection,
    id: &str,
    url: &str,
    parsed: &ParsedDocument,
    original_file_name: Option<&str>,
    source_kind: StoredSourceKind,
    imported_at_ms: u128,
    bytes: u64,
    pdf_text_status: PdfTextStatus,
) -> Result<(), String> {
    let tx = db.transaction().map_err(db_err)?;
    upsert_document_in_transaction(
        &tx,
        id,
        url,
        parsed,
        original_file_name,
        source_kind,
        imported_at_ms,
        bytes,
        pdf_text_status,
    )?;
    tx.commit().map_err(db_err)
}

/// Upsert a parsed document inside a caller-owned transaction.
///
/// This is the same write path as `upsert_document`; the separate entry point
/// lets generated features commit their own metadata beside the upload index.
#[allow(clippy::too_many_arguments)]
pub(super) fn upsert_document_in_transaction(
    tx: &rusqlite::Transaction<'_>,
    id: &str,
    url: &str,
    parsed: &ParsedDocument,
    original_file_name: Option<&str>,
    source_kind: StoredSourceKind,
    imported_at_ms: u128,
    bytes: u64,
    pdf_text_status: PdfTextStatus,
) -> Result<(), String> {
    // B/I-only publication must not invalidate ready conceptual-search vectors or section links.
    let preserve_projection =
        same_search_projection(tx, id, url, parsed, source_kind, pdf_text_status)?;
    if !preserve_projection {
        tx.execute(
            "DELETE FROM uploaded_spelling_terms WHERE document_id = ?1",
            [id],
        )
        .map_err(db_err)?;
        tx.execute(
            "DELETE FROM uploaded_spelling_indexed WHERE document_id = ?1",
            [id],
        )
        .map_err(db_err)?;
        tx.execute(
            "DELETE FROM uploaded_document_search_fts WHERE document_id = ?1",
            [id],
        )
        .map_err(db_err)?;
        tx.execute(
            "DELETE FROM uploaded_document_fts WHERE document_id = ?1",
            [id],
        )
        .map_err(db_err)?;
        tx.execute("DELETE FROM uploaded_sections WHERE document_id = ?1", [id])
            .map_err(db_err)?;
    }
    tx.execute(
        "INSERT INTO uploaded_documents \
         (id, url, title, original_file_name, format, source_kind, imported_at_ms, bytes, sections, cover_media_type, text_status, source_formatting) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
         ON CONFLICT(id) DO UPDATE SET \
           url = excluded.url, \
           title = excluded.title, \
           original_file_name = COALESCE(excluded.original_file_name, uploaded_documents.original_file_name), \
           format = excluded.format, \
           source_kind = excluded.source_kind, \
           imported_at_ms = excluded.imported_at_ms, \
           bytes = excluded.bytes, \
           sections = excluded.sections, \
           cover_media_type = excluded.cover_media_type, \
           text_status = excluded.text_status, \
           source_formatting = excluded.source_formatting",
        params![
            id,
            url,
            parsed.title,
            original_file_name,
            parsed.format,
            source_kind.as_str(),
            imported_at_ms as i64,
            bytes as i64,
            parsed.sections.len() as i64,
            parsed.cover.as_ref().map(|cover| cover.media_type),
            document_text_status(source_kind, parsed, pdf_text_status),
            parsed.source_formatting.as_ref().map(serde_json::to_string).transpose().map_err(|error| error.to_string())?,
        ],
    )
    .map_err(db_err)?;
    tx.execute(
        "INSERT OR IGNORE INTO uploaded_document_locations (document_id, folder_id, sort_order) \
         VALUES (?1, NULL, ?2)",
        params![id, -(imported_at_ms as i64)],
    )
    .map_err(db_err)?;

    if preserve_projection {
        return Ok(());
    }

    for (index, section) in parsed.sections.iter().enumerate() {
        tx.execute(
            "INSERT INTO uploaded_sections (document_id, ordinal, page_index, heading, text, body_ranges) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                index as i64,
                section.page_index.map(i64::from),
                section.heading,
                section.text,
                section.body_ranges.as_ref().map(serde_json::to_string).transpose().map_err(|err| err.to_string())?
            ],
        )
        .map_err(db_err)?;
        let section_id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO uploaded_document_fts (document_id, section_id, title, heading, text) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, section_id, parsed.title, section.heading, section.text],
        )
        .map_err(db_err)?;
        tx.execute(
            "INSERT INTO uploaded_document_search_fts (rowid, document_id, section_id, title, heading, text) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![section_id, id, section_id, search_form::normalize(&parsed.title),
                section.heading.as_deref().map(search_form::normalize),
                search_form::normalize(&section.text)],
        ).map_err(db_err)?;
    }

    let mut body = std::collections::HashSet::new();
    for section in &parsed.sections {
        if let Some(heading) = &section.heading {
            body.extend(spelling::words(heading));
        }
        body.extend(spelling::words(&section.text));
    }
    if !parsed.sections.is_empty() {
        write_spelling_terms(&tx, id, &parsed.title, body)?;
    }

    Ok(())
}

/// Compare every consumer field, streaming ordered rows without duplicating a book in memory.
fn same_search_projection(
    tx: &rusqlite::Transaction<'_>,
    id: &str,
    url: &str,
    parsed: &ParsedDocument,
    source_kind: StoredSourceKind,
    pdf_text_status: PdfTextStatus,
) -> Result<bool, String> {
    let metadata_matches: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM uploaded_documents
         WHERE id=?1 AND url=?2 AND title=?3 AND format=?4 AND source_kind=?5
           AND text_status=?6 AND sections=?7)",
            params![
                id,
                url,
                parsed.title,
                parsed.format,
                source_kind.as_str(),
                document_text_status(source_kind, parsed, pdf_text_status),
                parsed.sections.len() as i64
            ],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    if !metadata_matches {
        return Ok(false);
    }
    let mut statement = tx
        .prepare(
            "SELECT ordinal,page_index,heading,text,body_ranges,id FROM uploaded_sections
         WHERE document_id=?1 ORDER BY ordinal",
        )
        .map_err(db_err)?;
    let mut rows = statement.query([id]).map_err(db_err)?;
    let mut section_ids = Vec::with_capacity(parsed.sections.len());
    for (ordinal, section) in parsed.sections.iter().enumerate() {
        let Some(row) = rows.next().map_err(db_err)? else {
            return Ok(false);
        };
        let ranges = section
            .body_ranges
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| error.to_string())?;
        if row.get::<_, i64>(0).map_err(db_err)? != ordinal as i64
            || row.get::<_, Option<u32>>(1).map_err(db_err)? != section.page_index
            || row.get::<_, Option<String>>(2).map_err(db_err)? != section.heading
            || row.get::<_, String>(3).map_err(db_err)? != section.text
            || row.get::<_, Option<String>>(4).map_err(db_err)? != ranges
        {
            return Ok(false);
        }
        section_ids.push(row.get::<_, i64>(5).map_err(db_err)?);
    }
    if rows.next().map_err(db_err)?.is_some() {
        return Ok(false);
    }
    for (table, normalized) in [
        ("uploaded_document_fts", false),
        ("uploaded_document_search_fts", true),
    ] {
        if !same_fts_projection(tx, table, id, parsed, &section_ids, normalized)? {
            return Ok(false);
        }
    }
    let checkpoint: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM uploaded_spelling_indexed WHERE document_id=?1)",
            [id],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    if checkpoint != !parsed.sections.is_empty() {
        return Ok(false);
    }
    let mut terms = std::collections::HashSet::new();
    if !parsed.sections.is_empty() {
        terms.extend(
            spelling::words(&parsed.title)
                .into_iter()
                .map(|word| (word, 0i64)),
        );
        for section in &parsed.sections {
            if let Some(heading) = &section.heading {
                terms.extend(
                    spelling::words(heading)
                        .into_iter()
                        .map(|word| (word, 1i64)),
                );
            }
            terms.extend(
                spelling::words(&section.text)
                    .into_iter()
                    .map(|word| (word, 1i64)),
            );
        }
    }
    let mut statement = tx
        .prepare("SELECT term,source FROM uploaded_spelling_terms WHERE document_id=?1")
        .map_err(db_err)?;
    let mut rows = statement.query([id]).map_err(db_err)?;
    while let Some(row) = rows.next().map_err(db_err)? {
        if !terms.remove(&(
            row.get::<_, String>(0).map_err(db_err)?,
            row.get::<_, i64>(1).map_err(db_err)?,
        )) {
            return Ok(false);
        }
    }
    Ok(terms.is_empty())
}

/// Reuse only complete current FTS projections; an identical import must still repair stale indexes.
fn same_fts_projection(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
    id: &str,
    parsed: &ParsedDocument,
    section_ids: &[i64],
    normalized: bool,
) -> Result<bool, String> {
    let mut statement = tx.prepare(&format!(
        "SELECT rowid,section_id,title,heading,text FROM {table} WHERE document_id=?1 ORDER BY section_id"
    )).map_err(db_err)?;
    let mut rows = statement.query([id]).map_err(db_err)?;
    let title = if normalized {
        search_form::normalize(&parsed.title)
    } else {
        parsed.title.clone()
    };
    for (section, section_id) in parsed.sections.iter().zip(section_ids) {
        let Some(row) = rows.next().map_err(db_err)? else {
            return Ok(false);
        };
        let heading = if normalized {
            section.heading.as_deref().map(search_form::normalize)
        } else {
            section.heading.clone()
        };
        let text = if normalized {
            search_form::normalize(&section.text)
        } else {
            section.text.clone()
        };
        if (normalized && row.get::<_, i64>(0).map_err(db_err)? != *section_id)
            || row.get::<_, i64>(1).map_err(db_err)? != *section_id
            || row.get::<_, String>(2).map_err(db_err)? != title
            || row.get::<_, Option<String>>(3).map_err(db_err)? != heading
            || row.get::<_, String>(4).map_err(db_err)? != text
        {
            return Ok(false);
        }
    }
    Ok(rows.next().map_err(db_err)?.is_none())
}

/// Store a canonical source whose derived sections are intentionally absent.
/// PDF transfer and staging use this until PDF.js rebuilds searchable page rows.
pub(crate) fn upsert_unindexed_document(
    db: &mut Connection,
    id: &str,
    url: &str,
    title: &str,
    original_file_name: Option<&str>,
    format: &str,
    source_kind: StoredSourceKind,
    imported_at_ms: u128,
    bytes: u64,
) -> Result<(), String> {
    let tx = db.transaction().map_err(db_err)?;
    tx.execute(
        "DELETE FROM uploaded_spelling_terms WHERE document_id = ?1",
        [id],
    )
    .map_err(db_err)?;
    tx.execute(
        "DELETE FROM uploaded_spelling_indexed WHERE document_id = ?1",
        [id],
    )
    .map_err(db_err)?;
    tx.execute(
        "DELETE FROM uploaded_document_search_fts WHERE document_id = ?1",
        [id],
    )
    .map_err(db_err)?;
    tx.execute(
        "DELETE FROM uploaded_document_fts WHERE document_id = ?1",
        [id],
    )
    .map_err(db_err)?;
    tx.execute("DELETE FROM uploaded_sections WHERE document_id = ?1", [id])
        .map_err(db_err)?;
    tx.execute(
        "INSERT INTO uploaded_documents \
         (id, url, title, original_file_name, format, source_kind, imported_at_ms, bytes, sections, cover_media_type, text_status) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, NULL, 'processing') \
         ON CONFLICT(id) DO UPDATE SET \
           url = excluded.url, title = excluded.title, \
           original_file_name = COALESCE(excluded.original_file_name, uploaded_documents.original_file_name), \
           format = excluded.format, \
           source_kind = excluded.source_kind, imported_at_ms = excluded.imported_at_ms, \
           bytes = excluded.bytes, sections = 0, cover_media_type = NULL, \
           text_status = 'processing'",
        params![
            id,
            url,
            title,
            original_file_name,
            format,
            source_kind.as_str(),
            imported_at_ms as i64,
            bytes as i64,
        ],
    )
    .map_err(db_err)?;
    tx.execute(
        "INSERT OR IGNORE INTO uploaded_document_locations (document_id, folder_id, sort_order) \
         VALUES (?1, NULL, ?2)",
        params![id, -(imported_at_ms as i64)],
    )
    .map_err(db_err)?;
    tx.commit().map_err(db_err)
}

fn document_text_status(
    source_kind: StoredSourceKind,
    parsed: &ParsedDocument,
    pdf_text_status: PdfTextStatus,
) -> &'static str {
    if source_kind != StoredSourceKind::Pdf {
        return "ready";
    }
    if !parsed
        .sections
        .iter()
        .any(|section| !section.text.trim().is_empty())
    {
        return "recognition-required";
    }
    pdf_text_status.as_str()
}

/// Change display metadata and its duplicated FTS title in one transaction.
///
/// The stable document URL and source files remain untouched, so folders,
/// bookmarks, saved-audio ids, and reader links keep their existing identity.
pub(crate) fn update_document_title(
    db: &mut Connection,
    document_url: &str,
    title: &str,
) -> Result<UploadedDocument, String> {
    let id = upload_id_from_url(document_url)?;
    let title = normalize_document_title(title)?;

    let tx = db.transaction().map_err(db_err)?;
    let updated = tx
        .execute(
            "UPDATE uploaded_documents SET title = ?1 WHERE id = ?2 AND url = ?3",
            params![title, id, document_url],
        )
        .map_err(db_err)?;
    if updated == 0 {
        return Err("Uploaded document was not found".into());
    }
    tx.execute(
        "UPDATE uploaded_document_fts SET title = ?1 WHERE document_id = ?2",
        params![title, id],
    )
    .map_err(db_err)?;
    tx.execute(
        "UPDATE uploaded_document_search_fts SET title = ?1 WHERE document_id = ?2",
        params![search_form::normalize(&title), id],
    )
    .map_err(db_err)?;
    tx.execute(
        "DELETE FROM uploaded_spelling_terms WHERE document_id = ?1 AND source = 0",
        [&id],
    )
    .map_err(db_err)?;
    let has_sections: bool = tx
        .query_row(
            "SELECT sections > 0 FROM uploaded_documents WHERE id = ?1",
            [&id],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    if has_sections {
        for term in spelling::words(&title) {
            tx.execute(
                "INSERT OR IGNORE INTO uploaded_spelling_terms (document_id, term, source) VALUES (?1, ?2, 0)",
                params![id, term],
            ).map_err(db_err)?;
        }
    }
    tx.commit().map_err(db_err)?;

    find_upload_by_id(db, &id)?.ok_or_else(|| "Updated document metadata is missing".to_string())
}

/// Format a rusqlite error into the feature's user-facing error string.
pub(crate) fn db_err(err: rusqlite::Error) -> String {
    format!("Document upload database error: {err}")
}

#[cfg(test)]
mod tests {
    use rusqlite::{params, Connection};

    use super::{
        backfill_pdf_text_status, delete_document_rows, ensure_schema_columns, find_upload_by_id,
        open_db_in, rebuild_search_form_batch, rebuild_spelling_batch, update_document_title,
        upsert_document, PdfTextStatus, MAX_TITLE_CHARS,
    };
    use crate::document_uploads::parsed::{ParsedDocument, ParsedSection};

    #[test]
    fn legacy_content_backfill_is_restartable_and_preserves_sections_and_missing_sources() {
        let root = std::env::temp_dir().join(format!(
            "papercut-content-backfill-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut db = open_db_in(&root).unwrap();
        let mut parsed = super::super::html::parse_html_document(
            r#"<body><p>港 Ferry routes.</p><aside role="doc-footnote"><p>Ferry citation.</p></aside></body>"#,
        );
        let source = parsed.view_html.clone();
        for section in &mut parsed.sections {
            section.body_ranges = None;
        }
        upsert_document(
            &mut db,
            "abc123",
            "/uploads/abc123.html",
            &parsed,
            None,
            StoredSourceKind::Html,
            1,
            1,
            PdfTextStatus::Ready,
        )
        .unwrap();
        upsert_document(
            &mut db,
            "def456",
            "/uploads/def456.html",
            &parsed,
            None,
            StoredSourceKind::Html,
            1,
            1,
            PdfTextStatus::Ready,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("abc123")).unwrap();
        std::fs::write(root.join("abc123/source.html"), source).unwrap();
        let layer = super::super::pdf::page_text::PageTextLayer {
            schema_version: 1,
            page_index: 0,
            width: 400.0,
            height: 800.0,
            ocr: None,
            blocks: vec![
                super::super::pdf::page_text::PageTextBlock {
                    text: "Ferry routes.".into(),
                    bounds: [20.0, 100.0, 200.0, 12.0],
                    order: 0,
                    confidence: None,
                },
                super::super::pdf::page_text::PageTextBlock {
                    text: "Citation.".into(),
                    bounds: [20.0, 700.0, 150.0, 8.0],
                    order: 1,
                    confidence: None,
                },
            ],
        };
        let (text, expected_ranges) =
            super::super::pdf::narration::search_content(layer.clone(), &Default::default());
        let mut pdf = super::super::html::parse_html_document("<p>Ferry routes.</p>");
        pdf.sections[0].text = text;
        pdf.sections[0].page_index = Some(0);
        pdf.sections[0].body_ranges = None;
        upsert_document(
            &mut db,
            "fff123",
            "/uploads/fff123.pdf",
            &pdf,
            None,
            StoredSourceKind::Pdf,
            1,
            1,
            PdfTextStatus::Ready,
        )
        .unwrap();
        super::super::pdf::page_text::write_page_text_layer(&root.join("fff123"), &layer).unwrap();
        let before: Vec<(i64, String)> = db
            .prepare("SELECT id,text FROM uploaded_sections ORDER BY id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(super::rebuild_search_content_batch(&mut db, &root).unwrap());
        drop(db);
        let mut db = open_db_in(&root).unwrap();
        assert!(super::rebuild_search_content_batch(&mut db, &root).unwrap());
        assert!(super::rebuild_search_content_batch(&mut db, &root).unwrap());
        assert!(!super::rebuild_search_content_batch(&mut db, &root).unwrap());
        let pdf_ranges: String = db
            .query_row(
                "SELECT body_ranges FROM uploaded_sections WHERE document_id='fff123'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Vec<std::ops::Range<usize>>>(&pdf_ranges).unwrap(),
            expected_ranges
        );
        assert_eq!(db.query_row("SELECT body_ranges FROM uploaded_sections WHERE document_id='abc123' AND ordinal=1",[],|row|row.get::<_,String>(0)).unwrap(),"[]");
        let fallback:String = db.query_row("SELECT body_ranges FROM uploaded_sections WHERE document_id='def456' AND ordinal=1",[],|row|row.get(0)).unwrap();
        assert_eq!(
            super::super::search_content::ranges("Ferry citation.", Some(&fallback)).unwrap(),
            vec![0.."Ferry citation.".len()]
        );
        let after: Vec<(i64, String)> = db
            .prepare("SELECT id,text FROM uploaded_sections ORDER BY id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(before, after);
        drop(db);
        std::fs::remove_dir_all(root).unwrap();
    }
    use crate::document_uploads::StoredSourceKind;

    /// Regression test for SQLite's `INSERT OR REPLACE` footgun:
    /// same-id document updates must not delete library placement metadata.
    #[test]
    fn upsert_document_preserves_existing_library_location() {
        let mut db = test_db();
        let first = parsed_document("First Title", &["Old body"]);
        upsert_document(
            &mut db,
            "abc123",
            "/uploads/abc123.html",
            &first,
            Some("original.html"),
            StoredSourceKind::Html,
            100,
            10,
            PdfTextStatus::Ready,
        )
        .expect("initial insert");
        let stored = find_upload_by_id(&db, "abc123")
            .expect("lookup existing upload")
            .expect("stored upload");
        assert_eq!(stored.id, "abc123");
        assert!(find_upload_by_id(&db, "missing")
            .expect("lookup missing upload")
            .is_none());
        db.execute(
            "INSERT INTO uploaded_folders \
             (id, parent_id, name, depth, sort_order, created_at_ms, updated_at_ms) \
             VALUES ('folder1', NULL, 'Reading', 0, 1000, 100, 100)",
            [],
        )
        .expect("insert folder");
        db.execute(
            "UPDATE uploaded_document_locations SET folder_id = 'folder1', sort_order = 42 \
             WHERE document_id = 'abc123'",
            [],
        )
        .expect("move document");

        let second = parsed_document("Second Title", &["New body", "Another section"]);
        upsert_document(
            &mut db,
            "abc123",
            "/uploads/abc123.html",
            &second,
            None,
            StoredSourceKind::Html,
            200,
            20,
            PdfTextStatus::Ready,
        )
        .expect("update existing document");

        let location: (Option<String>, i64) = db
            .query_row(
                "SELECT folder_id, sort_order FROM uploaded_document_locations WHERE document_id = 'abc123'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("document location");
        assert_eq!(location, (Some("folder1".to_string()), 42));

        let metadata: (String, i64, i64, i64) = db
            .query_row(
                "SELECT title, imported_at_ms, bytes, sections FROM uploaded_documents WHERE id = 'abc123'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .expect("document metadata");
        assert_eq!(metadata, ("Second Title".to_string(), 200, 20, 2));

        let section_count: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM uploaded_sections WHERE document_id = 'abc123'",
                [],
                |row| row.get(0),
            )
            .expect("section count");
        let fts_count: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM uploaded_document_fts WHERE document_id = 'abc123'",
                [],
                |row| row.get(0),
            )
            .expect("fts count");
        assert_eq!(section_count, 2);
        assert_eq!(fts_count, 2);
        assert_eq!(
            find_upload_by_id(&db, "abc123")
                .expect("lookup updated upload")
                .expect("updated upload")
                .original_file_name
                .as_deref(),
            Some("original.html")
        );
    }

    #[test]
    fn emphasis_only_upsert_preserves_section_fts_and_spelling_identity_but_updates_metadata() {
        let mut db = test_db();
        let first = super::super::html::parsed_html_document(
            "Saved title".into(),
            "html",
            "<h2>Chapter</h2><p>A red house.</p>".into(),
        );
        upsert_document(
            &mut db,
            "abc123",
            "/uploads/abc123.html",
            &first,
            Some("original.html"),
            StoredSourceKind::Html,
            1,
            100,
            PdfTextStatus::Ready,
        )
        .unwrap();
        let projection = |db: &Connection| {
            [
                "SELECT * FROM uploaded_sections ORDER BY id",
                "SELECT rowid,* FROM uploaded_document_fts ORDER BY rowid",
                "SELECT rowid,* FROM uploaded_document_search_fts ORDER BY rowid",
                "SELECT * FROM uploaded_spelling_terms ORDER BY document_id,term,source",
                "SELECT * FROM uploaded_spelling_indexed ORDER BY document_id",
            ]
            .map(|sql| {
                let mut statement = db.prepare(sql).unwrap();
                let columns = statement.column_count();
                statement
                    .query_map([], |row| {
                        (0..columns)
                            .map(|column| row.get::<_, rusqlite::types::Value>(column))
                            .collect::<rusqlite::Result<Vec<_>>>()
                    })
                    .unwrap()
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .unwrap()
            })
        };
        let before = projection(&db);
        // Fail loudly if an identical publication tries to rebuild an otherwise ready index.
        db.execute_batch("CREATE TRIGGER unchanged_sections BEFORE DELETE ON uploaded_sections BEGIN SELECT RAISE(ABORT,'unnecessary section rebuild'); END;
            CREATE TRIGGER unchanged_spelling BEFORE DELETE ON uploaded_spelling_terms BEGIN SELECT RAISE(ABORT,'unnecessary spelling rebuild'); END;").unwrap();
        let mut styled = super::super::html::parsed_html_document(
            "Saved title".into(),
            "html",
            "<h2>Chapter</h2><p>A <b>red <i>house</i></b>.</p>".into(),
        );
        styled.source_formatting = Some(super::super::parsed::SourceFormatting {
            policy: "native-source-evidence".into(),
            warnings: vec![],
        });
        upsert_document(
            &mut db,
            "abc123",
            "/uploads/abc123.html",
            &styled,
            Some("updated.html"),
            StoredSourceKind::Html,
            2,
            200,
            PdfTextStatus::Ready,
        )
        .unwrap();
        assert_eq!(projection(&db), before);
        let stored = find_upload_by_id(&db, "abc123").unwrap().unwrap();
        assert_eq!(stored.imported_at_ms, 2);
        assert_eq!(stored.bytes, 200);
        assert_eq!(stored.original_file_name.as_deref(), Some("updated.html"));
        assert_eq!(
            stored.source_formatting.unwrap().policy,
            "native-source-evidence"
        );
        for table in ["uploaded_document_fts", "uploaded_document_search_fts"] {
            assert_eq!(
                db.query_row(
                    &format!("SELECT count(*) FROM {table} WHERE {table} MATCH 'house'"),
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
                1
            );
        }
    }

    #[test]
    fn any_changed_search_projection_rebuilds_sections_instead_of_reusing_stale_rows() {
        for changed in [
            "title", "text", "heading", "page", "ranges", "url", "format", "kind", "status",
            "ordinal", "count",
        ] {
            let mut db = test_db();
            let mut parsed = parsed_document("Old title", &["Previous English."]);
            let initial_kind = if changed == "status" {
                StoredSourceKind::Pdf
            } else {
                StoredSourceKind::Html
            };
            if changed == "status" {
                parsed.format = "pdf".into();
            }
            upsert_document(
                &mut db,
                "abc123",
                "/uploads/abc123.html",
                &parsed,
                None,
                initial_kind,
                1,
                100,
                PdfTextStatus::Ready,
            )
            .unwrap();
            let old_id: i64 = db
                .query_row("SELECT id FROM uploaded_sections", [], |row| row.get(0))
                .unwrap();
            let mut url = "/uploads/abc123.html";
            let mut kind = initial_kind;
            let mut status = PdfTextStatus::Ready;
            match changed {
                "title" => parsed.title = "New title".into(),
                "text" => parsed.sections[0].text = "Replacement English.".into(),
                "heading" => parsed.sections[0].heading = Some("Different chapter".into()),
                "page" => parsed.sections[0].page_index = Some(1),
                "ranges" => parsed.sections[0].body_ranges = Some(vec![0..8]),
                "url" => url = "/uploads/abc123.pdf",
                "format" => parsed.format = "epub".into(),
                "kind" => kind = StoredSourceKind::Pdf,
                "status" => status = PdfTextStatus::RecognitionAvailable,
                "ordinal" => {
                    db.execute("UPDATE uploaded_sections SET ordinal=7", [])
                        .unwrap();
                }
                "count" => parsed.sections.push(ParsedSection {
                    heading: None,
                    text: "Another paragraph.".into(),
                    page_index: None,
                    body_ranges: Some(vec![0..18]),
                }),
                _ => unreachable!(),
            }
            upsert_document(&mut db, "abc123", url, &parsed, None, kind, 2, 200, status).unwrap();
            let new_id: i64 = db
                .query_row("SELECT min(id) FROM uploaded_sections", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_ne!(new_id, old_id, "{changed}");
            assert_eq!(
                db.query_row("SELECT count(*) FROM uploaded_sections", [], |row| row
                    .get::<_, usize>(0))
                    .unwrap(),
                parsed.sections.len(),
                "{changed}"
            );
            assert_eq!(
                db.query_row(
                    "SELECT text FROM uploaded_sections WHERE ordinal=0",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
                parsed.sections[0].text,
                "{changed}"
            );
            assert_eq!(
                db.query_row(
                    "SELECT title FROM uploaded_document_fts ORDER BY section_id LIMIT 1",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
                parsed.title,
                "{changed}"
            );
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM uploaded_document_search_fts",
                    [],
                    |row| row.get::<_, usize>(0)
                )
                .unwrap(),
                parsed.sections.len(),
                "{changed}"
            );
        }
    }

    #[test]
    fn identical_upsert_repairs_missing_or_changed_indexes_instead_of_freezing_them() {
        for damage in [
            "DELETE FROM uploaded_document_fts",
            "UPDATE uploaded_document_fts SET text='stale words'",
            "INSERT INTO uploaded_document_fts SELECT * FROM uploaded_document_fts",
            "DELETE FROM uploaded_document_search_fts",
            "UPDATE uploaded_document_search_fts SET title='stale title'",
            "DELETE FROM uploaded_spelling_indexed",
            "DELETE FROM uploaded_spelling_terms",
            "INSERT INTO uploaded_spelling_terms VALUES('abc123','staleextra',1)",
        ] {
            let mut db = test_db();
            let parsed = parsed_document("Saved title", &["English house."]);
            upsert_document(
                &mut db,
                "abc123",
                "/uploads/abc123.html",
                &parsed,
                None,
                StoredSourceKind::Html,
                1,
                100,
                PdfTextStatus::Ready,
            )
            .unwrap();
            let old_id: i64 = db
                .query_row("SELECT id FROM uploaded_sections", [], |row| row.get(0))
                .unwrap();
            db.execute_batch(damage).unwrap();
            upsert_document(
                &mut db,
                "abc123",
                "/uploads/abc123.html",
                &parsed,
                None,
                StoredSourceKind::Html,
                2,
                200,
                PdfTextStatus::Ready,
            )
            .unwrap();
            assert_ne!(
                db.query_row("SELECT id FROM uploaded_sections", [], |row| row
                    .get::<_, i64>(0))
                    .unwrap(),
                old_id,
                "{damage}"
            );
            for table in ["uploaded_document_fts", "uploaded_document_search_fts"] {
                assert_eq!(
                    db.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row
                        .get::<_, i64>(0))
                        .unwrap(),
                    1,
                    "{damage}"
                );
                assert_eq!(
                    db.query_row(
                        &format!("SELECT count(*) FROM {table} WHERE {table} MATCH 'house'"),
                        [],
                        |row| row.get::<_, i64>(0)
                    )
                    .unwrap(),
                    1,
                    "{damage}"
                );
                assert_eq!(
                    db.query_row(&format!("SELECT title FROM {table}"), [], |row| row
                        .get::<_, String>(0))
                        .unwrap(),
                    if table == "uploaded_document_search_fts" {
                        super::search_form::normalize("Saved title")
                    } else {
                        "Saved title".into()
                    },
                    "{damage}"
                );
            }
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM uploaded_spelling_indexed",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
                1,
                "{damage}"
            );
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM uploaded_spelling_terms WHERE term='house'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
                1,
                "{damage}"
            );
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM uploaded_spelling_terms WHERE term='staleextra'",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
                0,
                "{damage}"
            );
        }
    }

    #[test]
    fn title_update_keeps_document_and_fts_metadata_in_sync() {
        let mut db = test_db();
        upsert_document(
            &mut db,
            "abc123",
            "/uploads/abc123.html",
            &parsed_document("Old Title", &["One", "Two"]),
            Some("original.html"),
            StoredSourceKind::Html,
            100,
            10,
            PdfTextStatus::Ready,
        )
        .expect("insert document");

        let updated = update_document_title(&mut db, "/uploads/abc123.html", "  Better Title  ")
            .expect("update title");

        assert_eq!(updated.title, "Better Title");
        assert_eq!(updated.original_file_name.as_deref(), Some("original.html"));
        let fts_titles: Vec<String> = db
            .prepare(
                "SELECT title FROM uploaded_document_fts \
                 WHERE document_id = 'abc123' ORDER BY section_id",
            )
            .expect("prepare FTS title query")
            .query_map([], |row| row.get(0))
            .expect("read FTS titles")
            .collect::<Result<_, _>>()
            .expect("collect FTS titles");
        assert_eq!(fts_titles, vec!["Better Title", "Better Title"]);
        assert!(update_document_title(&mut db, "/uploads/abc123.html", " ").is_err());
        assert!(update_document_title(
            &mut db,
            "/uploads/abc123.html",
            &"a".repeat(MAX_TITLE_CHARS + 1),
        )
        .is_err());
    }

    #[test]
    fn upsert_pdf_document_persists_page_locator_and_source_kind() {
        let mut db = test_db();
        let mut parsed = parsed_document("PDF Title", &["Page text"]);
        parsed.format = "pdf".into();
        parsed.view_html.clear();
        parsed.sections[0].page_index = Some(7);

        upsert_document(
            &mut db,
            "pdf123",
            "/uploads/pdf123.pdf",
            &parsed,
            Some("source.pdf"),
            StoredSourceKind::Pdf,
            100,
            20,
            PdfTextStatus::Ready,
        )
        .expect("insert PDF");

        let stored: (String, Option<i64>, String) = db
            .query_row(
                "SELECT d.source_kind, s.page_index, d.text_status \
                 FROM uploaded_documents d \
                 JOIN uploaded_sections s ON s.document_id = d.id \
                 WHERE d.id = 'pdf123'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("stored PDF page");
        assert_eq!(stored, ("pdf".into(), Some(7), "ready".into()));

        upsert_document(
            &mut db,
            "pdf123",
            "/uploads/pdf123.pdf",
            &parsed,
            Some("source.pdf"),
            StoredSourceKind::Pdf,
            100,
            20,
            PdfTextStatus::RecognitionAvailable,
        )
        .expect("mark hybrid PDF for recognition");
        assert_eq!(
            find_upload_by_id(&db, "pdf123")
                .expect("lookup hybrid PDF")
                .expect("stored hybrid PDF")
                .text_status,
            "recognition-available"
        );

        parsed.sections[0].text = "  ".into();
        upsert_document(
            &mut db,
            "pdf123",
            "/uploads/pdf123.pdf",
            &parsed,
            Some("source.pdf"),
            StoredSourceKind::Pdf,
            100,
            20,
            PdfTextStatus::Ready,
        )
        .expect("replace PDF with image-only page");
        assert_eq!(
            find_upload_by_id(&db, "pdf123")
                .expect("lookup image-only PDF")
                .expect("stored image-only PDF")
                .text_status,
            "recognition-required"
        );
    }

    #[test]
    fn older_app_title_edits_invalidate_only_unsupported_derived_indexes() {
        for version in [6, 7] {
            let root = std::env::temp_dir().join(format!(
                "papercut-search-roundtrip-{version}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            let mut db = open_db_in(&root).unwrap();
            let parsed = parsed_document("القوارب Calendar", &["Transport notes"]);
            upsert_document(
                &mut db,
                "abc123",
                "/uploads/abc123.html",
                &parsed,
                Some("guide.html"),
                StoredSourceKind::Html,
                1,
                1,
                PdfTextStatus::Ready,
            )
            .unwrap();
            let section_id: i64 = db
                .query_row("SELECT id FROM uploaded_sections", [], |r| r.get(0))
                .unwrap();
            // Older apps update only indexes they know; leave all newer rows/checkpoints intact.
            let tx = db.transaction().unwrap();
            tx.execute("UPDATE uploaded_documents SET title = 'الحافلات Agenda'", [])
                .unwrap();
            tx.execute(
                "UPDATE uploaded_document_fts SET title = 'الحافلات Agenda'",
                [],
            )
            .unwrap();
            if version == 7 {
                tx.execute(
                    "UPDATE uploaded_document_search_fts SET title = 'الحافلات Agenda'",
                    [],
                )
                .unwrap();
            }
            tx.execute(
                "UPDATE upload_schema_metadata SET value = ?1 WHERE key = 'schema_version'",
                [version.to_string()],
            )
            .unwrap();
            tx.commit().unwrap();
            drop(db);

            let mut db = open_db_in(&root).unwrap();
            assert_eq!(
                db.query_row(
                    "SELECT COUNT(*) FROM uploaded_document_search_fts",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                if version == 6 { 0 } else { 1 }
            );
            assert_eq!(
                db.query_row("SELECT COUNT(*) FROM uploaded_spelling_terms", [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                0
            );
            assert_eq!(
                db.query_row("SELECT COUNT(*) FROM uploaded_spelling_indexed", [], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap(),
                0
            );
            while rebuild_search_form_batch(&mut db).unwrap() {}
            while rebuild_spelling_batch(&mut db).unwrap() {}
            for (term, count) in [("الحافلات", 1), ("القوارب", 0)] {
                assert_eq!(db.query_row("SELECT COUNT(*) FROM uploaded_document_search_fts WHERE uploaded_document_search_fts MATCH ?1", [term], |r| r.get::<_, i64>(0)).unwrap(), count);
            }
            for (term, count) in [("agenda", 1), ("calendar", 0)] {
                assert_eq!(
                    db.query_row(
                        "SELECT COUNT(*) FROM uploaded_spelling_terms WHERE term = ?1",
                        [term],
                        |r| r.get::<_, i64>(0)
                    )
                    .unwrap(),
                    count
                );
            }
            assert_eq!(db.query_row("SELECT COUNT(*) FROM uploaded_document_fts WHERE uploaded_document_fts MATCH 'الحافلات'", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
            assert_eq!(
                db.query_row("SELECT id, text FROM uploaded_sections", [], |r| Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?
                )))
                .unwrap(),
                (section_id, "Transport notes".into())
            );
            let document = find_upload_by_id(&db, "abc123").unwrap().unwrap();
            assert_eq!(document.original_file_name.as_deref(), Some("guide.html"));
            assert_eq!(document.title, "الحافلات Agenda");
            assert_eq!(
                db.query_row(
                    "SELECT document_id FROM uploaded_document_locations",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
                "abc123"
            );
            drop(db);
            let mut db = open_db_in(&root).unwrap();
            assert!(!rebuild_search_form_batch(&mut db).unwrap());
            assert!(!rebuild_spelling_batch(&mut db).unwrap());
            assert_eq!(
                db.query_row(
                    "SELECT COUNT(*) FROM uploaded_document_search_fts",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                1
            );
            assert_eq!(
                db.query_row("SELECT COUNT(*) FROM uploaded_spelling_indexed", [], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap(),
                1
            );
            drop(db);
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn search_form_rebuild_resumes_and_tracks_replacement_and_deletion() {
        let root = std::env::temp_dir().join(format!(
            "papercut-search-form-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut db = open_db_in(&root).expect("new isolated database");
        let texts = vec!["إِنْتَاجُ الطـاقةِ"; 70];
        let mut parsed = parsed_document("إنتاج Environment", &texts);
        upsert_document(
            &mut db,
            "abc123",
            "/uploads/abc123.html",
            &parsed,
            None,
            StoredSourceKind::Html,
            1,
            1,
            PdfTextStatus::Ready,
        )
        .expect("seed original index");
        db.execute("DELETE FROM uploaded_document_search_fts", [])
            .unwrap();
        db.execute("DELETE FROM uploaded_spelling_terms", [])
            .unwrap();
        db.execute("DELETE FROM uploaded_spelling_indexed", [])
            .unwrap();
        db.execute(
            "UPDATE upload_schema_metadata SET value = '6' WHERE key = 'schema_version'",
            [],
        )
        .unwrap();
        drop(db);

        let mut db = open_db_in(&root).expect("upgrade old schema");
        assert_eq!(
            db.query_row(
                "SELECT value FROM upload_schema_metadata WHERE key = 'search_form_ready'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "0"
        );
        assert!(rebuild_search_form_batch(&mut db).unwrap());
        assert_eq!(
            db.query_row(
                "SELECT COUNT(*) FROM uploaded_document_search_fts",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            64
        );
        drop(db); // Interrupted between committed batches.
        let mut db = open_db_in(&root).expect("restart upgrade");
        while rebuild_search_form_batch(&mut db).unwrap() {}
        assert_eq!(
            db.query_row(
                "SELECT value FROM upload_schema_metadata WHERE key = 'search_form_ready'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "1"
        );
        assert_eq!(db.query_row("SELECT COUNT(*) FROM uploaded_document_search_fts WHERE uploaded_document_search_fts MATCH 'الطاقة'", [], |r| r.get::<_, i64>(0)).unwrap(), 70);
        assert!(rebuild_spelling_batch(&mut db).unwrap());
        drop(db); // Interrupted after a whole-document vocabulary batch.
        let mut db = open_db_in(&root).expect("restart spelling rebuild");
        assert!(!rebuild_spelling_batch(&mut db).unwrap());
        assert_eq!(
            db.query_row(
                "SELECT value FROM upload_schema_metadata WHERE key = 'spelling_ready'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "1"
        );
        assert_eq!(
            db.query_row(
                "SELECT COUNT(*) FROM uploaded_spelling_terms WHERE term = 'environment'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            db.query_row(
                "SELECT text FROM uploaded_sections WHERE document_id = 'abc123' LIMIT 1",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "إِنْتَاجُ الطـاقةِ"
        );

        parsed.sections.truncate(1); // Same store path is used by OCR replacement.
        parsed.sections[0].text = "انتاج الغذاء".into();
        upsert_document(
            &mut db,
            "abc123",
            "/uploads/abc123.html",
            &parsed,
            None,
            StoredSourceKind::Html,
            1,
            1,
            PdfTextStatus::Ready,
        )
        .expect("replace indexed content");
        update_document_title(&mut db, "/uploads/abc123.html", "إِنْتَاجُ الغذاء Colonialism").unwrap();
        assert_eq!(
            db.query_row(
                "SELECT COUNT(*) FROM uploaded_spelling_terms WHERE term = 'environment'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
        assert_eq!(
            db.query_row(
                "SELECT COUNT(*) FROM uploaded_spelling_terms WHERE term = 'colonialism'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(db.query_row("SELECT COUNT(*) FROM uploaded_document_search_fts WHERE uploaded_document_search_fts MATCH 'الغذاء'", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        delete_document_rows(&mut db, "abc123").unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM uploaded_spelling_terms", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            db.query_row(
                "SELECT COUNT(*) FROM uploaded_document_search_fts",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
        drop(db);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn adds_upload_metadata_and_section_lookup_index_to_existing_schema() {
        let db = Connection::open_in_memory().expect("open database");
        db.execute("CREATE TABLE uploaded_documents (id TEXT PRIMARY KEY)", [])
            .expect("create old schema");

        db.execute(
            "CREATE TABLE uploaded_sections (
               id INTEGER PRIMARY KEY,
               document_id TEXT NOT NULL,
               ordinal INTEGER NOT NULL
             )",
            [],
        )
        .expect("create old section schema");

        ensure_schema_columns(&db).expect("migrate upload metadata");
        ensure_schema_columns(&db).expect("migration remains idempotent");

        let has_cover_column = db
            .prepare("PRAGMA table_info(uploaded_documents)")
            .expect("inspect schema")
            .query_map([], |row| row.get::<_, String>(1))
            .expect("read columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect columns")
            .iter()
            .any(|column| column == "cover_media_type");
        assert!(has_cover_column);
        let has_original_file_name: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('uploaded_documents') \
                 WHERE name = 'original_file_name')",
                [],
                |row| row.get(0),
            )
            .expect("original filename column");
        assert!(has_original_file_name);
        assert!(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('uploaded_documents') WHERE name='source_formatting' AND \"notnull\"=0)",
            [], |row| row.get::<_, bool>(0),
        ).unwrap());
        let has_section_lookup_index: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_index_list('uploaded_sections') \
                 WHERE name = 'uploaded_sections_document_order_idx')",
                [],
                |row| row.get(0),
            )
            .expect("section lookup index");
        assert!(has_section_lookup_index);

        let source_kind: String = db
            .query_row(
                "SELECT dflt_value FROM pragma_table_info('uploaded_documents') \
                 WHERE name = 'source_kind'",
                [],
                |row| row.get(0),
            )
            .expect("source kind default");
        assert_eq!(source_kind, "'html'");
        let text_status: String = db
            .query_row(
                "SELECT dflt_value FROM pragma_table_info('uploaded_documents') \
                 WHERE name = 'text_status'",
                [],
                |row| row.get(0),
            )
            .expect("text status default");
        assert_eq!(text_status, "'ready'");
        let has_page_index: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('uploaded_sections') \
                 WHERE name = 'page_index')",
                [],
                |row| row.get(0),
            )
            .expect("page locator column");
        assert!(has_page_index);
    }

    #[test]
    fn backfill_marks_only_finalized_textless_pdfs() {
        let db = test_db();
        for (id, sections, status) in [
            ("text-pdf", 1, "ready"),
            ("image-pdf", 1, "ready"),
            ("staged-pdf", 0, "processing"),
        ] {
            db.execute(
                "INSERT INTO uploaded_documents \
                 (id, url, title, format, source_kind, imported_at_ms, bytes, sections, text_status) \
                 VALUES (?1, ?2, ?1, 'pdf', 'pdf', 1, 1, ?3, ?4)",
                params![id, format!("/uploads/{id}.pdf"), sections, status],
            )
            .expect("insert legacy PDF");
        }
        db.execute(
            "INSERT INTO uploaded_sections (document_id, ordinal, page_index, text) \
             VALUES ('text-pdf', 0, 0, 'Readable text'), ('image-pdf', 0, 0, '  ')",
            [],
        )
        .expect("insert legacy PDF pages");

        backfill_pdf_text_status(&db).expect("backfill PDF text status");

        let statuses = db
            .prepare("SELECT id, text_status FROM uploaded_documents ORDER BY id")
            .expect("prepare status query")
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .expect("read statuses")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect statuses");
        assert_eq!(
            statuses,
            vec![
                ("image-pdf".into(), "recognition-required".into()),
                ("staged-pdf".into(), "processing".into()),
                ("text-pdf".into(), "ready".into()),
            ]
        );
    }

    #[test]
    fn source_formatting_metadata_roundtrips_without_certifying_legacy_documents() {
        let mut db = test_db();
        let parsed = super::super::html::prepare_html_document("<head><style>@media print {p{font-weight:normal!important}}</style></head><body><p style='font-weight:bold'>Readable.</p></body>");
        upsert_document(
            &mut db,
            "abc123",
            "/uploads/abc123.html",
            &parsed,
            Some("fixture.html"),
            StoredSourceKind::Html,
            1,
            100,
            PdfTextStatus::Ready,
        )
        .unwrap();
        let reloaded = find_upload_by_id(&db, "abc123").unwrap().unwrap();
        assert_eq!(reloaded.source_formatting, parsed.source_formatting);
        assert_eq!(
            reloaded.source_formatting.unwrap().warnings,
            ["unsupported-rule"]
        );
        let legacy = parsed_document("Legacy", &["Existing text"]);
        upsert_document(
            &mut db,
            "def456",
            "/uploads/def456.html",
            &legacy,
            None,
            StoredSourceKind::Html,
            2,
            100,
            PdfTextStatus::Ready,
        )
        .unwrap();
        assert!(find_upload_by_id(&db, "def456")
            .unwrap()
            .unwrap()
            .source_formatting
            .is_none());
        // Emulate the preceding installed schema, then exercise its idempotent additive upgrade.
        db.execute(
            "ALTER TABLE uploaded_documents DROP COLUMN source_formatting",
            [],
        )
        .unwrap();
        ensure_schema_columns(&db).unwrap();
        ensure_schema_columns(&db).unwrap();
        assert!(find_upload_by_id(&db, "abc123")
            .unwrap()
            .unwrap()
            .source_formatting
            .is_none());
        let legacy = find_upload_by_id(&db, "def456").unwrap().unwrap();
        assert_eq!(legacy.title, "Legacy");
        assert_eq!(legacy.sections, 1);
        assert!(legacy.source_formatting.is_none());
        assert_eq!(
            db.query_row(
                "SELECT text FROM uploaded_sections WHERE document_id='def456'",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            "Existing text"
        );
    }

    /// Minimal in-memory schema for `upsert_document` without booting a Tauri app.
    fn test_db() -> Connection {
        let db = Connection::open_in_memory().expect("open test db");
        db.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE uploaded_documents (
               id TEXT PRIMARY KEY,
               url TEXT NOT NULL UNIQUE,
               title TEXT NOT NULL,
               original_file_name TEXT,
               format TEXT NOT NULL,
               source_kind TEXT NOT NULL DEFAULT 'html',
               imported_at_ms INTEGER NOT NULL,
               bytes INTEGER NOT NULL,
               sections INTEGER NOT NULL,
               cover_media_type TEXT,
               text_status TEXT NOT NULL DEFAULT 'ready',
               source_formatting TEXT
             );
             CREATE TABLE uploaded_sections (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               document_id TEXT NOT NULL,
               ordinal INTEGER NOT NULL,
               page_index INTEGER,
               heading TEXT,
               text TEXT NOT NULL,
               body_ranges TEXT,
               FOREIGN KEY(document_id) REFERENCES uploaded_documents(id) ON DELETE CASCADE
             );
             CREATE VIRTUAL TABLE uploaded_document_fts USING fts5(
               document_id UNINDEXED,
               section_id UNINDEXED,
               title,
               heading,
               text
             );
             CREATE VIRTUAL TABLE uploaded_document_search_fts USING fts5(
               document_id UNINDEXED,
               section_id UNINDEXED,
               title,
               heading,
               text
             );
             CREATE TABLE uploaded_spelling_terms (
               document_id TEXT NOT NULL,
               term TEXT NOT NULL,
               source INTEGER NOT NULL,
               PRIMARY KEY(document_id, term, source),
               FOREIGN KEY(document_id) REFERENCES uploaded_documents(id) ON DELETE CASCADE
             );
             CREATE TABLE uploaded_spelling_indexed (
               document_id TEXT PRIMARY KEY,
               FOREIGN KEY(document_id) REFERENCES uploaded_documents(id) ON DELETE CASCADE
             );
             CREATE TABLE uploaded_folders (
               id TEXT PRIMARY KEY,
               parent_id TEXT,
               name TEXT NOT NULL,
               depth INTEGER NOT NULL,
               sort_order INTEGER NOT NULL,
               created_at_ms INTEGER NOT NULL,
               updated_at_ms INTEGER NOT NULL,
               FOREIGN KEY(parent_id) REFERENCES uploaded_folders(id) ON DELETE CASCADE
             );
             CREATE TABLE uploaded_document_locations (
               document_id TEXT PRIMARY KEY,
               folder_id TEXT,
               sort_order INTEGER NOT NULL,
               FOREIGN KEY(document_id) REFERENCES uploaded_documents(id) ON DELETE CASCADE,
               FOREIGN KEY(folder_id) REFERENCES uploaded_folders(id) ON DELETE SET NULL
             );",
        )
        .expect("create schema");
        db
    }

    /// Build small parsed documents whose section count/text can prove FTS rebuild behavior.
    fn parsed_document(title: &str, texts: &[&str]) -> ParsedDocument {
        ParsedDocument {
            source_formatting: None,
            title: title.to_string(),
            format: "html".to_string(),
            view_html: format!("<html><body><h1>{title}</h1></body></html>"),
            sections: texts
                .iter()
                .enumerate()
                .map(|(index, text)| ParsedSection {
                    heading: Some(format!("Section {}", index + 1)),
                    text: (*text).to_string(),
                    page_index: None,
                    body_ranges: None,
                })
                .collect(),
            cover: None,
            outline: Vec::new(),
            assets: Vec::new(),
        }
    }
}
