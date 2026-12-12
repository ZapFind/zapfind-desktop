// ZapFind — local index storage (SQLite + in-memory).
// SPDX-License-Identifier: Apache-2.0
//
//! The index lives in two layers (plan §4.5):
//! * SQLite (`zapfind.db`) for persistence — so startup does not re-walk.
//! * In-memory `Vec<String>` for live search — SQL is too slow per keystroke.
//!
//! The index stores file **names and paths only** — never file contents.

use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

/// One indexed file or folder: name + path + metadata. No contents, ever.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified: i64,
    pub is_dir: bool,
}

impl FileEntry {
    pub fn new(path: &Path, size: u64, modified: i64, is_dir: bool) -> Self {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            path: path.to_string_lossy().into_owned(),
            name,
            size,
            modified,
            is_dir,
        }
    }
}

/// Current index format version. Bump when the schema changes (see
/// `docs/index-format.md`); old databases are rebuilt from scratch.
pub const SCHEMA_VERSION: i64 = 1;

/// SQLite-backed index store.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open (or create) the index database at `path`. Creates parent dirs.
    pub fn open(path: &Path) -> Result<Self, rusqlite::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(path)?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    /// In-memory database (tests and benchmarks).
    pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
        let conn = Connection::open_in_memory()?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<(), rusqlite::Error> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS files (
                id       INTEGER PRIMARY KEY,
                path     TEXT UNIQUE NOT NULL,
                name     TEXT NOT NULL,
                size     INTEGER NOT NULL,
                modified INTEGER NOT NULL,
                is_dir   INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_files_name ON files(name);
            CREATE INDEX IF NOT EXISTS idx_files_path ON files(path);",
        )?;
        self.conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', ?1)",
            params![SCHEMA_VERSION.to_string()],
        )?;
        Ok(())
    }

    /// Insert or replace one entry. This is the ONLY write ZapFind ever does
    /// to the index — user files are never touched.
    pub fn upsert(&self, entry: &FileEntry) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT INTO files (path, name, size, modified, is_dir)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(path) DO UPDATE SET
               name = excluded.name,
               size = excluded.size,
               modified = excluded.modified,
               is_dir = excluded.is_dir",
            // rusqlite has no ToSql for u64 — store sizes as i64.
            params![
                entry.path,
                entry.name,
                entry.size as i64,
                entry.modified,
                entry.is_dir
            ],
        )?;
        Ok(())
    }

    /// Insert many entries in a single transaction (used by the indexer).
    pub fn upsert_batch(&mut self, entries: &[FileEntry]) -> Result<(), rusqlite::Error> {
        let tx = self.conn.transaction()?;
        for entry in entries {
            tx.execute(
                "INSERT INTO files (path, name, size, modified, is_dir)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(path) DO UPDATE SET
                   name = excluded.name,
                   size = excluded.size,
                   modified = excluded.modified,
                   is_dir = excluded.is_dir",
                params![
                    entry.path,
                    entry.name,
                    entry.size as i64,
                    entry.modified,
                    entry.is_dir
                ],
            )?;
        }
        tx.commit()
    }

    pub fn count(&self) -> Result<i64, rusqlite::Error> {
        self.conn
            .query_row("SELECT COUNT(*) FROM files", [], |row| row.get(0))
    }

    /// All indexed paths, for loading the in-memory search index.
    pub fn all_paths(&self) -> Result<Vec<String>, rusqlite::Error> {
        let mut stmt = self.conn.prepare("SELECT path FROM files ORDER BY path")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect()
    }

    pub fn remove(&self, path: &str) -> Result<(), rusqlite::Error> {
        self.conn
            .execute("DELETE FROM files WHERE path = ?1", params![path])?;
        Ok(())
    }

    /// Drop every indexed row (used when the index is rebuilt, never on
    /// user files — this only touches ZapFind's own database).
    pub fn clear(&self) -> Result<(), rusqlite::Error> {
        self.conn.execute("DELETE FROM files", [])?;
        Ok(())
    }
}

/// Default location of the index database, per OS (plan §4.5):
/// Windows `%APPDATA%/ZapFind/zapfind.db`,
/// macOS `~/Library/Application Support/ZapFind/zapfind.db`,
/// Linux `~/.local/share/zapfind/zapfind.db`.
pub fn default_db_path() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("ZapFind").join("zapfind.db")
}
