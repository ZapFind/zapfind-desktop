# r/opensource draft

**Post in:** release week. Re-read r/opensource rules on the day of
posting.
**Status:** DRAFT — do not post until the v0.1.0 release is live.

## Title

ZapFind v0.1.0 — free, open-source instant file search for Windows and Linux (Rust, Apache-2.0)

## Body

ZapFind is an open-source (Apache-2.0) instant file search for Windows
and Linux — an open alternative to Everything, which is Windows-only and
closed-source.

- Full Rust, egui UI, no Electron. 12.7 MB binary, ~40 MB idle memory
  at 250,000 files.
- Instant substring and fuzzy search (6–9 ms fuzzy at 250k, measured).
- Offline and private: indexes file names only, never contents; no
  account, no cloud, no telemetry; zero network syscalls.
- Global hotkey, tray icon, live watcher, dark/light theme.
- Linux: `.deb` and AppImage. Windows: installer and portable .zip.
- VirusTotal: 0/62 clean on the Linux release binary.

Honest limitation: the first index is slower than Everything's
(24–32 s at 250k) because ZapFind walks the filesystem instead of
reading the NTFS MFT. It happens once; after that, searches are instant.
A Windows MFT mode is planned for v1.1.

macOS support and screen-reader support are on the roadmap, not in
v0.1.0. Contributions welcome — see CONTRIBUTING.md in the repo.

Repo: https://github.com/ZapHive/zapfind-desktop
