# Show HN draft

**Post on:** release day, Tuesday–Thursday, 08:00–10:00 EST.
**URL:** https://news.ycombinator.com/submit
**Status:** DRAFT — do not post until the v0.1.0 release is live.

## Title

Show HN: ZapFind – Free, open-source instant file search for Windows and Linux (Rust)

## URL

https://github.com/ZapFind/zapfind-desktop

## Text (first comment, posted by the author right after submitting)

Hi HN. I built ZapFind because Everything is the best file search on
Windows — and it is Windows-only and closed-source. ZapFind is a free,
offline, open-source instant file search for Windows and Linux, written
in Full Rust (egui, no Electron).

What it does: type a file name, see it instantly. Substring and fuzzy
search, global hotkey, tray icon, live watcher. It indexes file names
only — never file contents — and never modifies, deletes, or moves your
files. No account, no cloud, no telemetry. The release binary is
12.7 MB and idles at ~40 MB with 250,000 files indexed.

The honest part: the first index is slower than Everything. Everything
reads the NTFS MFT and indexes 250k files in ~5 seconds; ZapFind walks
the filesystem, so the first index takes 24–32 seconds at 250k. It
happens once — after that, searches are 6–9 ms (fuzzy) and 9–17 ms
(substring) at 250k. A Windows MFT mode is planned for v1.1.

Not in v0.1.0: macOS support and screen-reader support. Both are on the
roadmap (see the README), not in this release. Linux packages are a
`.deb` and an AppImage; Windows has an installer and a portable .zip.

Happy to answer technical questions — especially about the first-index
trade-off, the fuzzy search (name-only top-k scan), and the memory
work (single arena string, 10k-entry streaming batches).

## Notes for the author

- Be ready to answer about the first index vs Everything — answer
  honestly, do not defend the slower number.
- Do not claim macOS or screen-reader support in replies.
- Link the benchmarks doc (docs/benchmarks.md) when asked for numbers.
