# Packaging — ZapFind v0.2.0

Release packages for v0.2.0 (Windows + Linux + macOS). v0.1.0 shipped
Windows + Linux only; macOS arrives in v0.2.0.

## What is built

| Package | Built by | Where it is built |
|---|---|---|
| `ZapFind-0.2.0-windows-x86_64.zip` (portable, contains `zapfind.exe`) | `packaging/windows/make-portable.ps1` | CI `windows-latest` (or any Windows machine) |
| `ZapFind-0.2.0-windows-x86_64-setup.exe` (NSIS installer) | `packaging/windows/zapfind.nsi` + `makensis` | CI `windows-latest`, only if NSIS is installed |
| `zapfind_0.2.0_amd64.deb` | `packaging/linux/build-deb.sh` | CI `ubuntu-latest` (or this Linux VM) |
| `ZapFind-0.2.0-x86_64.AppImage` | `packaging/linux/build-appimage.sh` | CI `ubuntu-latest` (or this Linux VM) |
| `ZapFind-0.2.0-arm64.dmg` (Apple Silicon) | `packaging/macos/build-dmg.sh` | CI `macos-latest` (or any Mac) |
| `SHA256SUMS` | the release workflow | combined from all three jobs |

Every release file has a SHA-256 checksum. Verify a download with
`sha256sum -c SHA256SUMS` (Linux) or `shasum -a 256 <file>` (macOS)
before installing it.

## macOS (.dmg) — unsigned

The `.dmg` is **not code-signed or notarized**: ZapFind has no Apple
Developer certificate. On first launch Gatekeeper warns that Apple
cannot check the app for malicious software. Open it with right-click
(Control-click) on `ZapFind.app` > Open, then Open again in the
dialog. The `.dmg` is Apple Silicon (`arm64`) only — `macos-latest`
runners are Apple Silicon; there is no Intel build.

```sh
cargo build --release
sh packaging/macos/build-dmg.sh 0.2.0 dist   # macOS only (needs hdiutil, sips, iconutil)
```

## Build locally (Linux)

```sh
cargo build --release
./packaging/linux/build-deb.sh 0.2.0 dist
./packaging/linux/build-appimage.sh 0.2.0 dist   # downloads appimagetool
cd dist && sha256sum zapfind_*_amd64.deb ZapFind-*-x86_64.AppImage > SHA256SUMS
```

## Build on Windows

```powershell
cargo build --release
.\packaging\windows\make-portable.ps1 -Version 0.2.0
# Installer (only if NSIS is installed). makensis resolves relative
# paths from the script's directory, so pass absolute paths:
& "C:\Program Files (x86)\NSIS\makensis.exe" /DVERSION=0.2.0 "/DEXE=$PWD\target\release\zapfind.exe" "/DOUTFILE=$PWD\dist\ZapFind-0.2.0-windows-x86_64-setup.exe" .\packaging\windows\zapfind.nsi
```

## What was verified on this VM (13 Dec 2026)

- `.deb`: built (4,791,078 bytes), installed with `dpkg -i`, the
  installed `/usr/bin/zapfind` launched and showed the real GUI under
  Xvfb, then removed with `dpkg -r`. Verified.
- `AppImage`: built (6,478,328 bytes, 6.2 MB). Direct execution
  fails without FUSE (`fuse: device not found`) — expected on a
  system without FUSE. `--appimage-extract-and-run` launched the real
  GUI under Xvfb. Verified that way.
- Windows portable `.zip` and NSIS installer: **not built here**. There
  is no Windows target, no MinGW cross-compiler, and no NSIS on this
  Linux VM. Both are built by the `windows` job in
  `.github/workflows/release.yml` on `windows-latest`. The PowerShell
  script and the `.nsi` file are included in the repo but have not
  been executed anywhere yet — the first Windows CI run is the
  verification. The installer is skipped (with a warning, not a fake
  file) if `makensis` is not found on the runner.

## Release process

1. Merge the release workflow (`.github/workflows/release.yml`) to
   `main` via pull request — workflow files cannot be pushed through
   the GitHub App, they need the PR route.
2. Tag the release: `git tag v0.2.0 && git push origin v0.2.0`.
   The workflow then builds all packages and creates the GitHub
   Release with the files and `SHA256SUMS` attached.
3. Do not cut a release from an unverified phase, and do not upload
   a package that was not built by CI.

## Notes

- The Linux binary links only libc/libm/libgcc directly; the X11,
  Wayland, and GL libraries are loaded at runtime with `dlopen`. The
  `.deb` therefore declares them as `Depends`
  (`libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libgl1,
  libegl1, libwayland-client0`) so a fresh install works. Verified:
  without `libxkbcommon-x11-0` the GUI aborts at startup.
- `dist/` is gitignored. Release files live in `dist/` locally and as
  CI artifacts / GitHub Release assets — never committed to the repo.
