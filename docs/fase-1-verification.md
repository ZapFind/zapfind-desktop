# Fase 1 — Verification Record

Date: 12–13 Dec 2026 (work finished 13 Dec 2026 ~00:05 WIB). Local only —
**nothing was pushed to GitHub** (push waits for Mas's order).

## What Fase 1 delivered (plan §6, checklist)

| # | Checklist item (plan §6 Fase 1) | Status |
|---|---|---|
| 1 | Indexer penuh: walk + SQLite + load into memory at startup | Done — `index_roots()` (multi-root, user excludes, prune of deleted files, `last_indexed` in store meta); background worker loads the saved index first so search works immediately |
| 2 | Watcher + inotify-limit handling (Linux) | Done — `plan_watches()` counts folders vs budget, recursive when it fits, root-only + periodic rescan when it does not; `apply_event()` for create/modify/remove/rename; documented in `docs/index-format.md` and below |
| 3 | Search penuh: nucleo fuzzy + substring + ranking | Done — fuzzy scores the file name first (bonus) with full-path fallback; substring uses cached lower-case; name matches outrank folder matches |
| 4 | UI egui: search box, virtualised results, open file/folder, copy path, global hotkey, tray, settings | Done — `show_rows` virtualisation (200 hits max), double-click/Enter opens, Ctrl+Enter opens folder, Ctrl+C / Copy button copies via egui clipboard, hotkey string parsed from settings, tray menu Open / Pause / Quit, settings panel (roots, excludes, theme, mode, hotkey, language en/id, rescan interval) |
| 5 | Status index di UI | Done — indexed count, last-indexed time (UTC `YYYY-MM-DD HH:MM`), status (Indexing… / Ready / Paused / errors), watch mode, OS |
| 6 | Settings saved to local TOML | Done — `Config::save/load` round-trip tested, including old configs without the new fields; saving restarts the worker with the new roots/excludes |
| 7 | Benchmark pertama (dataset A 10k + B 250k) | Done — tables below, honest numbers including the misses |

## Verification commands (all run locally, Linux VM)

| Check | Result |
|---|---|
| `cargo fmt --check` | Pass |
| `cargo check --all-targets` | Pass, 0 warnings |
| `cargo clippy --all-targets` | Pass, 0 warnings |
| `cargo test` | **27/27 pass**: 22 lib unit tests + 5 safety tests (`tests/safety.rs`) |
| `cargo build --release` (`CARGO_BUILD_JOBS=2`) | Pass in 3m 23s |
| Release binary `target/release/zapfind` | **18,217,736 bytes (17.4 MiB / 18.2 MB decimal) — OVER the ≤15 MB target** (see §Misses) |
| Release binary `target/release/zapfind-bench` | 2,599,728 bytes |
| GUI smoke test (headless VM) | Binary runs; fails only at window creation — `neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set`. Expected on a headless VM, not a code bug. **Window NOT visually verified.** |

### Tests (27 total, was 7 in Fase 0)

- Search: substring/fuzzy/empty/no-match (Fase 0) + name-outranks-folder,
  limit respected, add/remove path.
- Indexer: extra excludes pruned, `index_roots` prunes deleted files and
  records `last_indexed`, `entry_from_path` skips hidden/excluded.
- Store/config: config save/load round-trip, missing/bad config falls back
  to defaults, old config without new fields still loads.
- Watcher: plan recursive when tree fits, plan falls back when it exceeds
  the budget, apply create/modify/remove, apply rename moves the entry.
- Hotkey: valid specs parse (`Ctrl+Alt+Space`, `Cmd+Space`, `Ctrl+Shift+Z`,
  `Alt+F4`, `Ctrl+1`), invalid specs rejected.
- Platform: `format_size`, `format_timestamp` (2026-12-12 00:00 UTC check).
- Safety (`tests/safety.rs`, checksum before/after): indexing never
  modifies user files, `index_roots` never modifies user files, watcher
  events never modify user files (and the watched file still exists on
  disk afterwards), excluded dirs not indexed, store round-trip.
- Worker end-to-end (`ui::tests::worker_indexes_and_watches_live`,
  headless, temp dir only): worker indexes a temp root and reports a
  file created afterwards through the live watcher.

## Benchmarks (release build, this VM: 4 CPU shared, ~8 GB RAM)

### Dataset A — 10,000 files (generated, temp dir, cleaned up)

| Metric | Measured | Target |
|---|---|---|
| First index | 155.8 ms | ~1–3 min for 250k (see dataset B) |
| Startup (load 10,100 paths) | 7.4 ms | ≤ 500 ms |
| Substring search (median) | 0.63–0.88 ms | < 50 ms |
| Fuzzy search "rpt" (median) | 0.99 ms | < 50 ms |
| Index DB size | 4,104,192 bytes | — |
| Process RSS after load | 9,848 KiB | — |

### Dataset B — 250,000 files (generated, reused dataset in `~/workspace/.bench-tmp`, deleted after)

| Metric | Measured | Target |
|---|---|---|
| First index | **8.62 s (warm cache) / 36.65 s (cold cache)** — two runs, same dataset; variance is the shared VM, not the code | ~1–3 min |
| Startup (load 250,100 paths) | 83.5 ms / 160.1 ms | ≤ 500 ms |
| Substring search (median) | **15.4–23.4 ms** | < 50 ms |
| Fuzzy search "rpt" (median) | **178.8 ms** (was 216.7 ms before optimisation) | < 50 ms — **MISS** |
| Index DB size | 80,764,928 bytes (~77 MiB) | — |
| Process RSS after load | **125,464 KiB (~122 MiB)** | ≤ 50 MB idle — **MISS** |

## Misses — recorded honestly, not hidden (Fase 2 work)

1. **Binary 18.2 MB > 15 MB target.** Fase 0 was 15,324,560 bytes; Fase 1
   code (settings UI, ComboBox, virtualised list, worker, watcher logic)
   pulled in more egui code. Fase 2 must slim it (`cargo bloat` audit,
   fewer egui widgets, or feature-gating).
2. **Fuzzy search 179 ms at 250k > 50 ms target.** Substring (the default
   mode) passes comfortably (15–23 ms). Fuzzy scores every item with
   nucleo's `Pattern::score` (UTF-32 conversion per item per keystroke).
   Fase 2 fix: nucleo's streaming `Nucleo` injector (items converted to
   UTF-32 once at load, first results streamed in <50 ms) instead of
   scoring everything synchronously.
3. **Memory 122 MiB RSS at 250k > 50 MB target.** The search optimisation
   caches lower-cased paths + file names (4 string vecs) to buy the
   substring speed — a deliberate speed-for-memory trade at this scale.
   Fase 2 fix: compact index representation (interned strings / `fst`)
   instead of four parallel `Vec<String>`.
4. **First-index variance (8.6 s warm vs 36.7 s cold).** Both inside the
   1–3 min target; the cold number is the honest one for a first run.

## Bugs found by the tests (and fixed in Fase 1)

- **Watcher gap (real bug, caught by the new worker test).** The first
  worker design started the watcher *after* the first index, so a file
  created in the gap was never seen until the next rescan. Fixed: the
  watcher now starts *before* the first index; events during the walk
  queue up and are applied afterwards. The test
  `worker_indexes_and_watches_live` failed before the fix and passes
  after it.
- **notify 9 API differences.** There is no `EventKind::Rename` — renames
  are `EventKind::Modify(ModifyKind::Name(..))`. Fixed in `watcher.rs`
  and the tests. `Pattern::match_str` does not exist in nucleo 0.5 —
  the public API is `Pattern::score(Utf32Str, &mut Matcher)`. Fixed in
  `search.rs`. egui 0.38 has no `SelectableLabel` widget — the method
  is `ui.selectable_label(...)`. Fixed in `ui.rs`.

## Environment notes (this VM)

- `/tmp` is a 512 MB tmpfs and the sandbox refuses very fast file
  creation with `EPERM` ("Operation not permitted") — the 250k dataset
  could not be created by the bench harness in one fast loop (failed at
  ~65k files in `/tmp`, ~133k on disk). Workaround, now in the harness:
  `ZAPFIND_BENCH_BASE` overrides the base dir and
  `ZAPFIND_BENCH_DATASET` reuses an externally created dataset (created
  with a slower shell loop — 250,000 files in ~3.5 min — which works).
  The reused dataset is kept, not deleted, by the harness.
- This VM's inotify limit is **64,256** (`/proc/sys/fs/inotify/max_user_watches`),
  not the 8,192 default — the fallback path is therefore tested only by
  unit test (`plan_falls_back_when_tree_exceeds_budget` with budget 1),
  not on a real huge tree.
- `cargo test` never touches real user files: all fixtures/datasets are
  temp dirs, deleted afterwards (except the reused 250k dataset, deleted
  manually after the bench).

## Files changed in Fase 1

- `src/indexer.rs` — `index_roots()`, `walk_with_excludes()`,
  `entry_from_path()`, pruning, `last_indexed`.
- `src/store.rs` — `all_entries()`, `get/set_meta`, `last_indexed`,
  `remove_prefix()`, `prune_missing()`.
- `src/config.rs` — `rescan_interval_secs`, `max_watches`, round-trip tests.
- `src/search.rs` — cached lower-case/name caches, name-first fuzzy
  ranking, substring without per-query allocation.
- `src/watcher.rs` — `WatchPlan`/`plan_watches()`, `count_dirs()`,
  `read_max_user_watches()`, `start_watching_planned()`,
  `apply_event()` (create/modify/remove/rename).
- `src/hotkey.rs` — `parse_hotkey()` (`Ctrl+Alt+Space`, `Cmd+Space`, …),
  `register_hotkey()` with default fallback.
- `src/tray.rs` — Pause indexing menu item added.
- `src/platform.rs` — `format_size()`, `format_timestamp()` (no extra
  date crate); clipboard stays via egui `ctx.copy_text()` in the UI.
- `src/ui.rs` — background index worker (watcher-first), virtualised
  results, open/folder/copy, settings panel, status bar, en/id strings.
- `src/bin/bench.rs` — RSS + DB size reporting, `ZAPFIND_BENCH_BASE` /
  `ZAPFIND_BENCH_DATASET` overrides.
- `tests/safety.rs` — 2 new safety tests (index_roots, watcher events).
- `README.md` (status), `docs/index-format.md` (watching section), this file.
- Licence still Apache-2.0 only (repo LICENSE untouched, no LICENSE file
  added). Product name is "ZapFind" everywhere — no "Lite" naming
  (only the word "SQLite" contains those letters; grep-verified).

## Still blocked / open (not Fase 1 scope)

- **GUI never seen on screen** — headless VM, no display. Needs a real
  desktop run (Windows/Linux/macOS) in Fase 2.
- **Linux only so far.** Windows/macOS builds untested; CI for 3 OS was
  a Fase 0 checklist item and is still missing.
- **Binary / fuzzy / memory misses above** — Fase 2 optimisation items.
- **Not pushed to GitHub.** All Fase 1 work is local only.
- Tray on Linux still needs `libappindicator` at runtime; hotkey
  registration can fail on headless/locked-down systems and is handled
  as a non-fatal status message, not a crash.
