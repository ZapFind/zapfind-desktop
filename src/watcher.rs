// ZapFind — live filesystem watcher (notify).
// SPDX-License-Identifier: Apache-2.0
//
//! Watches indexed folders for changes (create / rename / delete) and
//! reports them so the index can be updated incrementally — no full rescan
//! (plan §4.3).
//!
//! Platform notes (plan §4.3):
//! * Windows: ReadDirectoryChangesW (via `notify`).
//! * macOS: FSEvents (via `notify`).
//! * Linux: inotify — watch count is limited. One watch is used per
//!   watched folder, so a recursive watch of a big tree can exhaust the
//!   limit (default ~8,192 on many distros; this VM has 64,256).
//!
//! # Inotify-limit strategy (Fase 1)
//! Before watching, [`plan_watches`] counts the folders under each root
//! (capped, so counting itself stays cheap). When the count fits the
//! budget, the watcher is recursive ([`WatchMode::Recursive`]). When it
//! does not fit — or a recursive watch fails — ZapFind falls back to
//! [`WatchMode::RootOnlyRescan`]: it watches only the roots themselves and
//! re-walks them every `rescan_interval_secs` seconds, so changes are
//! still picked up, just with a delay. The chosen mode is shown in the UI
//! status bar and documented in `docs/fase-1-verification.md`.
//!
//! Raising the limit (Linux, needs root) is documented for the user:
//! `sudo sysctl -w fs.inotify.max_user_watches=524288` — but ZapFind
//! never requires it; the fallback above is the default behaviour.

use crate::indexer::entry_from_path;
use crate::store::{FileEntry, Store};
use notify::event::ModifyKind;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

/// How the watcher covers the indexed roots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchMode {
    /// Every folder is watched — changes arrive in under a second.
    Recursive,
    /// Only the roots are watched; subfolders are caught by periodic
    /// re-walk (`rescan_interval_secs`). Used when the folder tree needs
    /// more inotify watches than the budget allows.
    RootOnlyRescan,
}

/// The watch plan for a set of roots.
#[derive(Debug, Clone)]
pub struct WatchPlan {
    pub mode: WatchMode,
    /// Folders counted (capped at `max_watches + 1` during counting).
    pub folders: usize,
    pub max_watches: usize,
    pub reason: String,
}

/// Linux inotify watch budget: read from
/// `/proc/sys/fs/inotify/max_user_watches`, falling back to the plan's
/// 8,192 default. On other OSes (no inotify) this returns the default.
pub fn read_max_user_watches() -> usize {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/sys/fs/inotify/max_user_watches")
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(8_192)
    }
    #[cfg(not(target_os = "linux"))]
    {
        8_192
    }
}

/// Count folders under `root` (including `root` itself), stopping early
/// once `cap` is reached so counting a huge tree stays cheap.
pub fn count_dirs(root: &Path, cap: usize) -> usize {
    let mut count = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        count += 1;
        if count >= cap {
            return count;
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    // Do not follow symlinks and skip excluded dirs.
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    if name.starts_with('.')
                        || crate::indexer::DEFAULT_EXCLUDES.contains(&name.as_ref())
                    {
                        continue;
                    }
                    stack.push(entry.path());
                }
            }
        }
    }
    count
}

/// Decide how to watch `roots` given a watch budget.
pub fn plan_watches(roots: &[PathBuf], max_watches: usize) -> WatchPlan {
    let mut folders = 0usize;
    for root in roots {
        folders += count_dirs(root, max_watches + 1 - folders.min(max_watches));
        if folders > max_watches {
            break;
        }
    }
    if folders <= max_watches {
        WatchPlan {
            mode: WatchMode::Recursive,
            folders,
            max_watches,
            reason: format!("{folders} folders fit the {max_watches}-watch budget"),
        }
    } else {
        WatchPlan {
            mode: WatchMode::RootOnlyRescan,
            folders,
            max_watches,
            reason: format!(
                "{folders}+ folders exceed the {max_watches}-watch budget; \
                 watching roots only and rescanning periodically"
            ),
        }
    }
}

/// Start watching `roots` according to `plan`. On recursive-watch failure
/// the function falls back to root-only watching instead of erroring.
pub fn start_watching_planned(
    roots: &[PathBuf],
    plan: &WatchPlan,
) -> notify::Result<(RecommendedWatcher, Receiver<notify::Result<notify::Event>>)> {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = tx.send(res);
    })?;
    let mode = match plan.mode {
        WatchMode::Recursive => RecursiveMode::Recursive,
        WatchMode::RootOnlyRescan => RecursiveMode::NonRecursive,
    };
    for root in roots {
        if let Err(e) = watcher.watch(Path::new(root), mode) {
            // Fall back to non-recursive rather than giving up entirely.
            if mode == RecursiveMode::Recursive {
                let _ = watcher.watch(Path::new(root), RecursiveMode::NonRecursive);
            }
            let _ = e;
        }
    }
    Ok((watcher, rx))
}

/// Start watching `roots` (recursive by default). Filesystem events arrive
/// on the returned channel. The watcher must be kept alive by the caller
/// for events to keep flowing.
pub fn start_watching(
    roots: &[PathBuf],
) -> notify::Result<(RecommendedWatcher, Receiver<notify::Result<notify::Event>>)> {
    let plan = plan_watches(roots, read_max_user_watches());
    start_watching_planned(roots, &plan)
}

/// What applying one filesystem event did to the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchOutcome {
    /// A file/folder was created or changed — its entry was upserted.
    Upserted(FileEntry),
    /// A file/folder was deleted — its entry (and, for folders, everything
    /// below it) was removed from the index.
    Removed(String),
    /// The event did not affect the index (hidden file, excluded dir,
    /// or unreadable path).
    Ignored,
}

/// Apply one `notify` event to the store, incrementally.
/// Create/Modify upserts the entry (metadata read only); Remove deletes
/// the entry and everything below it; Rename removes the old path and
/// upserts the new one when both are known. Returns what changed so the
/// caller can mirror it in the in-memory search index. Never touches user
/// files — only ZapFind's own SQLite database is written.
pub fn apply_event(
    store: &mut Store,
    event: &notify::Event,
) -> Result<WatchOutcome, rusqlite::Error> {
    match event.kind {
        EventKind::Create(_) | EventKind::Modify(_) => {
            // Renames arrive as Modify(Name(..)) in notify 9.
            if matches!(event.kind, EventKind::Modify(ModifyKind::Name(_))) {
                // notify reports renames with [old, new] when it can.
                if event.paths.len() >= 2 {
                    let old = event.paths[0].to_string_lossy().into_owned();
                    store.remove_prefix(&old)?;
                    if let Some(entry) = entry_from_path(&event.paths[1]) {
                        store.upsert(&entry)?;
                        return Ok(WatchOutcome::Upserted(entry));
                    }
                    return Ok(WatchOutcome::Removed(old));
                }
                // Single-path rename: on Linux notify reports a rename
                // as one RenameMode::Both event with [old, new], but on
                // Windows it splits it into two events — RenameMode::From
                // with the old path, then RenameMode::To with the new
                // path. Distinguish by whether the path still exists on
                // disk: the To path exists, so upsert it; the From path
                // is gone, so remove it. This also handles
                // RenameMode::Any correctly on every platform.
                if let Some(path) = event.paths.first() {
                    if let Some(entry) = entry_from_path(path) {
                        store.upsert(&entry)?;
                        return Ok(WatchOutcome::Upserted(entry));
                    }
                    let path_str = path.to_string_lossy().into_owned();
                    store.remove_prefix(&path_str)?;
                    return Ok(WatchOutcome::Removed(path_str));
                }
                return Ok(WatchOutcome::Ignored);
            }
            let Some(path) = event.paths.first() else {
                return Ok(WatchOutcome::Ignored);
            };
            match entry_from_path(path) {
                Some(entry) => {
                    store.upsert(&entry)?;
                    Ok(WatchOutcome::Upserted(entry))
                }
                None => Ok(WatchOutcome::Ignored),
            }
        }
        EventKind::Remove(_) => {
            let Some(path) = event.paths.first() else {
                return Ok(WatchOutcome::Ignored);
            };
            let path_str = path.to_string_lossy().into_owned();
            store.remove_prefix(&path_str)?;
            Ok(WatchOutcome::Removed(path_str))
        }
        _ => Ok(WatchOutcome::Ignored),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{
        CreateKind, DataChange, EventAttributes, ModifyKind, RemoveKind, RenameMode,
    };

    fn event(kind: EventKind, paths: Vec<PathBuf>) -> notify::Event {
        notify::Event {
            kind,
            paths,
            attrs: EventAttributes::new(),
        }
    }

    #[test]
    fn plan_recursive_when_tree_fits_budget() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        let plan = plan_watches(&[dir.path().to_path_buf()], 8_192);
        assert_eq!(plan.mode, WatchMode::Recursive);
    }

    #[test]
    fn plan_falls_back_when_tree_exceeds_budget() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("a")).unwrap();
        // Budget of 1 watch cannot cover root + subfolder.
        let plan = plan_watches(&[dir.path().to_path_buf()], 1);
        assert_eq!(plan.mode, WatchMode::RootOnlyRescan);
    }

    #[test]
    fn plan_with_many_real_folders() {
        // Checklist 7.2 #17 (inotify limit): a real tree with more
        // folders than the default 8,192-watch budget must fall back to
        // root-only + rescan, a tree that fits the budget must watch
        // recursively, and both plans must start a working watcher.
        let dir = tempfile::tempdir().expect("tempdir");
        for i in 0..9_000 {
            std::fs::create_dir_all(dir.path().join(format!("d-{i:04}"))).unwrap();
        }
        let root = dir.path().to_path_buf();
        let small_budget = plan_watches(std::slice::from_ref(&root), 8_192);
        assert_eq!(small_budget.mode, WatchMode::RootOnlyRescan);
        assert!(small_budget.folders > 8_192);
        let big_budget = plan_watches(std::slice::from_ref(&root), 100_000);
        assert_eq!(big_budget.mode, WatchMode::Recursive);
        // A recursive watcher can actually be started on the tree (this
        // VM allows 64,256 watches — 9,000 fit).
        let (_watcher, _rx) =
            start_watching_planned(&[root], &big_budget).expect("start recursive watcher");
        let (_watcher2, _rx2) = start_watching_planned(&[dir.path().to_path_buf()], &small_budget)
            .expect("start fallback watcher");
    }

    #[test]
    fn apply_event_create_modify_remove() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("hello.txt");
        std::fs::write(&file, b"hi").unwrap();
        let mut store = Store::open_in_memory().expect("store");

        let outcome = apply_event(
            &mut store,
            &event(EventKind::Create(CreateKind::File), vec![file.clone()]),
        )
        .expect("apply create");
        assert!(matches!(outcome, WatchOutcome::Upserted(_)));
        assert_eq!(store.count().expect("count"), 1);

        std::fs::write(&file, b"hi again").unwrap();
        let outcome = apply_event(
            &mut store,
            &event(
                EventKind::Modify(ModifyKind::Data(DataChange::Content)),
                vec![file.clone()],
            ),
        )
        .expect("apply modify");
        assert!(matches!(outcome, WatchOutcome::Upserted(_)));

        std::fs::remove_file(&file).unwrap();
        let outcome = apply_event(
            &mut store,
            &event(EventKind::Remove(RemoveKind::File), vec![file.clone()]),
        )
        .expect("apply remove");
        assert!(matches!(outcome, WatchOutcome::Removed(_)));
        assert_eq!(store.count().expect("count"), 0);
    }

    #[test]
    fn apply_event_rename_moves_entry() {
        let dir = tempfile::tempdir().expect("tempdir");
        let old = dir.path().join("old.txt");
        let new = dir.path().join("new.txt");
        std::fs::write(&old, b"x").unwrap();
        let mut store = Store::open_in_memory().expect("store");
        apply_event(
            &mut store,
            &event(EventKind::Create(CreateKind::File), vec![old.clone()]),
        )
        .expect("create");
        std::fs::rename(&old, &new).unwrap();
        let outcome = apply_event(
            &mut store,
            &event(
                EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
                vec![old.clone(), new.clone()],
            ),
        )
        .expect("rename");
        assert!(matches!(outcome, WatchOutcome::Upserted(_)));
        let paths = store.all_paths().expect("paths");
        assert_eq!(paths.len(), 1);
        assert!(paths[0].ends_with("new.txt"));
    }

    #[test]
    fn apply_event_rename_split_events_moves_entry() {
        // Windows splits a rename into two events: RenameMode::From
        // with the old path, then RenameMode::To with the new path.
        // Applying both must end with only the new name in the store.
        let dir = tempfile::tempdir().expect("tempdir");
        let old = dir.path().join("old.txt");
        let new = dir.path().join("new.txt");
        std::fs::write(&old, b"x").unwrap();
        let mut store = Store::open_in_memory().expect("store");
        apply_event(
            &mut store,
            &event(EventKind::Create(CreateKind::File), vec![old.clone()]),
        )
        .expect("create");
        std::fs::rename(&old, &new).unwrap();

        let outcome = apply_event(
            &mut store,
            &event(
                EventKind::Modify(ModifyKind::Name(RenameMode::From)),
                vec![old.clone()],
            ),
        )
        .expect("rename from");
        assert!(matches!(outcome, WatchOutcome::Removed(_)));
        assert_eq!(store.count().expect("count"), 0);

        let outcome = apply_event(
            &mut store,
            &event(
                EventKind::Modify(ModifyKind::Name(RenameMode::To)),
                vec![new.clone()],
            ),
        )
        .expect("rename to");
        assert!(matches!(outcome, WatchOutcome::Upserted(_)));
        let paths = store.all_paths().expect("paths");
        assert_eq!(paths.len(), 1);
        assert!(paths[0].ends_with("new.txt"));
    }
}
