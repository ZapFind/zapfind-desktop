# Building ZapFind

## Requirements

- Rust stable (via [rustup](https://rustup.rs/)), 1.85 or newer.
- A C compiler (the bundled SQLite is compiled from source).
- Linux: a system tray is optional — without one the app runs without a
  tray icon and reports it in the status bar instead of crashing. No
  system tray library is needed at build time or at runtime (the tray
  uses D-Bus via `ksni`).

## Build

```sh
cargo test            # unit + safety tests (no user file may change)
cargo fmt --check     # formatting must be clean
cargo clippy --all-targets   # zero warnings
cargo run --release   # launch the app
cargo run --release --bin zapfind-bench [file-count]  # benchmark harness
```

Release builds use Link-Time Optimisation (`lto = "fat"`,
`codegen-units = 1`, `strip = true`, `panic = "abort"`) and take
several minutes on a small machine. Debug builds are fast and are what
`cargo test` uses by default.

## Benchmark harness

```sh
# Small dataset (1,000 files, created in the OS temp dir, cleaned up):
cargo run --release --bin zapfind-bench

# Dataset A (~10,000 files):
cargo run --release --bin zapfind-bench 10000

# Dataset B (~250,000 files) — needs a pre-built dataset, because
# creating that many files in one fast loop trips write-rate limits on
# some sandboxed VMs. Create it with a slow shell loop, then reuse it:
ZAPFIND_BENCH_BASE=$HOME/.bench-tmp \
  ZAPFIND_BENCH_DATASET=$HOME/.bench-tmp/dataset-b-250k \
  cargo run --release --bin zapfind-bench 250000
```

`ZAPFIND_BENCH_BASE` overrides where the harness puts its database
(the OS temp dir is a small tmpfs on some machines);
`ZAPFIND_BENCH_DATASET` reuses an externally created dataset instead of
generating one (the dataset is then kept, not deleted). See
`docs/benchmarks.md` for the measured results and the exact datasets.

## Renderer and tray backends (Linux)

Two deliberate trade-offs keep the release binary small (see
`docs/fase-2-verification.md`):

- **Renderer: glow (OpenGL) instead of wgpu.** `eframe` is built with
  `default-features = false` plus `default_fonts`, `glow`, `wayland`,
  `x11`, `clipboard`. The wgpu stack cost several MB of binary size;
  glow renders the same egui UI. Accesskit (screen-reader support) is
  not enabled in this build — see the accessibility note in
  `docs/fase-2-verification.md`.
- **Tray: ksni instead of libappindicator.** `tray-icon` is built with
  `default-features = false` plus `ksni` (D-Bus StatusNotifierItem).
  The default libappindicator backend pulls in the whole GTK3 stack;
  ksni needs no system tray library. The tray works on desktops with a
  StatusNotifierItem host (KDE, and GNOME with an extension); on
  desktops without one the app runs without a tray icon.

Both choices are Linux-only in effect: on Windows and macOS the tray
uses the native APIs and the renderer choice is the same glow backend.

## Release artifacts

The release workflow produces the GitHub Release artifacts: Windows
portable `.zip` + NSIS installer (`.exe`), Linux AppImage + `.deb`, and
a macOS `.dmg` (Apple Silicon, unsigned) — each with a SHA-256
checksum. See [`packaging/README.md`](../packaging/README.md) for the
scripts, the release workflow (`.github/workflows/release.yml`), and
what was verified where. v0.1.0 shipped Windows + Linux only (no
installer, no `.dmg`); the installer and the `.dmg` arrived in v0.2.0.
