# r/rust draft

**Post in:** release week. Re-read r/rust rules on the day of posting.
**Status:** DRAFT — do not post until the v0.1.0 release is live.

## Title

ZapFind v0.1.0 — free, open-source instant file search for Windows and Linux, in Full Rust

## Body

ZapFind is an instant file search (an open alternative to Everything)
for Windows and Linux, written in Full Rust with egui — no Electron, no
webview, no JavaScript.

- 12.7 MB release binary, ~40 MB idle memory at 250,000 files,
  165 ms startup, 6–9 ms fuzzy search at 250k (measured, see
  `docs/benchmarks.md` in the repo).
- Full Rust: `eframe` with the glow renderer, `tray-icon` with ksni on
  Linux, SQLite index, `notify` watcher, parallel name-only top-k fuzzy
  scan.
- Offline and private: it indexes file names only, never file contents,
  and never modifies, deletes, or moves user files. `strace` shows zero
  network syscalls; no HTTP client in the dependency tree.
- VirusTotal: 0/62 clean on the Linux release binary.

One honest limitation: the first index is slower than Everything's —
24–32 s at 250k, because ZapFind walks the filesystem instead of reading
the NTFS MFT (there is no MFT on Linux). It happens once; after that,
searches are instant. A Windows MFT mode is planned for v1.1.

v0.1.0 ships Windows (installer + portable .zip) and Linux (`.deb` +
AppImage). macOS support and screen-reader support are on the roadmap,
not in this release.

Repo: https://github.com/ZapHive/zapfind-desktop — Apache-2.0.
Feedback and issues welcome.
