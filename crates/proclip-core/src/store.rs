use crate::config::Config;
use crate::error::{ProClipError, Result};
use crate::model::{ClipboardEntry, EntryKind, EntrySummary, InsertOutcome, ListFilter, StoreStats};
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
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_millis(5000))?;
        conn.execute_batch(SCHEMA_SQL)?;
        Ok(Self { conn, config })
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

        let now = Utc::now().timestamp_millis();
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

        let mut stmt = self.conn.prepare(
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
            let mut stmt = self.conn.prepare(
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
        let mut stmt = self.conn.prepare(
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
        let changed = self
            .conn
            .execute("DELETE FROM entries WHERE id = ?1", params![id])?;
        if changed == 0 {
            return Err(ProClipError::NotFound(id));
        }
        Ok(())
    }

    /// Clear temporary history while preserving pinned entries unless `include_pinned` is true.
    pub fn clear(&self, include_pinned: bool) -> Result<usize> {
        let deleted = if include_pinned {
            self.conn.execute("DELETE FROM entries", [])?
        } else {
            self.conn
                .execute("DELETE FROM entries WHERE is_pinned = 0", [])?
        };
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
            removed += self.conn.execute(
                "DELETE FROM entries WHERE is_pinned = 0 AND last_used_at < ?1",
                params![cutoff_ms],
            )?;
        }

        // 2. Max entry count retention
        if self.config.max_history_entries > 0 {
            removed += self.conn.execute(
                "DELETE FROM entries
                 WHERE is_pinned = 0
                   AND id NOT IN (
                       SELECT id FROM entries
                       WHERE is_pinned = 0
                       ORDER BY last_used_at DESC, id DESC
                       LIMIT ?1
                   )",
                params![self.config.max_history_entries as i64],
            )?;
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
                let oldest: Option<(i64, i64)> = self
                    .conn
                    .query_row(
                        "SELECT id, byte_size FROM entries
                         WHERE is_pinned = 0
                         ORDER BY last_used_at ASC, id ASC
                         LIMIT 1",
                        [],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?;
                match oldest {
                    Some((id, sz)) => {
                        self.conn
                            .execute("DELETE FROM entries WHERE id = ?1", params![id])?;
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
}
