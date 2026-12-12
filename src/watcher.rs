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
//! * Linux: inotify — watch count is limited (default ~8,192); Fase 1 adds
//!   lazy watching / rescan fallback for very large folder trees.

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::path::Path;
use std::sync::mpsc::Receiver;

/// Start watching `roots`. Filesystem events arrive on the returned channel.
/// The watcher must be kept alive by the caller for events to keep flowing.
pub fn start_watching(
    roots: &[std::path::PathBuf],
) -> notify::Result<(RecommendedWatcher, Receiver<notify::Result<notify::Event>>)> {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = tx.send(res);
    })?;
    for root in roots {
        watcher.watch(Path::new(root), RecursiveMode::Recursive)?;
    }
    Ok((watcher, rx))
}
