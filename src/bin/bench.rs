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
    // ZAPFIND_BENCH_REUSE_DB=<path>: use this DB file and keep it
    // between runs. When it already exists, step 1 (first-index) is
    // skipped — the run then measures a warm startup (open the saved
    // DB, load the index) and the RSS of a process that never indexed,
    // which is what the real app does on a normal launch.
    let (db_path, reuse_db) = match std::env::var("ZAPFIND_BENCH_REUSE_DB") {
        Ok(path) => (PathBuf::from(path), true),
        Err(_) => (db_path, false),
    };

    println!("ZapFind bench — dataset: {count} files in {dataset:?}");
    if !reuse_dataset {
        make_dataset(&dataset, count);
    }

    // 1. First index: walk + store (skipped when reusing an existing db).
    let mut store;
    if reuse_db && db_path.exists() {
        println!("first-index : skipped (reused db {db_path:?})");
        store = Store::open(&db_path).expect("open bench db");
    } else {
        let t0 = Instant::now();
        store = Store::open(&db_path).expect("open bench db");
        let stats = indexer::index_into_store(&dataset, &mut store).expect("index bench dataset");
        let index_time = t0.elapsed();
        println!(
            "first-index : {:?} ({} files, {} dirs, {} errors)",
            index_time, stats.files, stats.dirs, stats.errors
        );
    }

    // 2. Startup: open DB + load all paths into the search engine.
    // The paths are streamed straight into the engine's arena (no
    // intermediate Vec<String>), which is how the app loads on a
    // normal launch — the measured RSS is the engine's steady state.
    drop(store);
    let t0 = Instant::now();
    let store = Store::open(&db_path).expect("reopen bench db");
    let mut engine = SearchEngine::new(Vec::new());
    store
        .for_each_path(|p| engine.push_path(p))
        .expect("load paths");
    engine.shrink_to_fit();
    let startup_time = t0.elapsed();
    println!(
        "startup     : {:?} ({} paths loaded into memory)",
        startup_time,
        engine.len()
    );

    // 3. Search latency: median over repeated runs per query.
    // Substring queries are independent. The fuzzy queries below are
    // seven DIFFERENT queries so they cover different match counts
    // (from ~0 to ~100k matches at 250k files) — each run is a fresh
    // full scan; there is no incremental-match cache in the engine.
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
    // Fresh fuzzy searches: SEVEN DIFFERENT queries, one run each
    // (different match counts, see above).
    let fuzzy_queries = ["rpt", "pho", "inv", "doc", "nts", "rep", "por"];
    let mut fresh_runs = Vec::new();
    let mut fresh_hits = 0;
    for q in fuzzy_queries {
        let t0 = Instant::now();
        let found = engine.search(q, 100);
        fresh_runs.push(t0.elapsed());
        fresh_hits = found.len();
    }
    println!(
        "search fuzzy: median {:?} over {} fresh queries ({} hits on last, fuzzy)",
        median(fresh_runs),
        fuzzy_queries.len(),
        fresh_hits
    );
    // Diagnostic: fresh single runs for a 0-match and a 1-match query.
    // If these are fast while the high-match queries above are slow,
    // the cost scales with the number of matches (sorting), not with
    // the number of indexed files (scanning).
    for q in ["zzzqqq", "report-2495"] {
        let t0 = Instant::now();
        let found = engine.search(q, 100);
        println!(
            "search {q:?}: {:?} ({} hits, fuzzy, fresh, diagnostic)",
            t0.elapsed(),
            found.len()
        );
    }
    // Incremental typing: "r" -> "rp" -> "rpt". Every search is a fresh
    // parallel scan (there is no incremental-match cache), so each step
    // costs about the same as a fresh search.
    let mut r_runs = Vec::new();
    let mut rp_runs = Vec::new();
    let mut rpt_runs = Vec::new();
    for _ in 0..7 {
        let t0 = Instant::now();
        let _ = engine.search("r", 100);
        r_runs.push(t0.elapsed());
        let t0 = Instant::now();
        let _ = engine.search("rp", 100);
        rp_runs.push(t0.elapsed());
        let t0 = Instant::now();
        let _ = engine.search("rpt", 100);
        rpt_runs.push(t0.elapsed());
    }
    println!(
        "search \"r\": median {:?} (fuzzy, incremental typing, step 1)",
        median(r_runs)
    );
    println!(
        "search \"rp\": median {:?} (fuzzy, incremental typing, step 2)",
        median(rp_runs)
    );
    println!(
        "search \"rpt\": median {:?} (fuzzy, incremental typing, step 3)",
        median(rpt_runs)
    );

    // 4. Memory + index size (Linux: VmRSS from /proc/self/status).
    println!("db size     : {} bytes", db_size(&db_path));
    println!(
        "rss         : {} KiB (process, after loading index)",
        rss_kib()
    );

    // Targets (plan §7.1) — for reference, not a pass/fail gate in Fase 0.
    println!("targets     : first-index 250k files ~1-3 min; startup <= 500 ms; search < 50 ms");

    // Cleanup: the harness deletes everything it created (a reused
    // dataset is left alone — the caller owns it; a reused db is left
    // alone too, so the next run can skip the first-index step).
    drop(store);
    if reuse_db {
        println!("kept db {db_path:?}");
        if reuse_dataset {
            println!("kept reused dataset {dataset:?}");
        }
    } else if reuse_dataset {
        std::fs::remove_file(&db_path).ok();
        println!("kept reused dataset {dataset:?}");
    } else {
        std::fs::remove_dir_all(&base).ok();
        println!("cleaned up {base:?}");
    }
}
