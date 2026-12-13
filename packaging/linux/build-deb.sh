#!/bin/sh
# Build the ZapFind .deb package for Linux (amd64) from the local release binary.
# Usage: packaging/linux/build-deb.sh [version] [output-dir]
# Defaults: version 0.1.0, output dist/
# SPDX-License-Identifier: Apache-2.0
set -eu
cd "$(dirname "$0")/../.."

VERSION="${1:-0.1.0}"
OUTDIR="${2:-dist}"
BIN="target/release/zapfind"

if [ ! -x "$BIN" ]; then
    echo "error: $BIN not found — run 'cargo build --release' first" >&2
    exit 1
fi

# The binary links only libc/libm/libgcc directly; the X11/Wayland/GL
# libraries are loaded at runtime with dlopen (verified: the GUI aborts
# with 'Library libxkbcommon-x11.so could not be loaded' when
# libxkbcommon-x11-0 is missing). They are declared as Depends so a
# fresh install works out of the box.
PKGDIR="$(mktemp -d)/zapfind_${VERSION}_amd64"
mkdir -p "$PKGDIR/DEBIAN" "$PKGDIR/usr/bin" \
    "$PKGDIR/usr/share/applications" \
    "$PKGDIR/usr/share/icons/hicolor/256x256/apps" \
    "$PKGDIR/usr/share/doc/zapfind"
chmod 755 "$PKGDIR" "$PKGDIR/DEBIAN"

cp "$BIN" "$PKGDIR/usr/bin/zapfind"
chmod 755 "$PKGDIR/usr/bin/zapfind"
cp packaging/linux/zapfind.desktop "$PKGDIR/usr/share/applications/zapfind.desktop"
cp artwork/logo-app.png "$PKGDIR/usr/share/icons/hicolor/256x256/apps/zapfind.png"
cat > "$PKGDIR/usr/share/doc/zapfind/copyright" << 'EOF'
ZapFind — instant file search for Windows, Linux, and macOS.
Copyright ZapFind Contributors. Licensed under the Apache License 2.0
(https://www.apache.org/licenses/LICENSE-2.0). The full licence text
is in the LICENSE file of the ZapFind repository.
EOF

cat > "$PKGDIR/DEBIAN/control" << EOF
Package: zapfind
Version: $VERSION
Section: utils
Priority: optional
Architecture: amd64
Maintainer: ZapFind Contributors <https://github.com/ZapFind/zapfind-desktop>
Homepage: https://github.com/ZapFind/zapfind-desktop
Depends: libc6, libgcc-s1, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libgl1, libegl1, libwayland-client0
Description: Instant file search for the desktop
 ZapFind is a free, offline, open-source instant file search.
 Type a file name, see it instantly. No account, no cloud,
 no telemetry. It indexes file names only, never file contents,
 and never modifies, deletes, or moves user files.
EOF

mkdir -p "$OUTDIR"
dpkg-deb --build "$PKGDIR" "$OUTDIR/zapfind_${VERSION}_amd64.deb"
rm -rf "$(dirname "$PKGDIR")"
echo "Built: $OUTDIR/zapfind_${VERSION}_amd64.deb"
ls -lh "$OUTDIR/zapfind_${VERSION}_amd64.deb"
sha256sum "$OUTDIR/zapfind_${VERSION}_amd64.deb"
