#!/bin/sh
# Build the ZapFind AppImage for Linux (x86_64) from the local release binary.
# Usage: packaging/linux/build-appimage.sh [version] [output-dir]
# Defaults: version 0.2.0, output dist/
# Requires: appimagetool (downloaded automatically if APPIMAGETOOL is not set),
#   mksquashfs (squashfs-tools). No FUSE is needed to build; to run the
#   AppImage on a system without FUSE, use --appimage-extract-and-run.
# SPDX-License-Identifier: Apache-2.0
set -eu
cd "$(dirname "$0")/../.."

VERSION="${1:-0.2.0}"
OUTDIR="${2:-dist}"
BIN="target/release/zapfind"

if [ ! -x "$BIN" ]; then
    echo "error: $BIN not found — run 'cargo build --release' first" >&2
    exit 1
fi
command -v mksquashfs >/dev/null 2>&1 || {
    echo "error: mksquashfs not found — install squashfs-tools" >&2
    exit 1
}

TOOL="${APPIMAGETOOL:-}"
if [ -z "$TOOL" ]; then
    TOOL_DIR="$(mktemp -d)/appimagetool"
    mkdir -p "$TOOL_DIR"
    echo "Downloading appimagetool..."
    curl -sL -o "$TOOL_DIR/appimagetool.AppImage" \
        https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
    chmod +x "$TOOL_DIR/appimagetool.AppImage"
    (cd "$TOOL_DIR" && ./appimagetool.AppImage --appimage-extract >/dev/null 2>&1)
    TOOL="$TOOL_DIR/squashfs-root/AppRun"
fi

APPDIR="$(mktemp -d)/ZapFind.AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/metainfo"
cp "$BIN" "$APPDIR/usr/bin/zapfind"
chmod 755 "$APPDIR/usr/bin/zapfind"
cp packaging/linux/zapfind.desktop "$APPDIR/zapfind.desktop"
cp artwork/logo-app.png "$APPDIR/zapfind.png"
cp artwork/logo-app.png "$APPDIR/.DirIcon"
ln -sf usr/bin/zapfind "$APPDIR/AppRun"
cat > "$APPDIR/usr/share/metainfo/io.github.ZapFind.zapfind-desktop.appdata.xml" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>io.github.ZapFind.zapfind-desktop</id>
  <name>ZapFind</name>
  <summary>Instant file search — find it, fast.</summary>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>Apache-2.0</project_license>
  <description>
    <p>ZapFind is a free, offline, open-source instant file search.
    Type a file name, see it instantly. No account, no cloud, no
    telemetry. It indexes file names only, never file contents, and
    never modifies, deletes, or moves user files.</p>
  </description>
  <url type="homepage">https://github.com/ZapFind/zapfind-desktop</url>
  <releases>
    <release version="$VERSION" date="2026-12-13">
      <description><p>macOS support and the Windows installer.</p></description>
    </release>
  </releases>
</component>
EOF

mkdir -p "$OUTDIR"
# AppImages are run by other users: the AppDir must be world-readable.
chmod -R a+rX "$APPDIR"
ARCH=x86_64 "$TOOL" -n "$APPDIR" "$OUTDIR/ZapFind-${VERSION}-x86_64.AppImage"
rm -rf "$(dirname "$APPDIR")"
echo "Built: $OUTDIR/ZapFind-${VERSION}-x86_64.AppImage"
ls -lh "$OUTDIR/ZapFind-${VERSION}-x86_64.AppImage"
sha256sum "$OUTDIR/ZapFind-${VERSION}-x86_64.AppImage"
