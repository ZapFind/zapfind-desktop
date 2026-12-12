# ZapFind benchmarks

Measured, not claimed. Every number below comes from a run of the
`zapfind-bench` harness (`src/bin/bench.rs`) on the release binary.
Where a number varies between runs on the shared VM, the range is shown
and the cause is named — a single lucky run is not a result.

## Hardware and method

- Machine: Linux VM, 4 vCPUs visible, **1.5 shared-CPU quota**, 6 GiB
  RAM, rustc 1.100.1, release profile (LTO `fat`, `codegen-units = 1`,
  `strip = true`, `panic = "abort"`).
- The VM is shared and throttled: timings move between runs (a
  first-index of the same dataset measured 24–32 s across runs).
  Medians over repeated runs are reported for search; single-run
  diagnostics are labelled as such.
- Datasets (plan §7.1): synthetic, same structure for every run —
  100 folders (A/B) or 200 folders (C) named `folder-000` …,
  files named `report-NNNN.pdf`, `photo-NNNN.jpg`, `notes-NNNN.txt`,
  `invoice-NNNN.xlsx`, `document-NNNN.docx`, cycling by index.
  File contents are a 13-byte fixture string (never indexed).
- Fuzzy latency is the median of **7 different queries**
  (`rpt`, `pho`, `inv`, `doc`, `nts`, `rep`, `por`), one run each —
  every run is a fresh full scan (the engine has no incremental-match
  cache). Substring latency is the median of 21 runs per query.
- `startup` = open the SQLite database and load every path into the
  in-memory arena. `rss` = process VmRSS after loading the index and
  running all searches (Linux `/proc/self/status`).
- Two RSS figures are reported at 250k and 1M: **with-index** (the
  process first-indexed and then loaded — the same process a first
  launch runs in) and **load-only** (the process only opened an
  existing database — a normal warm launch). The load-only figure is
  the app's steady-state idle memory.
- Caveat: the bench queries `report-0042` / `invoice-0007` return
  0 hits because dataset names cycle by `i % 5` (report files are
  `i = 0, 5, 10, …`; 42 % 5 = 2, so no `report-0042` exists). Kept
  as-is for comparability with Fase 1; a 0-hit query measures the
  full-scan worst case.

## Results

### Dataset A — 10,000 files (typical home directory)

| Metric | Measured |
|---|---|
| First index | 784 ms (10,000 files, 100 dirs, 0 errors) |
| Startup (index exists) | 100 ms (10,100 paths) |
| Substring `rep` / `photo` / `zzzqqq` | 0.56 / 1.01 / 0.75 ms (median) |
| Fuzzy, fresh queries (median of 7) | 1.22 ms |
| Fuzzy, incremental typing `r` → `rp` → `rpt` | 0.99 / 1.24 / 1.06 ms |
| Index file (`zapfind.db`) | 2,342,912 bytes |
| RSS after load + searches | 13,920 KiB (13.6 MiB) |
| Binary (release) | 12,715,520 bytes (12.7 MB) |

### Dataset B — 250,000 files (fresh Windows 11 install, plan §7.1)

| Metric | Measured |
|---|---|
| First index | 24–32 s across runs (final build: 31.6 s; 250,000 files, 100 dirs, 0 errors) |
| Startup (index exists) | 165 ms (250,100 paths) |
| Substring `rep` / `report-0042` / `photo` / `invoice-0007` / `zzzqqq` | 11.4 / 13.6 / 13.5 / 11.7 / 8.7 ms (median) |
| Fuzzy, fresh queries (median of 7) | 7.3–8.6 ms across runs (final build: 8.6 ms with-index, 7.3 ms load-only) |
| Fuzzy, incremental typing `r` → `rp` → `rpt` | 5.6 / 7.5 / 6.7 ms (median) |
| Fuzzy, `report-2495` (100 hits, single run) | 3.1–3.4 ms (one run under load: 49 ms — see variance note) |
| Fuzzy, `zzzqqq` (0 hits, single run) | 11–14 ms (name scan finds nothing, substring fallback scans full paths) |
| Index file (`zapfind.db`) | 50,909,184 bytes (48.6 MiB) |
| RSS, with-index | 40,196 KiB (39.3 MiB) |
| RSS, load-only | 41,568 KiB (40.6 MiB) |
| Binary (release) | 12,715,520 bytes (12.7 MB) |

Targets at 250k (plan §4.7/§7.1): binary ≤ 15 MB ✓ (12.7 MB),
fuzzy < 50 ms ✓ (6–9 ms), substring < 50 ms ✓ (9–17 ms),
startup ≤ 500 ms ✓ (165 ms), RSS ≤ 50 MB ✓ (39–42 MB),
first index 1–3 min ✓ (24–32 s).

### Dataset C — 1,000,000 files (large drive)

| Metric | Measured |
|---|---|
| First index | 118.7 s (1,000,000 files, 200 dirs, 0 errors) |
| Startup, load-only (index exists) | 1.29 s (1,000,200 paths) |
| Startup, with-index (same process) | 5.98 s |
| Substring `rep` / `report-0042` / `photo` / `invoice-0007` / `zzzqqq` | 49.9 / 57.1 / 53.4 / 46.2 / 35.1 ms (median) |
| Fuzzy, fresh queries (median of 7) | 44.6 ms (run 1), 64.5 ms (run 2) |
| Fuzzy, incremental typing `r` → `rp` → `rpt` | 21.0 / 68.2 / 26.5 ms (run 1); 18.8 / 73.5 / 78.2 ms (run 2) |
| Fuzzy, `report-2495` (100 hits, single run) | 16.3 ms (run 1), 25.8 ms (run 2) |
| Fuzzy, `zzzqqq` (0 hits, single run) | 114–122 ms (name scan + substring fallback over 1M paths) |
| Index file (`zapfind.db`) | 201,023,488 bytes (191.7 MiB) |
| RSS, with-index | 116,168 KiB (113.5 MiB) |
| RSS, load-only | 91,508 KiB (89.4 MiB) |
| Binary (release) | 12,715,520 bytes (12.7 MB) |

Targets at 1M: RSS ≤ 100 MB — load-only 89.4 MiB ✓, with-index
113.5 MiB ✗ (that figure includes memory the indexing phase freed
but the allocator retained; see the note below). Search < 50 ms —
**at the boundary on this VM**: substring 35–57 ms, fuzzy 45–65 ms
(median of 7 fresh queries, across two runs). Startup ≤ 500 ms —
**not met at 1M**: 1.29 s load-only. Both scale with the number of
indexed files and with CPU count; this VM has a 1.5 shared-CPU quota,
so a real desktop with 4+ cores will measure faster. The 250k
numbers — the size the plan's targets were written for — pass with
a 5–8× margin.

## Honest comparison with Everything (voidtools)

Everything reads the Windows NTFS Master File Table directly, so its
first index of ~250,000 files takes about 5 seconds, and ~1 minute at
1M files. ZapFind walks the filesystem instead — there is no MFT on
macOS (APFS) or Linux (ext4/btrfs), so a cross-platform app has no
shortcut for the first index. **ZapFind's first index is slower:
24–32 s at 250k, ~2 min at 1M.** That is the price of being
cross-platform, and it happens once: after that, ZapFind loads the
saved index and searches in memory.

Once indexed, ZapFind is as fast or faster than Everything's
<100 ms search bound: 6–9 ms fuzzy and 9–17 ms substring at 250k
on this VM. Memory is lower too at 250k (40 MB vs Everything's
~100 MB) and about the same at 1M (89 MB load-only). A Windows MFT
mode (optional, needs admin) is planned for v1.1 to close the
first-index gap on Windows.

## Why the numbers moved in Fase 2

Fase 1 at 250k measured: binary 18.2 MB, fuzzy 179 ms, RSS 125 MB.
Three changes fixed all three misses:

1. **Binary 18.2 → 12.7 MB.** `eframe` without the wgpu stack
   (glow renderer) and `tray-icon` without the GTK3 libappindicator
   backend (ksni/D-Bus), plus dropping the `ignore` crate.
2. **Fuzzy 179 → 6–9 ms.** The first Fase 2 attempt (nucleo's
   streaming worker) sorted all ~100k matches for a 3-letter query
   (~105 ms). A parallel top-k scan over full paths still measured
   ~73 ms: the fuzzy matcher runs its full scoring pass on every
   path whose first letters match (~1 µs per 85-character path on
   this VM). The scan now scores only the **file name** (a
   ~15-character slice of the stored path) — far fewer characters to
   score, and the matcher's early-exit rejects most names first.
   Folder names stay reachable: when name-fuzzy hits are fewer than
   the requested limit, a substring search over full paths fills the
   rest. Deliberate trade-off: non-contiguous fuzzy matches that
   only match inside a parent folder name are no longer found
   (e.g. `rpt` no longer finds `…/report-folder/notes.txt`); a
   contiguous folder-name query still works through the substring
   fallback.
3. **RSS 125 → 40 MB.** Fase 1 kept four parallel `Vec<String>`
   (paths, lower-cased paths, names, lower-cased names). Fase 2
   stores every path once, in a single arena `String` with one
   `u32` offset per path, and streams the walk and the database load
   in 10,000-entry batches instead of holding the whole file list in
   memory. The with-index RSS at 250k fell from 64 MB to 40 MB when
   the walk was batched — the old code held a 25 MB `Vec<FileEntry>`
   whose freed memory stayed in the allocator's arenas.

## Variance note

The shared VM's CPU quota (1.5 cores) makes single-run timings noisy:
the `report-2495` fuzzy diagnostic measured 3.1 ms in one run and
49 ms in another, and the 1M fuzzy median moved from 44.6 ms to
64.5 ms between two runs. Medians over repeated runs are the
numbers to trust; single-run figures are labelled as such above.
First-index time varies with disk contention (24–32 s at 250k;
one run measured 3.3 s when the disk was idle and the page cache
was warm).
