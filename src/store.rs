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
pub const SCHEMA_VERSION: i64 = 2;

/// SQLite-backed index store.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open (or create) the index database at `path`. Creates parent dirs.
    pub fn open(path: &Path) -> Result<Self, rusqlite::Error> {
        Self::open_with_rebuild(path).map(|(store, _)| store)
    }

    /// Open the index, rebuilding it when the file is corrupt or in an
    /// old format. Returns the store and whether a rebuild happened (the
    /// caller shows that to the user — the index is only a cache, never
    /// user data). Deleting the database only removes ZapFind's own file.
    pub fn open_with_rebuild(path: &Path) -> Result<(Self, bool), rusqlite::Error> {
        match Self::try_open(path) {
            Ok(pair) => Ok(pair),
            Err(_) => {
                let _ = std::fs::remove_file(path);
                for suffix in ["-wal", "-shm", "-journal"] {
                    let mut owned = path.as_os_str().to_owned();
                    owned.push(suffix);
                    let _ = std::fs::remove_file(owned);
                }
                let (store, _) = Self::try_open(path)?;
                Ok((store, true))
            }
        }
    }

    /// Open and validate: `count()` proves the file is readable, because
    /// a corrupt database can open fine and only fail on first use.
    fn try_open(path: &Path) -> Result<(Self, bool), rusqlite::Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(path)?;
        // Small page cache (256 pages ≈ 1 MB instead of the 2 MB
        // default): the index is read once sequentially at startup,
        // so a large cache buys nothing and only costs memory.
        conn.execute_batch("PRAGMA cache_size = 256;")?;
        let store = Self { conn };
        let rebuilt = store.init_schema()?;
        store.count()?;
        Ok((store, rebuilt))
    }

    /// In-memory database (tests and benchmarks).
    pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA cache_size = 256;")?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    /// Create the schema. Returns true when an old-format database was
    /// dropped and rebuilt (the index is a cache — losing it only means
    /// the next run re-walks, never lost user files).
    fn init_schema(&self) -> Result<bool, rusqlite::Error> {
        // Read the stored version first (0 = fresh database, no meta
        // table yet — the query simply fails and we create everything).
        let stored: i64 = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let mut rebuilt = false;
        if stored != 0 && stored != SCHEMA_VERSION {
            self.conn
                .execute_batch("DROP TABLE IF EXISTS files; DROP TABLE IF EXISTS meta;")?;
            rebuilt = true;
        }
        // No explicit indexes: `path` is UNIQUE (SQLite indexes it
        // automatically) and no query in the app filters by `name` —
        // search runs in memory. The Fase 1 indexes only made the
        // database bigger and indexing slower.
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
            );",
        )?;
        self.conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', ?1)",
            params![SCHEMA_VERSION.to_string()],
        )?;
        Ok(rebuilt)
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

    /// All indexed entries (path + metadata), for loading the in-memory
    /// search index together with the size / modified time shown in the UI.
    pub fn all_entries(&self) -> Result<Vec<FileEntry>, rusqlite::Error> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, name, size, modified, is_dir FROM files ORDER BY path")?;
        let rows = stmt.query_map([], |row| {
            Ok(FileEntry {
                path: row.get(0)?,
                name: row.get(1)?,
                size: row.get::<_, i64>(2)? as u64,
                modified: row.get(3)?,
                is_dir: row.get(4)?,
            })
        })?;
        rows.collect()
    }

    /// Read a `meta` value (e.g. `last_indexed` Unix timestamp).
    pub fn get_meta(&self, key: &str) -> Result<Option<String>, rusqlite::Error> {
        let mut stmt = self.conn.prepare("SELECT value FROM meta WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    }

    /// Write a `meta` value. Only touches ZapFind's own database.
    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), rusqlite::Error> {
        self.conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    /// Unix timestamp (seconds) of the last completed index run, if any.
    pub fn last_indexed(&self) -> Result<Option<i64>, rusqlite::Error> {
        Ok(self.get_meta("last_indexed")?.and_then(|v| v.parse().ok()))
    }

    pub fn set_last_indexed(&self, unix_secs: i64) -> Result<(), rusqlite::Error> {
        self.set_meta("last_indexed", &unix_secs.to_string())
    }

    /// Delete an entry and every entry below it (used when a watched folder
    /// is deleted). Only touches ZapFind's own database.
    /// Component-wise prefix check: on Windows paths use `\`, so a SQL
    /// LIKE "{prefix}/%" never matches children ("prefix\child").
    pub fn remove_prefix(&self, prefix: &str) -> Result<(), rusqlite::Error> {
        let prefix_path = Path::new(prefix);
        for path in self.all_paths()? {
            if Path::new(&path).starts_with(prefix_path) {
                self.remove(&path)?;
            }
        }
        Ok(())
    }

    /// Delete indexed entries under `root` whose file/folder no longer
    /// exists on disk (changes that happened while ZapFind was closed —
    /// plan §4.3). Returns how many rows were removed. This only reads
    /// user files' existence and only writes ZapFind's own database.
    pub fn prune_missing(&self, root: &Path) -> Result<u64, rusqlite::Error> {
        let paths = self.all_paths()?;
        let mut missing: Vec<String> = Vec::new();
        for path in paths {
            // Component-wise prefix check: on Windows the separator is
            // `\`, so a string "{root}/" prefix never matches and
            // nothing was ever pruned there.
            if Path::new(&path).starts_with(root) && !Path::new(&path).exists() {
                missing.push(path);
            }
        }
        let removed = missing.len() as u64;
        for path in &missing {
            self.remove(path)?;
        }
        Ok(removed)
    }

    /// All indexed paths, for loading the in-memory search index.
    pub fn all_paths(&self) -> Result<Vec<String>, rusqlite::Error> {
        let mut stmt = self.conn.prepare("SELECT path FROM files ORDER BY path")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect()
    }

    /// Stream all indexed paths to `f`, one row at a time — no
    /// intermediate `Vec<String>`. The caller can push each path
    /// straight into its own storage, so loading the index never holds
    /// two copies of the data in memory at once.
    pub fn for_each_path<F: FnMut(String)>(&self, mut f: F) -> Result<(), rusqlite::Error> {
        let mut stmt = self.conn.prepare("SELECT path FROM files ORDER BY path")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            f(row?);
        }
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_prefix_removes_folder_and_children() {
        let store = Store::open_in_memory().expect("store");
        for path in [
            "/x/folder/a.txt",
            "/x/folder/sub/b.txt",
            "/x/other/c.txt",
            // A sibling whose name merely starts with the prefix must stay.
            "/x/folder2/d.txt",
        ] {
            store
                .upsert(&FileEntry::new(Path::new(path), 1, 0, false))
                .expect("upsert");
        }
        store.remove_prefix("/x/folder").expect("remove prefix");
        assert_eq!(store.count().expect("count"), 2);
        let paths = store.all_paths().expect("paths");
        assert!(paths.iter().any(|p| p.ends_with("other/c.txt")));
        assert!(paths.iter().any(|p| p.ends_with("folder2/d.txt")));
    }

    #[test]
    fn prune_missing_removes_deleted_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::write(root.join("gone.txt"), b"x").unwrap();
        std::fs::write(root.join("stay.txt"), b"x").unwrap();
        let store = Store::open_in_memory().expect("store");
        for name in ["gone.txt", "stay.txt"] {
            let entry = crate::indexer::entry_from_path(&root.join(name)).expect("entry");
            store.upsert(&entry).expect("upsert");
        }
        assert_eq!(store.count().expect("count"), 2);
        std::fs::remove_file(root.join("gone.txt")).unwrap();
        assert_eq!(store.prune_missing(root).expect("prune"), 1);
        assert_eq!(store.count().expect("count"), 1);
        assert!(store
            .all_paths()
            .expect("paths")
            .iter()
            .any(|p| p.ends_with("stay.txt")));
    }

    #[test]
    fn corrupt_database_is_rebuilt() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("zapfind.db");
        std::fs::write(&path, b"this is not a sqlite database at all").unwrap();
        let (store, rebuilt) = Store::open_with_rebuild(&path).expect("rebuild corrupt db");
        assert!(rebuilt, "a corrupt database must be reported as rebuilt");
        assert_eq!(store.count().expect("count"), 0);
        // The rebuilt store is usable.
        store
            .upsert(&FileEntry::new(Path::new("/x/a.txt"), 1, 0, false))
            .expect("upsert after rebuild");
        assert_eq!(store.count().expect("count"), 1);
    }

    #[test]
    fn old_schema_version_is_rebuilt() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("zapfind.db");
        // Simulate a Fase 1 (schema version 1) database, indexes included.
        {
            let conn = Connection::open(&path).expect("open v1 db");
            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE files (
                    id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL,
                    name TEXT NOT NULL, size INTEGER NOT NULL,
                    modified INTEGER NOT NULL, is_dir INTEGER NOT NULL);
                 CREATE INDEX idx_files_name ON files(name);
                 CREATE INDEX idx_files_path ON files(path);
                 INSERT INTO meta VALUES ('schema_version', '1');
                 INSERT INTO files (path, name, size, modified, is_dir)
                 VALUES ('/old/file.txt', 'file.txt', 3, 0, 0);",
            )
            .expect("build v1 db");
        }
        let (store, rebuilt) = Store::open_with_rebuild(&path).expect("rebuild v1 db");
        assert!(rebuilt, "an old schema version must trigger a rebuild");
        assert_eq!(store.count().expect("count"), 0, "old rows must be gone");
        assert_eq!(
            store.get_meta("schema_version").expect("meta"),
            Some(SCHEMA_VERSION.to_string())
        );
    }

    #[test]
    fn current_schema_opens_without_rebuild() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("zapfind.db");
        let (store, rebuilt) = Store::open_with_rebuild(&path).expect("open fresh db");
        assert!(!rebuilt, "a fresh database is not a rebuild");
        store
            .upsert(&FileEntry::new(Path::new("/x/a.txt"), 1, 0, false))
            .expect("upsert");
        drop(store);
        let (store, rebuilt) = Store::open_with_rebuild(&path).expect("reopen");
        assert!(!rebuilt, "reopening a current database must not rebuild");
        assert_eq!(store.count().expect("count"), 1);
    }
}
