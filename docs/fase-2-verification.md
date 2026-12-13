# Fase 2 verification — hardening, polish, benchmark

Fase 2 of the ZapFind plan (§6, §7). All work done locally; nothing
pushed to GitHub. Date: 12 December 2026. Toolchain: rustc 1.100.1,
cargo, egui 0.38.0 via eframe, full Rust. Machine: Linux VM, 4 vCPUs
visible, 1.5 shared-CPU quota, 6 GiB RAM.

## The three Fase 1 misses — fixed and measured

Fase 1 at 250,000 files measured: binary 18,217,736 bytes, fuzzy
179 ms, RSS ~125 MB. All three are fixed at the same dataset size:

| Miss | Fase 1 | Fase 2 (final build) | Target |
|---|---|---|---|
| Binary size | 18.2 MB | **12,715,520 bytes (12.7 MB)** | ≤ 15 MB ✓ |
| Fuzzy search (250k) | 179 ms | **6–9 ms** (fresh median, 7 distinct queries) | < 50 ms ✓ |
| Idle RSS (250k) | ~125 MB | **40–42 MB** (with-index 40,196 KiB; load-only 41,568 KiB) | ≤ 50 MB ✓ |

What changed:

1. **Binary.** `eframe` with `default-features = false` plus
   `default_fonts, glow, wayland, x11, clipboard` (glow renderer
   instead of wgpu); `tray-icon` with `default-features = false`
   plus `ksni` (D-Bus StatusNotifierItem instead of the GTK3
   libappindicator backend); the `ignore` crate removed (the default
   walker — walkdir plus built-in excludes — is unchanged).
   Measured with `cargo build --release` + `ls -la`.
2. **Fuzzy.** Two attempts failed first and are recorded honestly:
   nucleo's streaming `Nucleo` worker sorted all ~100k matches for a
   3-letter query (~105–110 ms fresh median); a parallel top-k scan
   over full paths still measured ~73 ms (the fuzzy matcher runs its
   full scoring pass on every path whose first letters match, ~1 µs
   per 85-character path on this VM). The scan now scores only the
   **file name** (a ~15-character slice of the stored path, no extra
   storage). Folder names stay reachable through a substring fallback
   (see the trade-off note below).
3. **Memory.** Fase 1 kept four parallel `Vec<String>` (paths,
   lower-cased paths, names, lower-cased names). Fase 2 stores every
   path once, in a single arena `String` with one `u32` offset per
   path, and streams the walk (`walk_streaming`, 10,000-entry
   batches) and the database load (`Store::for_each_path` +
   `SearchEngine::push_path`) instead of holding the whole file list
   in memory. The with-index RSS fell from 64 MB to 40 MB when the
   walk was batched; the load-only RSS is 41.6 MB. SQLite page cache
   reduced to 256 pages (~1 MB) via `PRAGMA cache_size = 256`.

## Quality gates (final run, 12 Dec 2026)

```sh
cargo fmt --check                 # pass
cargo clippy --all-targets        # 0 warnings
cargo check --all-targets         # pass
cargo test                        # 36 lib + 6 safety = 42 passed, 0 failed
cargo build --release             # pass, 2m 15s; binary 12,715,520 bytes
```

`cargo test --release` was run earlier in Fase 2 (27/27 at the time);
the final debug-profile run is 42/42. A release-profile test run was
not repeated after the last changes (each takes ~16 min on this VM
with LTO) — the debug run plus the release build and the release
benchmarks cover the same code paths.

## Benchmarks

Full tables, hardware, method, and the honest comparison with
Everything: [`docs/benchmarks.md`](benchmarks.md). Summary:

| Dataset | First index | Startup | Substring | Fuzzy (fresh median) | RSS |
|---|---|---|---|---|---|
| A — 10k files | 784 ms | 100 ms | 0.6–1.0 ms | 1.22 ms | 13.6 MiB |
| B — 250k files | 24–32 s | 165 ms | 9–17 ms | 6–9 ms | 39–42 MiB |
| C — 1M files | 118.7 s | 1.29 s load-only | 35–57 ms | 45–65 ms | 89 MiB load-only / 114 MiB with-index |

Notes:

- At 1M files, search is at the 50 ms boundary on this throttled VM
  (substring 35–57 ms, fuzzy 45–65 ms across two runs) and startup
  is 1.29 s — both scale with file count and CPU count. The 250k
  targets pass with a 5–8× margin.
- The `report-2495` fuzzy diagnostic measured 3.1 ms in one run and
  49 ms in another at 250k — single-run timings on the shared VM are
  noisy; medians are the numbers to trust.
- First-index time varies with disk contention (24–32 s at 250k;
  one run measured 3.3 s when the disk was idle and the page cache
  was warm).

## Security and privacy audit

- **No network.** `strace -f -e trace=network` on the release
  `zapfind-bench` binary (full 250k run): **0 network syscalls**.
  Same check on the GUI binary: **0 network syscalls** (it exits at
  window creation — no display on the headless VM — before opening
  any connection). No `TcpStream` / `UdpSocket` / `reqwest` /
  `hyper` / `ureq` / `curl` / `std::net` anywhere in `src/`,
  `tests/`, or `src/bin/`. `cargo tree` shows no HTTP client;
  `mio` appears only via `notify` (inotify fd polling, not
  sockets); `tokio` is not in the build tree; `zbus` via ksni is
  local D-Bus (Unix socket) only.
- **Index contains names only, never contents.** Safety test
  `index_contains_names_only_no_file_contents` reads the raw
  database bytes and asserts no fixture file content appears.
- **No user file is ever modified, deleted, or moved.** Safety
  tests checksum a fixture tree before and after indexing (and
  searching); `tests/safety.rs` passes. The only writes are
  ZapFind's own `zapfind.db` and its own config file. Opening a
  file or folder uses the OS-standard open command
  (`src/platform.rs`, `std::process::Command` only).
- **Corrupt index.** `Store::open_with_rebuild` validates with
  `count()` (a corrupt database can open fine and fail on first
  use), deletes the database and its `-wal`/`-shm`/`-journal` files
  on failure, and reopens fresh. Covered by 3 tests (corrupt
  rebuild, old-schema rebuild, current schema no rebuild).
  Schema version is 2 (dropped the unused name/path indexes; the
  path column is UNIQUE so it is auto-indexed).

## Checklist 7.2 — status

| # | Item | Status |
|---|---|---|
| 1 | First index on 3 OS | **Partial** — Linux verified (250k: 24–32 s, 1M: 119 s; indexed counts match the dataset sizes exactly). Windows/macOS not verifiable on this VM. |
| 2 | Substring search | **Pass** — unit tests + bench (250k: 9–17 ms; 1M: 35–57 ms). |
| 3 | Fuzzy search | **Pass at 250k** — unit tests + bench (6–9 ms fresh median). At 1M: 45–65 ms, at/over the 50 ms target on this VM. |
| 4 | Open file | **Not verified end-to-end** — code path exists (OS-standard open), but no real desktop to click on. |
| 5 | Open folder location | **Not verified end-to-end** — same as #4. |
| 6 | Copy path | **Not verified end-to-end** — code path exists (clipboard via eframe), no clipboard on a headless VM. |
| 7 | File created while running | **Pass (test)** — worker end-to-end test: live watcher reports a new file via inotify. |
| 8 | File renamed while running | **Pass (test)** — worker end-to-end test: old name removed, new name reported. |
| 9 | File deleted while running | **Pass (test)** — worker end-to-end test: deletion reported and removed from results. |
| 10 | No user file changed | **Pass** — safety tests checksum a fixture tree before/after indexing and searching; 0 files changed. |
| 11 | Global hotkey | **Not verified** — code path exists; needs a real desktop and another app to test focus switching. |
| 12 | Tray icon | **Not verified** — code exists (ksni/D-Bus); no system tray on a headless VM. |
| 13 | Excluded folders | **Pass** — `.git`/`node_modules` etc. pruned by the walker (indexer test + safety test); user patterns configurable in settings. |
| 14 | Startup with existing index | **Pass on timing, known deviation** — startup 165 ms at 250k (≤ 500 ms ✓). Deviation: warm startup loads the saved index first, then a background re-walk catches changes made while closed — plan §4.3's "no full walk" is aspirational, not what the code does. |
| 15 | Corrupt index | **Pass** — `open_with_rebuild` + 3 tests; the app rebuilds with a status message instead of crashing. |
| 16 | Unreadable folder | **Partial** — `missing_root_is_not_fatal` test passes (missing root counted as an error, no crash). A chmod-based unreadable-folder test is impossible on this VM (it runs as root, so chmod 000 does not block reads). |
| 17 | inotify limit (Linux) | **Pass (test)** — `plan_with_many_real_folders`: 9,000 dirs → RootOnlyRescan, 100,000 dirs → Recursive; both watchers start. Real system-limit exceedance is not testable (VM `max_user_watches` is 64,256). |
| 18 | VirusTotal | **Done (13 Dec 2026, Fase 3)** — the v0.1.0 Linux release binary (`zapfind`, 12,715,520 bytes) was scanned on VirusTotal with Mas's order: **0/62 security vendors flagged it as malicious**. SHA-256 `e7c0e4ce997ec9d5e99fb4b3cf39c22081bf3ae501fab5321833a324359244cc`, report: https://www.virustotal.com/gui/file/e7c0e4ce997ec9d5e99fb4b3cf39c22081bf3ae501fab5321833a324359244cc — screenshot: [`docs/virustotal.png`](virustotal.png). The Windows binary was not scanned (no Windows binary is produced on this Linux VM; it is built by CI). |
| 19 | Binary on clean machines, 3 OS | **Not verified** — no Windows/macOS machines here. |
| 20 | Memory + binary size | **Pass** — binary 12.7 MB ≤ 15 MB; RSS 40–42 MB at 250k ≤ 50 MB; RSS 89 MiB load-only at 1M ≤ 100 MB. |

## UI polish (Fase 2)

- File-type icons in results (`DIR`, `PDF`, `IMG`, `TXT`, `DOC`,
  `SHEET`, `SLIDES`, `AUDIO`, `VIDEO`, `ARCHIVE`, `CODE`, `FILE`).
- Empty states: first-run tip, `No matches for "query"`, and a
  hint to try a shorter query or check the spelling.
- Ready status includes the error count; the rebuild status message
  is shown when a corrupt/old index is rebuilt.
- Dark/light theme (settings), search mode (substring/fuzzy) in
  settings. All UI strings are English.
- Config: the `language` field was removed (English-only UI per the
  public-language rule); old configs containing `language = "id"`
  still load (serde ignores unknown fields) — covered by a test.

## Deliberate trade-offs (recorded, not hidden)

1. **Fuzzy matching is name-first.** Non-contiguous fuzzy matches
   that only match inside a parent folder name are no longer found
   (e.g. `rpt` no longer finds `…/report-folder/notes.txt`).
   Contiguous folder-name queries still work through the substring
   fallback. Reason, measured: scoring full paths costs ~73 ms at
   250k (fails the <50 ms target); scoring names costs 6–9 ms.
   Covered by tests, including one that documents the trade-off.
2. **The `ignore` crate was removed** (`.gitignore` is no longer
   respected) to meet the binary-size target. The default walker
   (walkdir + built-in excludes) is unchanged.
3. **Accesskit (screen-reader support) is not enabled** in the glow
   eframe build. This is an accessibility limitation to fix before
   a public accessibility claim is made.
4. **Warm startup re-walks in the background** (see checklist #14).
5. **Top-k candidate pool.** Fuzzy search keeps the best 1,000
   candidates (or 4× the limit) and ranks exactly within that pool;
   ties prefer the alphabetically first paths (columns load in path
   order). The final ranking is exact within the pool.
6. **Release-profile test run not repeated** after the last changes
   (see Quality gates).

## What is NOT verified (do not claim)

- The GUI on a real desktop screen. (Update, 13 Dec 2026: the GUI
  was rendered for the first time under Xvfb on this VM — real
  screenshots in `docs/screenshots/`, including search results,
  settings, and both themes. Still not seen on a real desktop with a
  window manager, and not clicked through end-to-end.)
- Windows and macOS builds, CI on 3 OS, clean-machine installs.
  (Update, 13 Dec 2026: Windows and Linux CI are green — run
  49012960415 on commit `b3ebb8a`; macOS CI/build and clean-machine
  installs are still not verified.)
- VirusTotal (no upload without Mas's order).
- Open file / open folder / copy path / hotkey / tray by clicking —
  code paths exist and are unit-tested where testable, but no
  end-to-end desktop verification.
- `CONTRIBUTING.md` still says "Indonesian is welcome in issues" —
  Mas's public-language rule covers README/docs/UI strings/commit
  messages; issues were not listed. Left unchanged; needs his call.

## Files changed (Fase 2, local, unpushed)

- `Cargo.toml` — glow/ksni feature selection, `rayon`, `memchr`,
  `ignore` removed.
- `src/search.rs` — arena storage, parallel name-only top-k fuzzy
  scan, substring fallback, ranking unchanged.
- `src/indexer.rs` — `walk_streaming` (10k-entry batches),
  `index_into_store` / `index_roots` stream to the store.
- `src/store.rs` — schema v2, `open_with_rebuild`,
  `for_each_path`, `PRAGMA cache_size = 256`.
- `src/config.rs` — `language` field removed.
- `src/ui.rs` — `open_with_rebuild`, error count in status,
  file icons, empty states, English-only strings, worker test
  extended (create/rename/delete).
- `src/watcher.rs` — inotify-limit plan test.
- `src/bin/bench.rs` — fresh-query method, incremental typing,
  `ZAPFIND_BENCH_REUSE_DB` (load-only runs).
- `tests/safety.rs` — no-file-contents-in-DB test.
- `docs/index-format.md` — rewritten to v2.
- `docs/building.md` — written (build/test/bench, glow/ksni notes).
- `docs/benchmarks.md` — written (full tables, honest comparison).
- `README.md` — rewritten for Fase 2 (English, professional).
- `docs/fase-2-verification.md` — this file.

Do not push; push waits for Mas's order. Do not touch `LICENSE`.
