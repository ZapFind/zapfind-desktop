# r/linux draft

**Post in:** release week. Re-read r/linux rules on the day of posting.
**Status:** DRAFT — do not post until the v0.1.0 release is live.

## Title

ZapFind v0.1.0 — free, open-source instant file search for Linux (and Windows), finally an Everything-like app for Linux

## Body

If you have ever missed Everything after moving to Linux: ZapFind is a
free, offline, open-source instant file search for Linux and Windows,
written in Rust.

- Type a file name, see it instantly: 9–17 ms substring, 6–9 ms fuzzy
  at 250,000 files (measured on a throttled VM; full tables in the
  repo's `docs/benchmarks.md`).
- 12.7 MB binary, ~40 MB idle memory at 250k files.
- Global hotkey (Ctrl+Alt+Space), tray icon, live watcher (inotify,
  with a fallback when the watch limit is reached), dark/light theme.
- Private by design: it indexes file names only, never file contents,
  and never modifies, deletes, or moves your files. No account, no
  cloud, no telemetry, zero network syscalls.
- Linux packages: `.deb` and AppImage (64-bit). Also a Windows
  installer and portable .zip.

Honest limitation: the first index takes 24–32 s at 250k files — slower
than Everything's ~5 s, because ZapFind walks the filesystem instead of
reading the NTFS MFT. It happens once; after that, searches are instant.

macOS support and screen-reader support are on the roadmap, not in
v0.1.0.

Repo: https://github.com/ZapHive/zapfind-desktop — Apache-2.0.
