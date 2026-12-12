# Fase 0 — Verification Record

Date: 12 Dec 2026. Scaffold location: `~/workspace/swiftfind/zapfind-desktop/`
(local only — **nothing was pushed to GitHub**).

## Decisions recorded

- **Licence: Apache-2.0 only.** Verified live in repo `ZapFind/zapfind-desktop`
  (LICENSE, SHA `d645695673349e3947e8e5ae42332d0ac3164cd7`,
  commit `27b8d803a98e3a5a780813c769c06658816d9b6e`). The scaffold ships NO
  licence file — the repo's LICENSE is authoritative. No AGPL-3.0, no MIT,
  no dual MIT OR Apache anywhere in the scaffold (grep-verified).
- **Variant: v1 sederhana dulu, Full/Extended nanti** (Mas, 12 Dec 2026).
  This scaffold is the simple v1: egui, simple UI, v1 features only
  (plan §5.1). No heavy polish, no GPUI. Full/Extended (prettier UI,
  possibly GPUI, extra features) only after v1 is fully finished and
  running smoothly. Naming rule (Mas, 12 Dec 2026): the product, repo,
  README, and UI are always just "ZapFind" — the word "Lite" is only an
  internal shorthand for this simple v1, never a public name, and nothing
  is renamed with a Lite suffix.
- **Framework: egui 0.38.0 via eframe** (plan recommendation §4.2).
- **Repo:** `ZapFind/zapfind-desktop` (private) was created by Mas himself
  (initial commit `7f3787a152dd9f78ecd1e0d0413274f709a7c915`). It contains
  only LICENSE — no README.md yet. Pushing the scaffold is Mas's step.

## Toolchain

- Rust installed on this VM via rustup (`--profile minimal`, stable):
  **rustc 1.100.1** (20ddd0171 2026-11-25), **cargo 1.100.1**.
  Components added: `rustfmt`, `clippy`.
- System build deps installed on the VM (root, apt): `libgtk-3-dev`,
  `libayatana-appindicator3-dev`, `libgdk-pixbuf-2.0-dev` — required by
  `tray-icon`'s Linux `libappindicator`/GTK chain. First `cargo test`
  failed on `gdk-pixbuf-sys` (missing `gdk-pixbuf-2.0.pc`) before these
  were installed.

## Verified results (all measured, not claimed)

| Check | Result |
|---|---|
| `cargo check --all-targets` | Pass, 0 warnings |
| `cargo fmt --check` | Pass |
| `cargo clippy --all-targets` | Pass, 0 warnings (after fixing 8 style warnings) |
| `cargo test` | **7/7 pass**: 4 search unit tests (substring, fuzzy, empty, no-match) + 3 safety tests (indexing never modifies user files, `.git`/`node_modules` excluded, store roundtrip) |
| `cargo build --release` | Pass in 12m 53s (`CARGO_BUILD_JOBS=2`, LTO fat) |
| Release binary `target/release/zapfind` | **15,324,560 bytes (14.6 MiB)** — exactly at the ≤15 MB target; Fase 2 may need to slim it further |
| Release binary `target/release/zapfind-bench` | 2,598,064 bytes |
| GUI smoke test (headless VM) | Binary runs; fails only at window creation — `neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set`. Expected on a headless VM, not a code bug. Window NOT visually verified. |

## Benchmark harness (`zapfind-bench`, plan §7.1)

Release build, dataset A (10,000 files, generated, temp dir, cleaned up):

| Metric | Measured | Target |
|---|---|---|
| First index (10k files) | 143 ms | ~1–3 min for 250k files (not yet measured at that scale) |
| Startup (load 10,100 paths) | 4.08 ms | ≤ 500 ms |
| Substring search (median) | 0.67–0.85 ms | < 50 ms |
| Fuzzy search "rpt" (median) | 0.89 ms | < 50 ms |

Debug build, 1,000 files: first index 45.8 ms, startup 1.45 ms,
substring ~0.17–0.35 ms, fuzzy 2.73 ms.

## Files created

- `Cargo.toml`, `Cargo.lock`, `.gitignore`
- `README.md` (positioning §2.8, tagline "Find it, fast.", honest
  first-index note §3.4, License: Apache-2.0, v1 / Full-Extended roadmap),
  `SECURITY.md`, `CONTRIBUTING.md`
- `src/lib.rs`, `src/main.rs`, `src/indexer.rs` (walkdir + ignore),
  `src/search.rs` (nucleo), `src/store.rs` (rusqlite),
  `src/ui.rs` (egui), `src/config.rs`, `src/platform.rs`,
  `src/watcher.rs` (notify), `src/hotkey.rs` (global-hotkey),
  `src/tray.rs` (tray-icon)
- `src/bin/bench.rs` (benchmark harness), `tests/safety.rs`
- `docs/index-format.md` (index spec, plan §4.5), this file
- `artwork/logo-organization.png`, `artwork/logo-app.png` (copies),
  `artwork/logo.svg`, `artwork/logo-mono.svg` (simple SVG versions)

## Still blocked / open

- **Not pushed to GitHub.** Repo exists (Mas's), scaffold is local only.
- **GUI never seen on screen** — headless VM, no display. Needs a real
  desktop run (Windows/Linux/macOS) in Fase 1.
- **Linux only so far.** Windows/macOS builds untested.
- **Binary at the size limit** (15.3 MB vs ≤15 MB target) — watch in Fase 2.
- **Tray on Linux needs `libappindicator` at runtime** (installed on this
  VM for the build; end-user machines need it too, or a fallback).
- **Licence history (for the record):** plan recommended MIT OR Apache-2.0,
  then repo was created with AGPL-3.0, then changed by Mas to Apache-2.0
  only. Apache-2.0 is final.
- **Framework/licence/repo-name decisions:** framework is egui by the
  simple-v1 decision; licence is Apache-2.0 (final); repo name is
  `ZapFind/zapfind-desktop` (created by Mas); product name is ZapFind
  only — no Lite suffix in any public name.
