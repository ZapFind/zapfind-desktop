# ZapFind

**Find it, fast.**

ZapFind is a free, offline, open-source instant file search for Windows, Linux, and macOS. Type a file name, see it instantly — on every desktop. No account, no cloud, no telemetry. Just fast, lightweight Rust.

**License: Apache-2.0** — see `LICENSE` in this repository.

## Why ZapFind?

Everything (voidtools) is the fastest file search on Windows — but it is Windows-only and closed-source. FSearch is Linux-only. Spotlight is macOS-only. There is no single free, open-source, instant file search that runs on all three desktops. ZapFind is that app.

- **Free and open-source** — Apache-2.0.
- **Three operating systems** — Windows, Linux, and macOS from one Rust codebase.
- **Full Rust, super lightweight** — egui UI, no Electron, no webview. Measured: 12.7 MB binary, 40 MB idle memory at 250,000 files, 165 ms startup.
- **Offline and private** — your file names never leave your computer. We index names, not contents. We never read inside your files. No network calls — verified with `strace` (zero network syscalls) and by dependency audit.

## Measured performance

250,000 files, Linux VM (4 vCPUs visible, 1.5 shared-CPU quota), release build. Full tables in [`docs/benchmarks.md`](docs/benchmarks.md).

| Metric | ZapFind | Target |
|---|---|---|
| First index (250k files) | 24–32 s | 1–3 min |
| Startup (index exists) | 165 ms | ≤ 500 ms |
| Substring search | 9–17 ms | < 50 ms |
| Fuzzy search | 6–9 ms | < 50 ms |
| Idle memory (250k files) | 40 MB | ≤ 50 MB |
| Binary (release) | 12.7 MB | ≤ 15 MB |

At 1,000,000 files: first index ~2 min, startup 1.3 s, fuzzy 45–65 ms, substring 35–57 ms, idle memory 89 MB (load-only). Search at 1M is at the 50 ms boundary on this throttled VM and scales with CPU count.

## Honest note: the first index vs Everything

Everything indexes ~250,000 files in about 5 seconds because it reads the Windows NTFS Master File Table (MFT) directly. ZapFind v1 walks the filesystem instead — there is no MFT on macOS (APFS) or Linux (ext4/btrfs), so a cross-platform app has no shortcut for the first index. **The first index takes longer (24–32 s at 250k, ~2 min at 1M). After that, searches are instant.**

The first index happens once. After that, ZapFind loads the saved index from disk and searches in memory — as instant as Everything. A Windows MFT mode (optional, needs admin) is planned for v1.1 to close this gap on Windows.

## Features (v1)

- Instant substring and fuzzy search (file names first, folder names via substring fallback).
- Open file with the OS default app, open containing folder, copy path.
- Global hotkey to show/hide the window; system tray icon with menu.
- Live watcher: files created, renamed, or deleted while the app runs appear/disappear in results (Linux inotify, with a fallback strategy when the watch limit is reached).
- Settings: search roots, exclude patterns, dark/light theme, search mode, hotkey, rescan interval — saved to a local TOML file.
- Dark/light theme, file-type icons, clear empty states and error messages.
- Safe by design: ZapFind never modifies, deletes, or moves a user file. The only files it writes are its own index database (`zapfind.db`) and its own config file. Enforced by `tests/safety.rs` (checksum comparison before/after indexing).

## Status

Fase 2 — hardening, polish, and benchmarks — done locally (12 Dec 2026). All three Fase 1 misses are fixed and measured: binary 18.2 → 12.7 MB, fuzzy 179 → 6–9 ms, idle memory 125 → 40 MB at 250,000 files. See [`docs/fase-2-verification.md`](docs/fase-2-verification.md) for the full verification record, including what is **not** verified yet: the GUI has not been seen on a real screen (headless VM), Windows/macOS builds are untested, and no VirusTotal scan has been run (no binary uploaded to any external service).

## Roadmap

ZapFind is built in two stages, decided 12 Dec 2026:

- **v1 (this repo, now)** — egui UI, simple interface, v1 features only (index, instant search, open file/folder, hotkey, tray). No heavy polish.
- **Full / Extended (later)** — prettier UI, possibly GPUI, extra features. Only after v1 is fully finished and running smoothly. No scope creep before then.

The product name is ZapFind — always, in every place.

## Build

```sh
cargo test            # unit + safety tests (no user file may change)
cargo run --release   # launch the app
cargo run --release --bin zapfind-bench [file-count]  # benchmark harness
```

Requirements: Rust stable (rustup), a C compiler (for the bundled SQLite). On Linux, tray support needs a desktop with a StatusNotifierItem host (KDE, or GNOME with an extension) — without one the app runs without a tray icon. See [`docs/building.md`](docs/building.md) for details, including the benchmark harness environment variables.

## Safety rule

ZapFind **never modifies, deletes, or moves a user file**. It only reads file names and metadata. The only files ZapFind writes are its own index database (`zapfind.db`) and its own config file. This is enforced by `tests/safety.rs`, which checksums a fixture tree before and after indexing.

## Privacy

- No account, no cloud, no telemetry, no network calls.
- The index contains file names and paths only — never file contents.
- The index is stored locally on your computer.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Bug reports and security issues: see [SECURITY.md](SECURITY.md).

## License

Apache-2.0. See `LICENSE` in this repository.
