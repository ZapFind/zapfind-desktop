// ZapFind — filesystem indexer (walk + store).
// SPDX-License-Identifier: Apache-2.0
//
//! First index: walk the filesystem once and record every file/folder name
//! into the SQLite store (plan §3.4, §4.3).
//!
//! # Safety — read-only by design
//! The indexer only *reads* directory listings and file metadata
//! (`std::fs::metadata`). It never writes, deletes, renames, or moves any
//! user file. The only writes in this module go to ZapFind's own SQLite
//! database via [`crate::store::Store`]. This is enforced by
//! `tests/safety.rs` (checksum comparison before/after indexing).

use crate::store::{FileEntry, Store};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
    pub duration: Duration,
}

impl IndexStats {
    pub fn total(&self) -> u64 {
        self.files + self.dirs
    }
}

fn is_excluded(name: &str) -> bool {
    DEFAULT_EXCLUDES.contains(&name)
}

/// Walk `root` with `walkdir` and collect entries.
///
/// * Symlinks are NOT followed (avoids cycles).
/// * Hidden files are skipped by default in v1; excluded dirs are pruned.
/// * Unreadable entries are counted in `skipped`/`errors`, never fatal.
pub fn walk(root: &Path) -> (Vec<FileEntry>, IndexStats) {
    let started = Instant::now();
    let mut entries = Vec::new();
    let mut stats = IndexStats::default();

    for result in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            // Prune excluded directories entirely (do not descend into them).
            if e.depth() > 0 && e.file_type().is_dir() {
                if let Some(name) = e.file_name().to_str() {
                    if is_excluded(name) {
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
                    if name.starts_with('.') {
                        stats.skipped += 1;
                        continue;
                    }
                }
                match entry.metadata() {
                    Ok(md) => {
                        let modified = md
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0);
                        let is_dir = entry.file_type().is_dir();
                        if is_dir {
                            stats.dirs += 1;
                        } else {
                            stats.files += 1;
                        }
                        entries.push(FileEntry::new(path, md.len(), modified, is_dir));
                    }
                    Err(_) => stats.errors += 1,
                }
            }
            Err(_) => stats.errors += 1,
        }
    }

    stats.duration = started.elapsed();
    (entries, stats)
}

/// Walk `root` with the `ignore` crate (respects `.gitignore` / `.ignore`
/// files). Used when the user wants ignore-file semantics; `walk()` above
/// is the default v1 walker.
pub fn walk_with_ignore(root: &Path) -> (Vec<FileEntry>, IndexStats) {
    let started = Instant::now();
    let mut entries = Vec::new();
    let mut stats = IndexStats::default();

    for result in ignore::WalkBuilder::new(root)
        .hidden(true)
        .follow_links(false)
        .build()
    {
        match result {
            Ok(entry) => {
                let path = entry.path();
                if entry.depth() == 0 {
                    continue;
                }
                match entry.metadata() {
                    Ok(md) => {
                        let modified = md
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0);
                        let is_dir = md.is_dir();
                        if is_dir {
                            stats.dirs += 1;
                        } else {
                            stats.files += 1;
                        }
                        entries.push(FileEntry::new(path, md.len(), modified, is_dir));
                    }
                    _ => stats.errors += 1,
                }
            }
            Err(_) => stats.errors += 1,
        }
    }

    stats.duration = started.elapsed();
    (entries, stats)
}

/// Full first-index run: walk `root`, store every entry, return stats.
/// `use_ignore` selects the `ignore`-crate walker instead of `walkdir`.
pub fn index_into_store(
    root: &Path,
    store: &mut Store,
    use_ignore: bool,
) -> Result<IndexStats, rusqlite::Error> {
    let (entries, mut stats) = if use_ignore {
        walk_with_ignore(root)
    } else {
        walk(root)
    };
    let store_started = Instant::now();
    store.upsert_batch(&entries)?;
    stats.duration += store_started.elapsed();
    Ok(stats)
}

/// Canonical list of roots to index by default: the user's home directory.
/// (Fase 1: user-configurable roots in settings.)
pub fn default_roots() -> Vec<PathBuf> {
    match dirs::home_dir() {
        Some(home) => vec![home],
        None => vec![PathBuf::from(".")],
    }
}
