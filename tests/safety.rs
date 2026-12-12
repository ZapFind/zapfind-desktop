// ZapFind safety tests — the most important tests in the project.
// SPDX-License-Identifier: Apache-2.0
//
//! Plan §7.2 test #10: **no user file may change.** Indexing, searching and
//! opening must leave every user file byte-for-byte identical. These tests
//! checksum a fixture tree before and after indexing and fail on any change.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use zapfind_desktop::indexer;
use zapfind_desktop::store::Store;

/// Tiny FNV-1a hash — enough to detect any byte change in a fixture.
fn checksum(path: &Path) -> u64 {
    let bytes = std::fs::read(path).unwrap_or_default();
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn snapshot_tree(root: &Path) -> HashMap<PathBuf, u64> {
    let mut map = HashMap::new();
    for entry in walkdir::WalkDir::new(root).into_iter().flatten() {
        if entry.file_type().is_file() {
            map.insert(entry.path().to_path_buf(), checksum(entry.path()));
        }
    }
    map
}

fn fixture_tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("node_modules")).unwrap();
    std::fs::write(root.join("docs/report.pdf"), b"important report").unwrap();
    std::fs::write(root.join("docs/notes.txt"), b"do not touch").unwrap();
    std::fs::write(root.join(".git/config"), b"git config").unwrap();
    std::fs::write(root.join("node_modules/lib.js"), b"dependency").unwrap();
    dir
}

#[test]
fn indexing_never_modifies_user_files() {
    let dir = fixture_tree();
    let before = snapshot_tree(dir.path());

    let mut store = Store::open_in_memory().expect("in-memory store");
    let stats = indexer::index_into_store(dir.path(), &mut store, false).expect("index fixture");
    assert!(stats.files >= 2, "expected at least the 2 docs files");

    let after = snapshot_tree(dir.path());
    assert_eq!(before, after, "a user file changed during indexing");
}

#[test]
fn excluded_dirs_are_not_indexed() {
    let dir = fixture_tree();
    let mut store = Store::open_in_memory().expect("in-memory store");
    indexer::index_into_store(dir.path(), &mut store, false).expect("index fixture");
    let paths = store.all_paths().expect("all paths");
    assert!(paths.iter().any(|p| p.ends_with("report.pdf")));
    assert!(
        !paths.iter().any(|p| p.contains(".git")),
        ".git must be excluded"
    );
    assert!(
        !paths.iter().any(|p| p.contains("node_modules")),
        "node_modules must be excluded"
    );
}

#[test]
fn store_roundtrip() {
    let store = Store::open_in_memory().expect("in-memory store");
    let entry = zapfind_desktop::store::FileEntry {
        path: "/tmp/report.pdf".to_string(),
        name: "report.pdf".to_string(),
        size: 42,
        modified: 0,
        is_dir: false,
    };
    store.upsert(&entry).expect("upsert");
    assert_eq!(store.count().expect("count"), 1);
    assert_eq!(store.all_paths().expect("paths")[0], "/tmp/report.pdf");
}
