// ZapFind benchmark harness (Fase 0, plan §7.1).
// SPDX-License-Identifier: Apache-2.0
//
//! Measures, never claims:
//!   1. first-index time  — walk + store a generated dataset into SQLite
//!   2. startup time      — open the DB and load all paths into memory
//!   3. search latency    — keystroke-to-results for typical queries
//!
//! Datasets (plan §7.1): A ~10k files, B ~250k files, C ~1M files.
//! Default run uses a small dataset (1,000 files) so it finishes quickly
//! on a dev machine; pass a size as the first argument for bigger runs.
//!
//! All test files are created under the OS temp dir and deleted afterwards.
//! The harness never touches the user's real files.

use std::path::PathBuf;
use std::time::{Duration, Instant};
use zapfind_desktop::indexer;
use zapfind_desktop::search::SearchEngine;
use zapfind_desktop::store::Store;

fn make_dataset(dir: &PathBuf, count: usize) {
    std::fs::create_dir_all(dir).expect("create dataset dir");
    // Nested structure: 100 folders x (count/100) files, realistic names.
    let per_folder = (count / 100).max(1);
    for folder in 0..100 {
        let sub = dir.join(format!("folder-{folder:03}"));
        std::fs::create_dir_all(&sub).expect("create dataset subdir");
        for i in 0..per_folder {
            let name = match i % 5 {
                0 => format!("report-{i:04}.pdf"),
                1 => format!("photo-{i:04}.jpg"),
                2 => format!("notes-{i:04}.txt"),
                3 => format!("invoice-{i:04}.xlsx"),
                _ => format!("document-{i:04}.docx"),
            };
            std::fs::write(sub.join(name), b"bench fixture").expect("write dataset file");
        }
    }
}

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort();
    values[values.len() / 2]
}

/// Size of the SQLite index file on disk.
fn db_size(path: &PathBuf) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Resident memory of this process in KiB (Linux only, 0 elsewhere).
fn rss_kib() -> u64 {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmRSS:"))
                    .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
            })
            .unwrap_or(0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        0
    }
}

fn main() {
    let count: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(1_000);
    let queries = ["rep", "report-0042", "photo", "invoice-0007", "zzzqqq"];

    // Dataset location: override with ZAPFIND_BENCH_BASE when /tmp is too
    // small (it is a 512 MB tmpfs on this VM — 250k files need ~1 GB of
    // tmpfs pages). Default stays the OS temp dir.
    let base = match std::env::var("ZAPFIND_BENCH_BASE") {
        Ok(dir) => PathBuf::from(dir).join(format!("zapfind-bench-{}", std::process::id())),
        Err(_) => std::env::temp_dir().join(format!("zapfind-bench-{}", std::process::id())),
    };
    // Reuse an existing dataset when ZAPFIND_BENCH_DATASET is set (used
    // for the 250k dataset: creating 250k files in one fast Rust loop hits
    // this VM's write-rate limit with EPERM, while a slower shell loop
    // succeeds — the dataset is then created externally and reused here).
    // In that case the dataset is NOT deleted at the end.
    let (dataset, reuse_dataset) = match std::env::var("ZAPFIND_BENCH_DATASET") {
        Ok(dir) => (PathBuf::from(dir), true),
        Err(_) => (base.join("dataset"), false),
    };
    let db_path = base.join("zapfind.db");

    println!("ZapFind bench — dataset: {count} files in {dataset:?}");
    if !reuse_dataset {
        make_dataset(&dataset, count);
    }

    // 1. First index: walk + store.
    let t0 = Instant::now();
    let mut store = Store::open(&db_path).expect("open bench db");
    let stats =
        indexer::index_into_store(&dataset, &mut store, false).expect("index bench dataset");
    let index_time = t0.elapsed();
    println!(
        "first-index : {:?} ({} files, {} dirs, {} errors)",
        index_time, stats.files, stats.dirs, stats.errors
    );

    // 2. Startup: open DB + load all paths into the search engine.
    drop(store);
    let t0 = Instant::now();
    let store = Store::open(&db_path).expect("reopen bench db");
    let paths = store.all_paths().expect("load paths");
    let engine = SearchEngine::new(paths);
    let startup_time = t0.elapsed();
    println!(
        "startup     : {:?} ({} paths loaded into memory)",
        startup_time,
        engine.len()
    );

    // 3. Search latency: median over repeated runs per query.
    for q in queries {
        let mut runs = Vec::new();
        let mut hits = 0;
        for _ in 0..21 {
            let t0 = Instant::now();
            let found = engine.search_substring(q, 100);
            runs.push(t0.elapsed());
            hits = found.len();
        }
        println!(
            "search {q:?}: median {:?} ({} hits, substring)",
            median(runs),
            hits
        );
    }
    // One fuzzy run for comparison.
    let mut runs = Vec::new();
    for _ in 0..21 {
        let t0 = Instant::now();
        let _ = engine.search("rpt", 100);
        runs.push(t0.elapsed());
    }
    println!("search \"rpt\": median {:?} (fuzzy)", median(runs));

    // 4. Memory + index size (Linux: VmRSS from /proc/self/status).
    println!("db size     : {} bytes", db_size(&db_path));
    println!(
        "rss         : {} KiB (process, after loading index)",
        rss_kib()
    );

    // Targets (plan §7.1) — for reference, not a pass/fail gate in Fase 0.
    println!("targets     : first-index 250k files ~1-3 min; startup <= 500 ms; search < 50 ms");

    // Cleanup: the harness deletes everything it created (a reused
    // dataset is left alone — the caller owns it).
    drop(store);
    if reuse_dataset {
        std::fs::remove_file(&db_path).ok();
        println!("kept reused dataset {dataset:?}");
    } else {
        std::fs::remove_dir_all(&base).ok();
        println!("cleaned up {base:?}");
    }
}
