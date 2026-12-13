# r/selfhosted draft

**Post in:** release week. Check r/selfhosted's self-promotion rules
first — some communities require a specific flair or limit
self-promotion to one post; follow whatever the rules say on the day.
**Status:** DRAFT — do not post until the v0.1.0 release is live.

## Title

ZapFind — self-contained, offline instant file search (Rust, no cloud, no account)

## Body

ZapFind is a free, open-source instant file search for Windows and
Linux. It runs entirely on your own machine: no server, no account, no
cloud, no telemetry.

- Type a file name, see it instantly (6–9 ms fuzzy, 9–17 ms substring
  at 250,000 files, measured).
- 12.7 MB binary, ~40 MB idle memory at 250k files.
- Indexes file names only — never file contents — and never modifies,
  deletes, or moves your files. The index is a local SQLite file.
- Global hotkey, tray icon, live watcher, dark/light theme.
- Linux: `.deb` and AppImage. Windows: installer and portable .zip.

The trade-off, stated plainly: the first index takes 24–32 s at 250k
files (it walks the filesystem; there is no MFT shortcut on Linux).
After that first index, searches are instant.

macOS support and screen-reader support are on the roadmap, not in
v0.1.0.

Repo: https://github.com/ZapHive/zapfind-desktop — Apache-2.0.
