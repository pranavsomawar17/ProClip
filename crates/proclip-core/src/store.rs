use crate::config::Config;
use crate::error::{ProClipError, Result};
use crate::model::{
    ClipboardEntry, EntryKind, EntrySummary, Expansion, InsertOutcome, ListFilter, StoreStats,
};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Row};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::str::FromStr;

const SCHEMA_SQL: &str = include_str!("schema.sql");

pub struct Store {
    conn: Connection,
    config: Config,
}

impl Store {
    pub fn open(config: Config) -> Result<Self> {
        let db_path = config.resolved_db_path();
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        Self::open_path(&db_path, config)
    }

    pub fn open_path(path: &Path, config: Config) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::init_connection(conn, config)
    }

    pub fn open_in_memory(config: Config) -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init_connection(conn, config)
    }

    fn init_connection(conn: Connection, config: Config) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_millis(5000))?;
        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap_or_default();
        if !journal_mode.eq_ignore_ascii_case("wal") {
            conn.pragma_update(None, "journal_mode", "WAL")?;
        }
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;

        let schema_ready = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .as_deref()
            == Some("1");
        if !schema_ready {
            conn.execute_batch(SCHEMA_SQL)?;
        }
        Ok(Self { conn, config })
    }

    /// Flushes and truncates the WAL journal cleanly (called during OS shutdown/restart).
    pub fn checkpoint(&self) {
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn is_private_mode(&self) -> Result<bool> {
        let val: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'private_mode'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(matches!(val.as_deref(), Some("1" | "true")))
    }

    pub fn set_private_mode(&self, enabled: bool) -> Result<()> {
        let val = if enabled { "1" } else { "0" };
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES ('private_mode', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![val],
        )?;
        Ok(())
    }

    fn next_timestamp_ms(&self) -> Result<i64> {
        let max_ts: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(last_used_at), 0) FROM entries",
            [],
            |row| row.get(0),
        )?;
        Ok(Utc::now().timestamp_millis().max(max_ts.saturating_add(1)))
    }

    /// Update `last_used_at` and `use_count` when an existing entry is re-selected
    /// so it moves immediately to the top of history (`ORDER BY last_used_at DESC, id DESC`).
    pub fn touch_entry(&self, id: i64) -> Result<()> {
        let now = self.next_timestamp_ms()?;
        let changed = self.conn.execute(
            "UPDATE entries
             SET last_used_at = ?1,
                 use_count = use_count + 1
             WHERE id = ?2",
            params![now, id],
        )?;
        if changed == 0 {
            return Err(ProClipError::NotFound(id));
        }
        Ok(())
    }

    /// Insert or deduplicate a text/HTML clipboard entry.
    /// If an entry with the same (mime_type, content) hash already exists,
    /// its `last_used_at` and `use_count` are updated without creating a duplicate
    /// and without altering its pinned status.
    pub fn insert_text(
        &self,
        text: &str,
        mime_type: &str,
        source_app: Option<&str>,
    ) -> Result<InsertOutcome> {
        if text.is_empty() {
            return Err(ProClipError::InvalidInput(
                "cannot store empty clipboard text".to_string(),
            ));
        }

        let now = self.next_timestamp_ms()?;
        let content_hash = compute_hash(mime_type, text.as_bytes());
        let kind = EntryKind::from_mime(mime_type);
        let preview = make_preview(text, self.config.preview_chars);
        let byte_size = text.len() as i64;

        let existing_id: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM entries WHERE content_hash = ?1",
                params![content_hash],
                |row| row.get(0),
            )
            .optional()?;

        if let Some(id) = existing_id {
            self.conn.execute(
                "UPDATE entries
                 SET last_used_at = ?1,
                     use_count = use_count + 1,
                     source_app = COALESCE(?2, source_app)
                 WHERE id = ?3",
                params![now, source_app, id],
            )?;
            return Ok(InsertOutcome {
                id,
                deduplicated: true,
            });
        }

        self.conn.execute(
            "INSERT INTO entries (
                content_hash, mime_type, kind, text_content, preview,
                byte_size, source_app, is_pinned, pinned_at, created_at, last_used_at, use_count
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, NULL, ?8, ?8, 1)",
            params![
                content_hash,
                mime_type,
                kind.as_str(),
                text,
                preview,
                byte_size,
                source_app,
                now
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.prune_history()?;

        Ok(InsertOutcome {
            id,
            deduplicated: false,
        })
    }

    /// Insert or deduplicate a binary clipboard entry (PNG, JPEG, animated GIF, etc.).
    /// Original bytes are stored verbatim in `blobs_dir`; a 128x128 PNG thumbnail is cached
    /// in `thumbs_dir` when the image format is supported.
    pub fn insert_blob(
        &self,
        bytes: &[u8],
        mime_type: &str,
        source_app: Option<&str>,
    ) -> Result<InsertOutcome> {
        if bytes.is_empty() {
            return Err(ProClipError::InvalidInput(
                "cannot store empty clipboard blob".to_string(),
            ));
        }

        let now = self.next_timestamp_ms()?;
        let content_hash = compute_hash(mime_type, bytes);
        let kind = EntryKind::from_mime(mime_type);
        let byte_size = bytes.len() as i64;

        let existing_id: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM entries WHERE content_hash = ?1",
                params![content_hash],
                |row| row.get(0),
            )
            .optional()?;

        if let Some(id) = existing_id {
            self.conn.execute(
                "UPDATE entries
                 SET last_used_at = ?1,
                     use_count = use_count + 1,
                     source_app = COALESCE(?2, source_app)
                 WHERE id = ?3",
                params![now, source_app, id],
            )?;
            return Ok(InsertOutcome {
                id,
                deduplicated: true,
            });
        }

        let blobs_dir = self.config.resolved_blobs_dir();
        let thumbs_dir = self.config.resolved_thumbs_dir();
        fs::create_dir_all(&blobs_dir)?;
        fs::create_dir_all(&thumbs_dir)?;

        let ext = mime_extension(mime_type);
        let blob_file = blobs_dir.join(format!("{content_hash}.{ext}"));
        fs::write(&blob_file, bytes)?;
        let blob_path = blob_file.to_string_lossy().into_owned();

        let (dims, thumb_path) = generate_thumbnail(bytes, &thumbs_dir, &content_hash);
        let preview = format_blob_preview(kind, dims, bytes.len());

        self.conn.execute(
            "INSERT INTO entries (
                content_hash, mime_type, kind, text_content, preview,
                blob_path, thumb_path, byte_size, source_app, is_pinned, pinned_at,
                created_at, last_used_at, use_count
            ) VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7, ?8, 0, NULL, ?9, ?9, 1)",
            params![
                content_hash,
                mime_type,
                kind.as_str(),
                preview,
                blob_path,
                thumb_path,
                byte_size,
                source_app,
                now
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.prune_history()?;

        Ok(InsertOutcome {
            id,
            deduplicated: false,
        })
    }

    pub fn get_entry(&self, id: i64) -> Result<ClipboardEntry> {
        self.conn
            .query_row(
                "SELECT id, content_hash, mime_type, kind, text_content, preview,
                        blob_path, thumb_path, byte_size, source_app, is_pinned,
                        pinned_at, created_at, last_used_at, use_count
                 FROM entries
                 WHERE id = ?1",
                params![id],
                row_to_entry,
            )
            .optional()?
            .ok_or(ProClipError::NotFound(id))
    }

    pub fn list(&self, filter: &ListFilter) -> Result<Vec<EntrySummary>> {
        let limit = if filter.limit == 0 { 50 } else { filter.limit } as i64;
        let offset = filter.offset as i64;
        let pinned_param: Option<i64> = filter.pinned.map(|b| if b { 1 } else { 0 });
        let kind_param: Option<&str> = filter.kind.map(|k| k.as_str());

        let mut stmt = self.conn.prepare_cached(
            "SELECT id, mime_type, kind, preview, byte_size, is_pinned,
                    pinned_at, created_at, last_used_at, use_count, source_app, thumb_path
             FROM entries
             WHERE (?1 IS NULL OR is_pinned = ?1)
               AND (?2 IS NULL OR kind = ?2)
             ORDER BY last_used_at DESC, id DESC
             LIMIT ?3 OFFSET ?4",
        )?;

        let rows = stmt.query_map(params![pinned_param, kind_param, limit, offset], row_to_summary)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Fast metadata-first full-text search via SQLite FTS5 with prefix matching,
    /// falling back to substring LIKE matching when punctuation-only queries are passed.
    pub fn search(&self, query: &str, filter: &ListFilter) -> Result<Vec<EntrySummary>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return self.list(filter);
        }

        let limit = if filter.limit == 0 { 50 } else { filter.limit } as i64;
        let offset = filter.offset as i64;
        let pinned_param: Option<i64> = filter.pinned.map(|b| if b { 1 } else { 0 });
        let kind_param: Option<&str> = filter.kind.map(|k| k.as_str());

        if let Some(fts_query) = build_fts_query(trimmed) {
            let mut stmt = self.conn.prepare_cached(
                "SELECT e.id, e.mime_type, e.kind, e.preview, e.byte_size, e.is_pinned,
                        e.pinned_at, e.created_at, e.last_used_at, e.use_count,
                        e.source_app, e.thumb_path
                 FROM entries_fts f
                 JOIN entries e ON e.id = f.rowid
                 WHERE entries_fts MATCH ?1
                   AND (?2 IS NULL OR e.is_pinned = ?2)
                   AND (?3 IS NULL OR e.kind = ?3)
                 ORDER BY bm25(entries_fts), e.last_used_at DESC
                 LIMIT ?4 OFFSET ?5",
            )?;

            let rows = stmt.query_map(
                params![fts_query, pinned_param, kind_param, limit, offset],
                row_to_summary,
            )?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            if !out.is_empty() {
                return Ok(out);
            }
        }

        // Substring fallback (e.g. URLs, symbols, or infix fragments not matched by FTS prefix)
        let like_pattern = format!("%{}%", escape_like(trimmed));
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, mime_type, kind, preview, byte_size, is_pinned,
                    pinned_at, created_at, last_used_at, use_count, source_app, thumb_path
             FROM entries
             WHERE (COALESCE(text_content, '') LIKE ?1 ESCAPE '\\' OR preview LIKE ?1 ESCAPE '\\')
               AND (?2 IS NULL OR is_pinned = ?2)
               AND (?3 IS NULL OR kind = ?3)
             ORDER BY last_used_at DESC, id DESC
             LIMIT ?4 OFFSET ?5",
        )?;

        let rows = stmt.query_map(
            params![like_pattern, pinned_param, kind_param, limit, offset],
            row_to_summary,
        )?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn list_full(&self, filter: &ListFilter) -> Result<Vec<ClipboardEntry>> {
        let limit = if filter.limit == 0 { 50 } else { filter.limit } as i64;
        let offset = filter.offset as i64;
        let pinned_param: Option<i64> = filter.pinned.map(|b| if b { 1 } else { 0 });
        let kind_param: Option<&str> = filter.kind.map(|k| k.as_str());

        let mut stmt = self.conn.prepare_cached(
            "SELECT id, content_hash, mime_type, kind, text_content, preview,
                    blob_path, thumb_path, byte_size, source_app, is_pinned,
                    pinned_at, created_at, last_used_at, use_count
             FROM entries
             WHERE (?1 IS NULL OR is_pinned = ?1)
               AND (?2 IS NULL OR kind = ?2)
             ORDER BY last_used_at DESC, id DESC
             LIMIT ?3 OFFSET ?4",
        )?;

        let rows = stmt.query_map(params![pinned_param, kind_param, limit, offset], row_to_entry)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn search_full(&self, query: &str, filter: &ListFilter) -> Result<Vec<ClipboardEntry>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return self.list_full(filter);
        }

        let limit = if filter.limit == 0 { 50 } else { filter.limit } as i64;
        let offset = filter.offset as i64;
        let pinned_param: Option<i64> = filter.pinned.map(|b| if b { 1 } else { 0 });
        let kind_param: Option<&str> = filter.kind.map(|k| k.as_str());

        if let Some(fts_query) = build_fts_query(trimmed) {
            let mut stmt = self.conn.prepare_cached(
                "SELECT e.id, e.content_hash, e.mime_type, e.kind, e.text_content, e.preview,
                        e.blob_path, e.thumb_path, e.byte_size, e.source_app, e.is_pinned,
                        e.pinned_at, e.created_at, e.last_used_at, e.use_count
                 FROM entries_fts f
                 JOIN entries e ON e.id = f.rowid
                 WHERE entries_fts MATCH ?1
                   AND (?2 IS NULL OR e.is_pinned = ?2)
                   AND (?3 IS NULL OR e.kind = ?3)
                 ORDER BY bm25(entries_fts), e.last_used_at DESC
                 LIMIT ?4 OFFSET ?5",
            )?;

            let rows = stmt.query_map(
                params![fts_query, pinned_param, kind_param, limit, offset],
                row_to_entry,
            )?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            if !out.is_empty() {
                return Ok(out);
            }
        }

        let like_pattern = format!("%{}%", escape_like(trimmed));
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, content_hash, mime_type, kind, text_content, preview,
                    blob_path, thumb_path, byte_size, source_app, is_pinned,
                    pinned_at, created_at, last_used_at, use_count
             FROM entries
             WHERE (COALESCE(text_content, '') LIKE ?1 ESCAPE '\\' OR preview LIKE ?1 ESCAPE '\\')
               AND (?2 IS NULL OR is_pinned = ?2)
               AND (?3 IS NULL OR kind = ?3)
             ORDER BY last_used_at DESC, id DESC
             LIMIT ?4 OFFSET ?5",
        )?;

        let rows = stmt.query_map(
            params![like_pattern, pinned_param, kind_param, limit, offset],
            row_to_entry,
        )?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn pin(&self, id: i64) -> Result<()> {
        let now = Utc::now().timestamp_millis();
        let changed = self.conn.execute(
            "UPDATE entries
             SET is_pinned = 1,
                 pinned_at = COALESCE(pinned_at, ?1)
             WHERE id = ?2",
            params![now, id],
        )?;
        if changed == 0 {
            return Err(ProClipError::NotFound(id));
        }
        Ok(())
    }

    pub fn unpin(&self, id: i64) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE entries
             SET is_pinned = 0,
                 pinned_at = NULL
             WHERE id = ?1",
            params![id],
        )?;
        if changed == 0 {
            return Err(ProClipError::NotFound(id));
        }
        self.prune_history()?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        let paths: Option<(Option<String>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT blob_path, thumb_path FROM entries WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((blob_path, thumb_path)) = paths else {
            return Err(ProClipError::NotFound(id));
        };
        self.conn
            .execute("DELETE FROM entries WHERE id = ?1", params![id])?;
        remove_entry_files(blob_path.as_deref(), thumb_path.as_deref());
        Ok(())
    }

    /// Clear temporary history while preserving pinned entries unless `include_pinned` is true.
    pub fn clear(&self, include_pinned: bool) -> Result<usize> {
        let query = if include_pinned {
            "SELECT blob_path, thumb_path FROM entries WHERE blob_path IS NOT NULL OR thumb_path IS NOT NULL"
        } else {
            "SELECT blob_path, thumb_path FROM entries WHERE is_pinned = 0 AND (blob_path IS NOT NULL OR thumb_path IS NOT NULL)"
        };
        let mut stmt = self.conn.prepare(query)?;
        let files: Vec<(Option<String>, Option<String>)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let deleted = if include_pinned {
            self.conn.execute("DELETE FROM entries", [])?
        } else {
            self.conn
                .execute("DELETE FROM entries WHERE is_pinned = 0", [])?
        };
        for (blob, thumb) in files {
            remove_entry_files(blob.as_deref(), thumb.as_deref());
        }
        Ok(deleted)
    }

    /// Enforce retention policies on unpinned temporary entries only.
    /// Pinned entries (`is_pinned = 1`) are never automatically expired.
    pub fn prune_history(&self) -> Result<usize> {
        let mut removed = 0usize;

        // 1. Max age retention
        if self.config.max_age_days > 0 {
            let cutoff_ms = Utc::now().timestamp_millis()
                - (self.config.max_age_days as i64 * 86_400_000);
            let mut stmt = self.conn.prepare(
                "SELECT id, blob_path, thumb_path FROM entries
                 WHERE is_pinned = 0 AND last_used_at < ?1",
            )?;
            let expired: Vec<(i64, Option<String>, Option<String>)> = stmt
                .query_map(params![cutoff_ms], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            for (id, blob, thumb) in expired {
                removed += self
                    .conn
                    .execute("DELETE FROM entries WHERE id = ?1", params![id])?;
                remove_entry_files(blob.as_deref(), thumb.as_deref());
            }
        }

        // 2. Max entry count retention
        if self.config.max_history_entries > 0 {
            let mut stmt = self.conn.prepare(
                "SELECT id, blob_path, thumb_path FROM entries
                 WHERE is_pinned = 0
                   AND id NOT IN (
                       SELECT id FROM entries
                       WHERE is_pinned = 0
                       ORDER BY last_used_at DESC, id DESC
                       LIMIT ?1
                   )",
            )?;
            let overflow: Vec<(i64, Option<String>, Option<String>)> = stmt
                .query_map(params![self.config.max_history_entries as i64], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            for (id, blob, thumb) in overflow {
                removed += self
                    .conn
                    .execute("DELETE FROM entries WHERE id = ?1", params![id])?;
                remove_entry_files(blob.as_deref(), thumb.as_deref());
            }
        }

        // 3. Max storage bytes retention (oldest unpinned entries first)
        if self.config.max_storage_bytes > 0 {
            let mut total_bytes: i64 = self.conn.query_row(
                "SELECT COALESCE(SUM(byte_size), 0) FROM entries WHERE is_pinned = 0",
                [],
                |row| row.get(0),
            )?;
            let limit = self.config.max_storage_bytes as i64;
            while total_bytes > limit {
                let oldest: Option<(i64, i64, Option<String>, Option<String>)> = self
                    .conn
                    .query_row(
                        "SELECT id, byte_size, blob_path, thumb_path FROM entries
                         WHERE is_pinned = 0
                         ORDER BY last_used_at ASC, id ASC
                         LIMIT 1",
                        [],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                    )
                    .optional()?;
                match oldest {
                    Some((id, sz, blob, thumb)) => {
                        self.conn
                            .execute("DELETE FROM entries WHERE id = ?1", params![id])?;
                        remove_entry_files(blob.as_deref(), thumb.as_deref());
                        total_bytes -= sz;
                        removed += 1;
                    }
                    None => break,
                }
            }
        }

        Ok(removed)
    }

    pub fn stats(&self) -> Result<StoreStats> {
        let temporary_count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM entries WHERE is_pinned = 0",
            [],
            |row| row.get(0),
        )?;
        let pinned_count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM entries WHERE is_pinned = 1",
            [],
            |row| row.get(0),
        )?;
        let total_bytes: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(byte_size), 0) FROM entries",
            [],
            |row| row.get(0),
        )?;
        let private_mode = self.is_private_mode()?;

        Ok(StoreStats {
            temporary_count,
            pinned_count,
            total_bytes,
            private_mode,
        })
    }

    // -------------------------------------------------------------------------
    // Deterministic text expansions (Step 11)
    // -------------------------------------------------------------------------

    pub fn add_expansion(&self, trigger: &str, replacement: &str) -> Result<Expansion> {
        let trigger = trigger.trim();
        if trigger.is_empty() {
            return Err(ProClipError::InvalidInput(
                "expansion trigger cannot be empty".to_string(),
            ));
        }
        if replacement.is_empty() {
            return Err(ProClipError::InvalidInput(
                "expansion replacement cannot be empty".to_string(),
            ));
        }
        let now = Utc::now().timestamp_millis();
        self.conn.execute(
            "INSERT INTO expansions (trigger, replacement, enabled, created_at, updated_at)
             VALUES (?1, ?2, 1, ?3, ?3)
             ON CONFLICT(trigger) DO UPDATE SET
                 replacement = excluded.replacement,
                 enabled = 1,
                 updated_at = excluded.updated_at",
            params![trigger, replacement, now],
        )?;
        self.get_expansion(trigger)
    }

    pub fn get_expansion(&self, trigger: &str) -> Result<Expansion> {
        self.conn
            .query_row(
                "SELECT id, trigger, replacement, enabled, created_at, updated_at
                 FROM expansions
                 WHERE trigger = ?1",
                params![trigger.trim()],
                row_to_expansion,
            )
            .optional()?
            .ok_or_else(|| ProClipError::InvalidInput(format!("expansion '{trigger}' not found")))
    }

    pub fn list_expansions(&self, only_enabled: bool) -> Result<Vec<Expansion>> {
        let sql = if only_enabled {
            "SELECT id, trigger, replacement, enabled, created_at, updated_at
             FROM expansions WHERE enabled = 1 ORDER BY trigger ASC"
        } else {
            "SELECT id, trigger, replacement, enabled, created_at, updated_at
             FROM expansions ORDER BY trigger ASC"
        };
        let mut stmt = self.conn.prepare_cached(sql)?;
        let rows = stmt.query_map([], row_to_expansion)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn set_expansion_enabled(&self, trigger: &str, enabled: bool) -> Result<Expansion> {
        let now = Utc::now().timestamp_millis();
        let changed = self.conn.execute(
            "UPDATE expansions SET enabled = ?1, updated_at = ?2 WHERE trigger = ?3",
            params![if enabled { 1 } else { 0 }, now, trigger.trim()],
        )?;
        if changed == 0 {
            return Err(ProClipError::InvalidInput(format!(
                "expansion '{trigger}' not found"
            )));
        }
        self.get_expansion(trigger)
    }

    pub fn remove_expansion(&self, trigger: &str) -> Result<()> {
        let changed = self.conn.execute(
            "DELETE FROM expansions WHERE trigger = ?1",
            params![trigger.trim()],
        )?;
        if changed == 0 {
            return Err(ProClipError::InvalidInput(format!(
                "expansion '{trigger}' not found"
            )));
        }
        Ok(())
    }
}

fn row_to_expansion(row: &Row<'_>) -> rusqlite::Result<Expansion> {
    let enabled: i64 = row.get(3)?;
    Ok(Expansion {
        id: row.get(0)?,
        trigger: row.get(1)?,
        replacement: row.get(2)?,
        enabled: enabled != 0,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

pub fn compute_hash(mime_type: &str, bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(mime_type.as_bytes());
    hasher.update(b"\0");
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn make_preview(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let preview: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{preview}…")
    } else {
        preview
    }
}

fn mime_extension(mime_type: &str) -> &'static str {
    let lower = mime_type.to_ascii_lowercase();
    if lower.starts_with("image/png") {
        "png"
    } else if lower.starts_with("image/jpeg") || lower.starts_with("image/jpg") {
        "jpg"
    } else if lower.starts_with("image/gif") {
        "gif"
    } else if lower.starts_with("image/webp") {
        "webp"
    } else {
        "bin"
    }
}

fn generate_thumbnail(
    bytes: &[u8],
    thumbs_dir: &Path,
    content_hash: &str,
) -> (Option<(u32, u32)>, Option<String>) {
    let Ok(img) = image::load_from_memory(bytes) else {
        return (None, None);
    };
    let dims = (img.width(), img.height());
    let thumb = img.thumbnail(128, 128);
    let thumb_file = thumbs_dir.join(format!("{content_hash}.png"));
    if thumb.save(&thumb_file).is_ok() {
        (Some(dims), Some(thumb_file.to_string_lossy().into_owned()))
    } else {
        (Some(dims), None)
    }
}

fn format_blob_preview(kind: EntryKind, dims: Option<(u32, u32)>, byte_len: usize) -> String {
    let label = match kind {
        EntryKind::Gif => "GIF",
        EntryKind::Image => "Image",
        _ => "Binary",
    };
    let size_str = if byte_len >= 1024 * 1024 {
        format!("{:.1} MB", byte_len as f64 / (1024.0 * 1024.0))
    } else if byte_len >= 1024 {
        format!("{:.1} KB", byte_len as f64 / 1024.0)
    } else {
        format!("{byte_len} B")
    };
    match dims {
        Some((w, h)) => format!("[{label} {w}x{h} · {size_str}]"),
        None => format!("[{label} · {size_str}]"),
    }
}

fn remove_entry_files(blob_path: Option<&str>, thumb_path: Option<&str>) {
    if let Some(p) = blob_path {
        let _ = fs::remove_file(p);
    }
    if let Some(p) = thumb_path {
        let _ = fs::remove_file(p);
    }
}

fn build_fts_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split_whitespace()
        .filter_map(|word| {
            let cleaned: String = word
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if cleaned.is_empty() {
                None
            } else {
                Some(format!("\"{}\"*", cleaned.replace('"', "")))
            }
        })
        .collect();

    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn row_to_summary(row: &Row<'_>) -> rusqlite::Result<EntrySummary> {
    let kind_str: String = row.get(2)?;
    let kind = EntryKind::from_str(&kind_str).unwrap_or(EntryKind::Other);
    let is_pinned: i64 = row.get(5)?;
    Ok(EntrySummary {
        id: row.get(0)?,
        mime_type: row.get(1)?,
        kind,
        preview: row.get(3)?,
        byte_size: row.get(4)?,
        is_pinned: is_pinned != 0,
        pinned_at: row.get(6)?,
        created_at: row.get(7)?,
        last_used_at: row.get(8)?,
        use_count: row.get(9)?,
        source_app: row.get(10)?,
        thumb_path: row.get(11)?,
    })
}

fn row_to_entry(row: &Row<'_>) -> rusqlite::Result<ClipboardEntry> {
    let kind_str: String = row.get(3)?;
    let kind = EntryKind::from_str(&kind_str).unwrap_or(EntryKind::Other);
    let is_pinned: i64 = row.get(10)?;
    Ok(ClipboardEntry {
        id: row.get(0)?,
        content_hash: row.get(1)?,
        mime_type: row.get(2)?,
        kind,
        text_content: row.get(4)?,
        preview: row.get(5)?,
        blob_path: row.get(6)?,
        thumb_path: row.get(7)?,
        byte_size: row.get(8)?,
        source_app: row.get(9)?,
        is_pinned: is_pinned != 0,
        pinned_at: row.get(11)?,
        created_at: row.get(12)?,
        last_used_at: row.get(13)?,
        use_count: row.get(14)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_store(max_history: usize) -> Store {
        let cfg = Config {
            max_history_entries: max_history,
            max_storage_bytes: 0,
            max_age_days: 0,
            ..Config::default()
        };
        Store::open_in_memory(cfg).expect("open in-memory store")
    }

    #[test]
    fn dedup_updates_recency_without_duplicating() {
        let store = test_store(100);
        let first = store
            .insert_text("hello world", "text/plain;charset=utf-8", None)
            .unwrap();
        assert!(!first.deduplicated);

        let second = store
            .insert_text("hello world", "text/plain;charset=utf-8", None)
            .unwrap();
        assert!(second.deduplicated);
        assert_eq!(first.id, second.id);

        let entry = store.get_entry(first.id).unwrap();
        assert_eq!(entry.use_count, 2);
    }

    #[test]
    fn fts5_search_and_pin_isolation() {
        let store = test_store(2);
        let a = store
            .insert_text("https://github.com/pranav/proclip", "text/plain", None)
            .unwrap();
        store.pin(a.id).unwrap();

        let _b = store.insert_text("temporary one", "text/plain", None).unwrap();
        let _c = store.insert_text("temporary two", "text/plain", None).unwrap();
        let _d = store.insert_text("temporary three", "text/plain", None).unwrap();

        // Pinned entry survives pruning while temporary history is capped at 2
        let pinned = store
            .list(&ListFilter {
                pinned: Some(true),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(pinned.len(), 1);
        assert_eq!(pinned[0].id, a.id);

        let temp = store
            .list(&ListFilter {
                pinned: Some(false),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(temp.len(), 2);

        let hits = store
            .search(
                "github",
                &ListFilter {
                    pinned: Some(true),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, a.id);
    }

    #[test]
    fn blob_insert_thumbnail_and_delete_cleanup() {
        let tmp = std::env::temp_dir().join(format!(
            "proclip_test_blobs_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);

        let cfg = Config {
            max_history_entries: 100,
            max_storage_bytes: 0,
            max_age_days: 0,
            blobs_dir: Some(tmp.clone()),
            ..Config::default()
        };
        let store = Store::open_in_memory(cfg).unwrap();

        // Minimal 1x1 PNG generated in-memory
        let mut png_bytes = Vec::new();
        let img = image::DynamicImage::new_rgba8(2, 2);
        img.write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();

        let out1 = store.insert_blob(&png_bytes, "image/png", None).unwrap();
        assert!(!out1.deduplicated);

        let out2 = store.insert_blob(&png_bytes, "image/png", None).unwrap();
        assert!(out2.deduplicated);
        assert_eq!(out1.id, out2.id);

        let entry = store.get_entry(out1.id).unwrap();
        assert_eq!(entry.kind, EntryKind::Image);
        assert!(entry.preview.contains("Image 2x2"));
        let blob_path = entry.blob_path.as_ref().unwrap();
        let thumb_path = entry.thumb_path.as_ref().unwrap();
        assert!(Path::new(blob_path).exists());
        assert!(Path::new(thumb_path).exists());

        store.delete(out1.id).unwrap();
        assert!(!Path::new(blob_path).exists());
        assert!(!Path::new(thumb_path).exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn expansion_crud_lifecycle() {
        let store = test_store(100);
        let exp = store
            .add_expansion(";email", "pranav@example.com")
            .unwrap();
        assert_eq!(exp.trigger, ";email");
        assert_eq!(exp.replacement, "pranav@example.com");
        assert!(exp.enabled);

        let updated = store
            .add_expansion(";email", "new@example.com")
            .unwrap();
        assert_eq!(updated.replacement, "new@example.com");

        store.set_expansion_enabled(";email", false).unwrap();
        assert!(store.list_expansions(true).unwrap().is_empty());
        assert_eq!(store.list_expansions(false).unwrap().len(), 1);

        store.remove_expansion(";email").unwrap();
        assert!(store.list_expansions(false).unwrap().is_empty());
    }

    #[test]
    fn reopen_initialized_store_skips_ddl_and_checkpoints_cleanly() {
        let db_path = std::env::temp_dir().join(format!(
            "proclip_test_reopen_{}.db",
            std::process::id()
        ));
        let _ = fs::remove_file(&db_path);
        let _ = fs::remove_file(db_path.with_extension("db-wal"));
        let _ = fs::remove_file(db_path.with_extension("db-shm"));

        {
            let s1 = Store::open_path(&db_path, Config::default()).unwrap();
            s1.insert_text("fast boot check", "text/plain;charset=utf-8", None)
                .unwrap();
            s1.checkpoint();
        }

        let s2 = Store::open_path(&db_path, Config::default()).unwrap();
        let rows = s2.list(&ListFilter::default()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].preview, "fast boot check");

        drop(s2);
        let _ = fs::remove_file(&db_path);
        let _ = fs::remove_file(db_path.with_extension("db-wal"));
        let _ = fs::remove_file(db_path.with_extension("db-shm"));
    }

    #[test]
    fn touch_entry_moves_older_entry_to_top() {
        let store = test_store(100);
        let first = store
            .insert_text("first copied", "text/plain;charset=utf-8", None)
            .unwrap();
        let second = store
            .insert_text("second copied", "text/plain;charset=utf-8", None)
            .unwrap();
        let third = store
            .insert_text("third copied", "text/plain;charset=utf-8", None)
            .unwrap();

        let before = store.list(&ListFilter::default()).unwrap();
        assert_eq!(before.iter().map(|e| e.id).collect::<Vec<_>>(), vec![third.id, second.id, first.id]);

        store.touch_entry(first.id).unwrap();

        let after = store.list(&ListFilter::default()).unwrap();
        assert_eq!(after.iter().map(|e| e.id).collect::<Vec<_>>(), vec![first.id, third.id, second.id]);
        assert_eq!(store.get_entry(first.id).unwrap().use_count, 2);
    }
}
