<div align="center">

<img src="artwork/logo-app.png" alt="ZapFind logo" width="128" />

# ZapFind

**Find it, fast.**

*Everything, for everyone. On every desktop.*

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE)
[![CI](https://github.com/ZapHive/zapfind-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/ZapHive/zapfind-desktop/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ZapHive/zapfind-desktop?include_prereleases)](https://github.com/ZapHive/zapfind-desktop/releases)
[![Windows](https://img.shields.io/badge/Windows-10%2F11-0078D6?logo=windows)](https://github.com/ZapHive/zapfind-desktop/releases/tag/v0.2.0)
[![Linux](https://img.shields.io/badge/Linux-.deb%20%7C%20AppImage-FCC624?logo=linux)](https://github.com/ZapHive/zapfind-desktop/releases/tag/v0.2.0)
[![macOS](https://img.shields.io/badge/macOS-Apple%20Silicon-000000?logo=apple)](https://github.com/ZapHive/zapfind-desktop/releases/tag/v0.2.0)

**Free, offline, open-source instant file search for Windows, Linux, and macOS.**
Type a file name, see it instantly. No account, no cloud, no telemetry.
Just fast, lightweight Rust.

[Download v0.2.0 (Beta)](#download--v020-beta) · [Why ZapFind?](#why-zapfind) · [Screenshots](#screenshots) · [Usage](#usage) · [Benchmarks](#measured-performance)

</div>

---

![ZapFind demo — type "rep", the result appears instantly](docs/screenshots/demo.gif)

## Why ZapFind?

Everything (voidtools) is the fastest file search on Windows — but it is
Windows-only and closed-source. FSearch is Linux-only. Spotlight is
macOS-only. There is no single free, open-source, instant file search
that runs on more than one desktop. **ZapFind is that app — one app, three
desktops.**

- **Free and open-source** — Apache-2.0.
- **Windows, Linux, and macOS** — one Rust codebase, one search.
- **Full Rust, super lightweight** — egui UI, no Electron, no webview.
  Measured: 12.7 MB binary, 40 MB idle memory at 250,000 files,
  165 ms startup.
- **Offline and private** — your file names never leave your computer.
  We index names, not contents. We never read inside your files. No
  network calls — verified with `strace` (zero network syscalls) and by
  dependency audit.

## Download — v0.2.0 (Beta)

**v0.2.0 is out as a beta pre-release** (13 Dec 2026):
[ZapFind v0.2.0 (Beta)](https://github.com/ZapHive/zapfind-desktop/releases/tag/v0.2.0).
Five packages, plus `SHA256SUMS` — verify before installing
(`sha256sum -c SHA256SUMS` on Linux/macOS,
`Get-FileHash` on Windows).

| Package | Platform | Size | Install |
|---|---|---|---|
| [ZapFind-0.2.0-windows-x86_64-setup.exe](https://github.com/ZapHive/zapfind-desktop/releases/download/v0.2.0/ZapFind-0.2.0-windows-x86_64-setup.exe) | Windows 10/11, 64-bit | 3.0 MB | Run the installer — Start Menu shortcuts and an uninstaller included |
| [ZapFind-0.2.0-windows-x86_64.zip](https://github.com/ZapHive/zapfind-desktop/releases/download/v0.2.0/ZapFind-0.2.0-windows-x86_64.zip) | Windows 10/11, 64-bit | 4.0 MB | Unzip anywhere, run `zapfind.exe` |
| [zapfind_0.2.0_amd64.deb](https://github.com/ZapHive/zapfind-desktop/releases/download/v0.2.0/zapfind_0.2.0_amd64.deb) | Debian / Ubuntu, 64-bit | 4.8 MB | `sudo dpkg -i zapfind_0.2.0_amd64.deb` |
| [ZapFind-0.2.0-x86_64.AppImage](https://github.com/ZapHive/zapfind-desktop/releases/download/v0.2.0/ZapFind-0.2.0-x86_64.AppImage) | Linux, 64-bit | 6.5 MB | `chmod +x ZapFind-0.2.0-x86_64.AppImage` and run it (on systems without FUSE, use `--appimage-extract-and-run`) |
| [ZapFind-0.2.0-arm64.dmg](https://github.com/ZapHive/zapfind-desktop/releases/download/v0.2.0/ZapFind-0.2.0-arm64.dmg) | macOS 11+, Apple Silicon | 4.4 MB | Open the `.dmg`, drag ZapFind to Applications |
| [SHA256SUMS](https://github.com/ZapHive/zapfind-desktop/releases/download/v0.2.0/SHA256SUMS) | — | — | Checksums for all five packages |

> **macOS note:** the `.dmg` is **not code-signed or notarized**
> (no Apple Developer certificate yet). Gatekeeper will warn on first
> launch — right-click (or Control-click) the app and choose **Open**.
> Apple Silicon only; there is no Intel build in v0.2.0. The macOS
> package is built in CI and has not yet been run on a real Mac.

### Build from source

```sh
cargo test            # unit + safety tests (no user file may change)
cargo run --release   # launch the app
cargo run --release --bin zapfind-bench [file-count]  # benchmark harness
```

Requirements: Rust stable (rustup), a C compiler (for the bundled
SQLite). On Linux, the GUI needs the X11/Wayland/GL runtime libraries
(the `.deb` declares them as dependencies). Tray support needs a desktop
with a StatusNotifierItem host (KDE, or GNOME with an extension) —
without one the app runs without a tray icon. See
[`docs/building.md`](docs/building.md) for details.

## Screenshots

Real renders of the app, captured under Xvfb on Linux with sample
files only (no window manager, so no title bar). Dark theme, search
results for `rep`:

![ZapFind search results, dark theme](docs/screenshots/search-dark.png)

Light theme, same search:

![ZapFind search results, light theme](docs/screenshots/search-light.png)

Settings panel (dark theme):

![ZapFind settings panel](docs/screenshots/settings-dark.png)

## Usage

- **Type to search.** Substring search by default (like Everything);
  fuzzy search in Settings. File names match first; folder names match
  through a substring fallback.
- **Enter** — open the selected file with the OS default app.
- **Ctrl+Enter** — open the containing folder.
- **Ctrl+C** — copy the selected file's full path.
- **Global hotkey** — `Ctrl+Alt+Space` by default (change it in
  Settings) to show/hide the window from anywhere.
- **Tray icon** — right-click for Open / Pause / Quit.
- **Live updates** — files created, renamed, or deleted while ZapFind
  runs appear/disappear in results without a rescan.
- **Settings** — search roots, exclude patterns, dark/light theme,
  search mode, hotkey, rescan interval. Saved to a local TOML file.

## Measured performance

250,000 files, Linux VM (4 vCPUs visible, 1.5 shared-CPU quota),
release build. Full tables in
[`docs/benchmarks.md`](docs/benchmarks.md).

| Metric | ZapFind | Target |
|---|---|---|
| First index (250k files) | 24–32 s | 1–3 min |
| Startup (index exists) | 165 ms | ≤ 500 ms |
| Substring search | 9–17 ms | < 50 ms |
| Fuzzy search | 6–9 ms | < 50 ms |
| Idle memory (250k files) | 40 MB | ≤ 50 MB |
| Binary (release) | 12.7 MB | ≤ 15 MB |

At 1,000,000 files: first index ~2 min, startup 1.3 s, fuzzy 45–65 ms,
substring 35–57 ms, idle memory 89 MB (load-only). Search at 1M is at
the 50 ms boundary on this throttled VM and scales with CPU count.

## Honest note: the first index vs Everything

Everything indexes ~250,000 files in about 5 seconds because it reads
the Windows NTFS Master File Table (MFT) directly. ZapFind v1 walks the
filesystem instead — there is no MFT on Linux (ext4/btrfs) or macOS
(APFS), so a cross-platform app has no shortcut for the first index.
**The first index takes longer (24–32 s at 250k, ~2 min at 1M). After
that, searches are instant.**

The first index happens once. After that, ZapFind loads the saved index
from disk and searches in memory — as instant as Everything. A Windows
MFT mode (optional, needs admin) is planned for v1.1 to close this gap
on Windows.

## Features (v0.2.0)

- Instant substring and fuzzy search (file names first, folder names via
  substring fallback).
- Open file with the OS default app, open containing folder, copy path.
- Global hotkey to show/hide the window; system tray icon with menu.
- Live watcher: files created, renamed, or deleted while the app runs
  appear/disappear in results (Linux inotify, with a fallback strategy
  when the watch limit is reached; Windows ReadDirectoryChangesW;
  macOS FSEvents).
- Settings: search roots, exclude patterns, dark/light theme, search
  mode, hotkey, rescan interval — saved to a local TOML file.
- Dark/light theme, file-type icons, clear empty states and error
  messages.
- Safe by design: ZapFind never modifies, deletes, or moves a user
  file. The only files it writes are its own index database
  (`zapfind.db`) and its own config file. Enforced by `tests/safety.rs`
  (checksum comparison before/after indexing).

## Security

- **VirusTotal: 0/62 clean.** The v0.1.0 Linux release binary was
  scanned on 13 Dec 2026: no security vendor flagged it as malicious.
  SHA-256
  `e7c0e4ce997ec9d5e99fb4b3cf39c22081bf3ae501fab5321833a324359244cc`,
  [full report](https://www.virustotal.com/gui/file/e7c0e4ce997ec9d5e99fb4b3cf39c22081bf3ae501fab5321833a324359244cc).

  ![VirusTotal result: 0/62 vendors flagged this file](docs/virustotal.png)

- **Windows binary: 0/68 clean.** The v0.2.0 `zapfind.exe` (from the
  portable `.zip`) was scanned on 13 Dec 2026: no security vendor
  flagged it as malicious. SHA-256
  `94442022abf73005bce13ecc0905406dd10650fcff3e1f0b84b98a29591a01a0`,
  [full report](https://www.virustotal.com/gui/file/94442022abf73005bce13ecc0905406dd10650fcff3e1f0b84b98a29591a01a0).

- **Windows installer: 3/54 flagged (likely false positives).** The
  v0.2.0 NSIS installer was scanned on 13 Dec 2026: 51 vendors found
  nothing, while 3 flagged it with heuristic/ML detections. The
  installer is unsigned and has no reputation yet, a common trigger
  for these detections on NSIS installers; the binary it installs is
  the same one scanned clean above (0/68). SHA-256
  `04e975b0d94eabbc97349567004691cdded3b8994aa241f0f7fb0c0b174f7052`,
  [full report](https://www.virustotal.com/gui/file/04e975b0d94eabbc97349567004691cdded3b8994aa241f0f7fb0c0b174f7052).
  Flagged by: Arctic Wolf, SecureAge, Trapmine.

- **No network.** `strace` shows zero network syscalls; no HTTP client
  in the dependency tree. The index contains file names and paths
  only — never file contents.

See [`SECURITY.md`](SECURITY.md) for how to report a security issue.

## Privacy

- No account, no cloud, no telemetry, no network calls.
- The index contains file names and paths only — never file contents.
- The index is stored locally on your computer.

## Roadmap

What is **not** in v0.2.0 yet. These are planned, not shipped — do not
expect them in this release.

- **Screen-reader support (AccessKit) — not yet available.** The v0.2.0
  UI is not readable by screen readers (NVDA, JAWS, VoiceOver, Orca):
  AccessKit is not enabled in the current glow-renderer build. Screen
  reader support is planned for a later release. Until then, ZapFind
  makes no accessibility claim.
- **Windows MFT mode — planned for v1.1.** An optional Windows mode
  that reads the NTFS Master File Table (needs admin) to close the
  first-index gap with Everything.
- **Full / Extended UI (later)** — prettier UI, possibly GPUI, extra
  features. Only after v0.2.0 is finished and running smoothly. No
  scope creep before then.

The product name is ZapFind — always, in every place.

## Status

**v0.2.0 (Beta) is released** — 13 Dec 2026, as a GitHub pre-release:
[ZapFind v0.2.0 (Beta)](https://github.com/ZapHive/zapfind-desktop/releases/tag/v0.2.0).
Windows, Linux, and macOS CI are green, all 47 tests pass (41 library +
6 safety), and the release workflow builds and uploads the Windows
installer (`.exe`) and portable `.zip`, the Linux `.deb` and AppImage,
and the macOS `.dmg` (Apple Silicon, unsigned). The Linux release
binary was scanned clean on VirusTotal (0/62). See
[`docs/fase-2-verification.md`](docs/fase-2-verification.md) for the
full verification record, including what is **not** verified yet: no
clean-machine test on Windows or macOS, no real-desktop end-to-end test
of open file/folder, copy path, hotkey, or tray on a real Mac, and the
macOS package has not yet been run on a real Mac.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Bug reports and security issues:
see [SECURITY.md](SECURITY.md).

## License

Apache-2.0. See `LICENSE` in this repository.
