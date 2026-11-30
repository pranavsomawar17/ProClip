-- ProClip SQLite schema (WAL + FTS5)
-- Forward-compatible with image/GIF blobs (Steps 7-8) and text expansions (Future).

CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

INSERT OR IGNORE INTO meta (key, value) VALUES ('schema_version', '1');
INSERT OR IGNORE INTO meta (key, value) VALUES ('private_mode', '0');

CREATE TABLE IF NOT EXISTS entries (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    content_hash TEXT    NOT NULL UNIQUE,
    mime_type    TEXT    NOT NULL,
    kind         TEXT    NOT NULL CHECK (kind IN ('text', 'html', 'image', 'gif', 'other')),
    text_content TEXT,
    preview      TEXT    NOT NULL,
    blob_path    TEXT,
    thumb_path   TEXT,
    byte_size    INTEGER NOT NULL,
    source_app   TEXT,
    is_pinned    INTEGER NOT NULL DEFAULT 0 CHECK (is_pinned IN (0, 1)),
    pinned_at    INTEGER,
    created_at   INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    use_count    INTEGER NOT NULL DEFAULT 1
);

CREATE INDEX IF NOT EXISTS idx_entries_recent
    ON entries (is_pinned, last_used_at DESC, id DESC);

CREATE INDEX IF NOT EXISTS idx_entries_kind_recent
    ON entries (kind, last_used_at DESC, id DESC);

-- External-content FTS5 index synced with `entries`
CREATE VIRTUAL TABLE IF NOT EXISTS entries_fts USING fts5(
    text_content,
    preview,
    content='entries',
    content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER IF NOT EXISTS entries_ai AFTER INSERT ON entries BEGIN
    INSERT INTO entries_fts(rowid, text_content, preview)
    VALUES (new.id, COALESCE(new.text_content, ''), new.preview);
END;

CREATE TRIGGER IF NOT EXISTS entries_ad AFTER DELETE ON entries BEGIN
    INSERT INTO entries_fts(entries_fts, rowid, text_content, preview)
    VALUES ('delete', old.id, COALESCE(old.text_content, ''), old.preview);
END;

CREATE TRIGGER IF NOT EXISTS entries_au AFTER UPDATE OF text_content, preview ON entries BEGIN
    INSERT INTO entries_fts(entries_fts, rowid, text_content, preview)
    VALUES ('delete', old.id, COALESCE(old.text_content, ''), old.preview);
    INSERT INTO entries_fts(rowid, text_content, preview)
    VALUES (new.id, COALESCE(new.text_content, ''), new.preview);
END;

-- Future hook: deterministic text expansion shortcuts (e.g. ;name -> Pranav)
CREATE TABLE IF NOT EXISTS expansions (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    trigger     TEXT    NOT NULL UNIQUE,
    replacement TEXT    NOT NULL,
    enabled     INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
