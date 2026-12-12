// ZapFind — filesystem indexer (walk + store).
// SPDX-License-Identifier: Apache-2.0
//
//! First index: walk the filesystem once and record every file/folder name
//! into the SQLite store (plan §3.4, §4.3). Later runs re-walk and prune
//! entries whose file/folder disappeared while ZapFind was closed, so the
//! index never shows ghost files.
//!
//! # Safety — read-only by design
//! The indexer only *reads* directory listings and file metadata
//! (`std::fs::metadata`). It never writes, deletes, renames, or moves any
//! user file. The only writes in this module go to ZapFind's own SQLite
//! database via [`crate::store::Store`]. This is enforced by
//! `tests/safety.rs` (checksum comparison before/after indexing).

use crate::store::{FileEntry, Store};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Directory/file names skipped by default (plan §5.1).
/// Users can add/remove patterns in settings (Fase 1).
pub const DEFAULT_EXCLUDES: &[&str] = &[".git", "node_modules", ".cache", ".svn", "__pycache__"];

/// Result of one indexing run.
#[derive(Debug, Default, Clone)]
pub struct IndexStats {
    pub files: u64,
    pub dirs: u64,
    pub skipped: u64,
    pub errors: u64,
    /// Entries whose file/folder was gone and were pruned from the index.
    pub pruned: u64,
    pub duration: Duration,
}

impl IndexStats {
    pub fn total(&self) -> u64 {
        self.files + self.dirs
    }
}

fn is_excluded(name: &str, extra: &[String]) -> bool {
    DEFAULT_EXCLUDES.contains(&name) || extra.iter().any(|e| e == name)
}

fn entry_from_metadata(path: &Path, size: u64, modified: i64, is_dir: bool) -> FileEntry {
    FileEntry::new(path, size, modified, is_dir)
}

fn modified_secs(md: &std::fs::Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Build a [`FileEntry`] for one path by reading its metadata only.
/// Returns `None` for hidden files, excluded names, and unreadable paths.
/// Never writes anything.
pub fn entry_from_path(path: &Path) -> Option<FileEntry> {
    let name = path.file_name().and_then(|n| n.to_str())?;
    if name.starts_with('.') || is_excluded(name, &[]) {
        return None;
    }
    let md = std::fs::metadata(path).ok()?;
    Some(entry_from_metadata(
        path,
        md.len(),
        modified_secs(&md),
        md.is_dir(),
    ))
}

/// Batch size for streaming walks: entries are flushed to the store in
/// chunks of this many, so indexing never holds the whole file list in
/// memory (250k entries ≈ 25 MB as one `Vec` — that memory stays in the
/// process's heap arenas after the walk, inflating RSS long after the
/// first index finishes).
const WALK_BATCH_SIZE: usize = 10_000;

/// Walk `root` and hand each chunk of entries to `on_batch` as soon as
/// it is collected. Returns the run stats.
///
/// * Symlinks are NOT followed (avoids cycles).
/// * Hidden files are skipped by default in v1; excluded dirs are pruned.
/// * Unreadable entries are counted in `skipped`/`errors`, never fatal.
/// * `extra_excludes` are additional exact directory/file names to skip,
///   from the user's settings (on top of [`DEFAULT_EXCLUDES`]).
pub fn walk_streaming<F: FnMut(&[FileEntry])>(
    root: &Path,
    extra_excludes: &[String],
    mut on_batch: F,
) -> IndexStats {
    let started = Instant::now();
    let mut batch: Vec<FileEntry> = Vec::with_capacity(WALK_BATCH_SIZE);
    let mut stats = IndexStats::default();

    for result in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            // Prune excluded directories entirely (do not descend into them).
            if e.depth() > 0 && e.file_type().is_dir() {
                if let Some(name) = e.file_name().to_str() {
                    if is_excluded(name, extra_excludes) {
                        return false;
                    }
                }
            }
            true
        })
    {
        match result {
            Ok(entry) => {
                let path = entry.path();
                // Skip the root itself; skip hidden entries (dot-files).
                if entry.depth() == 0 {
                    continue;
                }
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name.starts_with('.') || is_excluded(name, extra_excludes) {
                        stats.skipped += 1;
                        continue;
                    }
                }
                match entry.metadata() {
                    Ok(md) => {
                        let is_dir = entry.file_type().is_dir();
                        if is_dir {
                            stats.dirs += 1;
                        } else {
                            stats.files += 1;
                        }
                        // walkdir::Metadata is not std::fs::Metadata, so
                        // pull the fields out here.
                        let modified = md
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0);
                        batch.push(entry_from_metadata(path, md.len(), modified, is_dir));
                        if batch.len() >= WALK_BATCH_SIZE {
                            on_batch(&batch);
                            batch.clear();
                        }
                    }
                    Err(_) => stats.errors += 1,
                }
            }
            Err(_) => stats.errors += 1,
        }
    }
    if !batch.is_empty() {
        on_batch(&batch);
    }

    stats.duration = started.elapsed();
    stats
}

/// Walk `root` with `walkdir` and collect entries.
pub fn walk_with_excludes(root: &Path, extra_excludes: &[String]) -> (Vec<FileEntry>, IndexStats) {
    let mut entries = Vec::new();
    let stats = walk_streaming(root, extra_excludes, |batch| {
        entries.extend_from_slice(batch);
    });
    (entries, stats)
}

/// Walk `root` with the default excludes.
pub fn walk(root: &Path) -> (Vec<FileEntry>, IndexStats) {
    walk_with_excludes(root, &[])
}

/// Full first-index run: walk `root`, storing entries in batches as the
/// walk proceeds, return stats. The store is never given the whole list
/// at once, so a 250k-file first index peaks at one 10k batch, not 25 MB.
pub fn index_into_store(root: &Path, store: &mut Store) -> Result<IndexStats, rusqlite::Error> {
    let started = Instant::now();
    let mut result: Result<(), rusqlite::Error> = Ok(());
    let mut stats = walk_streaming(root, &[], |batch| {
        if result.is_ok() {
            result = store.upsert_batch(batch);
        }
    });
    result?;
    stats.duration = started.elapsed();
    Ok(stats)
}

/// Index every root in `roots` into `store`, honouring the user's extra
/// excludes, then prune entries whose files disappeared while ZapFind was
/// closed. Records the completion time in the store (`last_indexed`).
/// Returns the combined stats. Stops early (without error) when `paused`
/// is set — the caller re-runs later to catch up.
pub fn index_roots(
    roots: &[PathBuf],
    extra_excludes: &[String],
    store: &mut Store,
    paused: &AtomicBool,
) -> Result<IndexStats, rusqlite::Error> {
    let mut combined = IndexStats::default();
    for root in roots {
        if paused.load(Ordering::Relaxed) {
            return Ok(combined);
        }
        let mut result: Result<(), rusqlite::Error> = Ok(());
        let stats = walk_streaming(root, extra_excludes, |batch| {
            if result.is_ok() {
                result = store.upsert_batch(batch);
            }
        });
        result?;
        combined.files += stats.files;
        combined.dirs += stats.dirs;
        combined.skipped += stats.skipped;
        combined.errors += stats.errors;
        combined.duration += stats.duration;
        combined.pruned += store.prune_missing(root)?;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    store.set_last_indexed(now)?;
    Ok(combined)
}

/// Canonical list of roots to index by default: the user's home directory.
/// (Fase 1: user-configurable roots in settings.)
pub fn default_roots() -> Vec<PathBuf> {
    match dirs::home_dir() {
        Some(home) => vec![home],
        None => vec![PathBuf::from(".")],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_excludes_are_pruned() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::create_dir_all(root.join("keep")).unwrap();
        std::fs::write(root.join("target/build.log"), b"x").unwrap();
        std::fs::write(root.join("keep/a.txt"), b"x").unwrap();
        let (entries, _) = walk_with_excludes(root, &["target".to_string()]);
        assert!(entries.iter().any(|e| e.path.ends_with("a.txt")));
        assert!(!entries.iter().any(|e| e.path.contains("target")));
    }

    #[test]
    fn index_roots_prunes_deleted_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().to_path_buf();
        std::fs::write(root.join("gone.txt"), b"x").unwrap();
        std::fs::write(root.join("stay.txt"), b"x").unwrap();
        let mut store = Store::open_in_memory().expect("store");
        let paused = AtomicBool::new(false);
        index_roots(std::slice::from_ref(&root), &[], &mut store, &paused).expect("first index");
        assert_eq!(store.count().expect("count"), 2);
        std::fs::remove_file(root.join("gone.txt")).unwrap();
        let stats = index_roots(std::slice::from_ref(&root), &[], &mut store, &paused)
            .expect("second index");
        assert_eq!(stats.pruned, 1);
        assert_eq!(store.count().expect("count"), 1);
        assert!(store.last_indexed().expect("last").is_some());
    }

    #[test]
    fn entry_from_path_skips_hidden_and_excluded() {
        let dir = tempfile::tempdir().expect("tempdir");
        let hidden = dir.path().join(".hidden.txt");
        std::fs::write(&hidden, b"x").unwrap();
        assert!(entry_from_path(&hidden).is_none());
        let visible = dir.path().join("visible.txt");
        std::fs::write(&visible, b"x").unwrap();
        assert!(entry_from_path(&visible).is_some());
    }

    #[test]
    fn missing_root_is_not_fatal() {
        // Checklist 7.2 #16 (unreadable folder): a root that cannot be
        // read must not crash indexing — it is counted as an error and
        // skipped. (This VM runs as root, so chmod 000 does not block
        // reads; a missing root exercises the same error path.)
        let dir = tempfile::tempdir().expect("tempdir");
        let missing = dir.path().join("does-not-exist");
        let (entries, stats) = walk(&missing);
        assert!(entries.is_empty());
        assert!(
            stats.errors >= 1,
            "a missing root must be counted as an error, got {stats:?}"
        );
        let mut store = Store::open_in_memory().expect("store");
        let stats = index_into_store(&missing, &mut store).expect("index missing root");
        assert_eq!(stats.files, 0);
        assert_eq!(store.count().expect("count"), 0);
    }
}
