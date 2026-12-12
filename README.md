# ZapFind

**Find it, fast.**

ZapFind is a free, offline, open-source instant file search for Windows, Linux, and macOS. Type a file name, see it instantly — on every desktop. No account, no cloud, no telemetry. Just fast, lightweight Rust.

> ZapFind adalah pencari file instan gratis, offline, dan open-source untuk Windows, Linux, dan macOS. Ketik nama file, lihat hasilnya seketika — di semua desktop. Tanpa akun, tanpa cloud, tanpa telemetri. Hanya Rust yang cepat dan ringan.

**License: Apache-2.0** — see `LICENSE` in this repository.

## Why ZapFind?

Everything (voidtools) is the fastest file search on Windows — but it is Windows-only and closed-source. FSearch is Linux-only. Spotlight is macOS-only. There is no single free, open-source, instant file search that runs on all three desktops. ZapFind is that app.

- **Free and open-source** — Apache-2.0.
- **Three operating systems** — Windows, Linux, and macOS from one Rust codebase.
- **Full Rust, super lightweight** — egui UI, no Electron, no webview. Target: binary ≤ 15 MB, idle memory ≤ 50 MB (250,000 files), startup ≤ 500 ms.
- **Offline and private** — your file names never leave your computer. We index names, not contents. We never read inside your files.

## Honest note: the first index vs Everything

Everything indexes ~250,000 files in about 5 seconds because it reads the Windows NTFS Master File Table (MFT) directly. ZapFind v1 walks the filesystem instead — there is no MFT on macOS (APFS) or Linux (ext4/btrfs), so a cross-platform app has no shortcut for the first index. **The first index takes a few minutes (~1–3 minutes target for 250,000 files). After that, searches are instant (<50 ms target).**

The first index happens once. After that, ZapFind loads the saved index from disk and searches in memory — as instant as Everything. A Windows MFT mode (optional, needs admin) is planned for v1.1 to close this gap on Windows.

## Status

Fase 1 — core, done locally (12 Dec 2026). The app loads the saved
SQLite index at startup, indexes in a background thread, watches live
for file changes (with an inotify-limit fallback on Linux), and searches
instantly (substring + fuzzy via nucleo) in a virtualised egui list —
open file / open folder / copy path, global hotkey, tray icon, and a
settings panel (folders, excludes, theme, search mode, hotkey, language,
rescan interval) saved to a local TOML file. See
`docs/fase-1-verification.md` for the measured results. GUI has not been
seen on a real screen yet (headless VM) and Windows/macOS builds are
untested — Fase 2 work.

## Roadmap

ZapFind is built in two stages, decided 12 Dec 2026:

- **v1 (this repo, now)** — egui UI, simple interface, v1 features only
  (index, instant search, open file/folder, hotkey, tray). No heavy polish.
- **Full / Extended (later)** — prettier UI, possibly GPUI, extra features.
  Only after v1 is fully finished and running smoothly. No scope creep
  before then.

The product name is ZapFind — always, in every place.

## Build

```sh
cargo test            # unit + safety tests (no user file may change)
cargo run --release   # launch the app
cargo run --release --bin zapfind-bench [file-count]  # benchmark harness
```

Requirements: Rust stable (rustup), a C compiler (for the bundled SQLite). On Linux, tray support needs a system tray (`libappindicator`).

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
