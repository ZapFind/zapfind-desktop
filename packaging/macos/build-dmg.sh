#!/bin/sh
# Build the ZapFind .dmg package for macOS (Apple Silicon, arm64) from the
# local release binary.
# Usage: packaging/macos/build-dmg.sh [version] [output-dir]
# Defaults: version 0.2.0, output dist/
# Requires: macOS with hdiutil, sips, iconutil (all ship with macOS).
# Run through sh: the script is mode 644 in the repo (snapshot pushes
# do not preserve the executable bit), so ./build-dmg.sh would fail
# with "Permission denied" — the release workflow calls it via sh.
#
# The .dmg is NOT code-signed or notarized: ZapFind has no Apple
# Developer certificate. On first launch Gatekeeper warns that Apple
# cannot check the app for malicious software; users open it with
# right-click (Control-click) > Open. This is documented in README.md.
# SPDX-License-Identifier: Apache-2.0
set -eu
cd "$(dirname "$0")/../.."

VERSION="${1:-0.2.0}"
OUTDIR="${2:-dist}"
BIN="target/release/zapfind"
APP_NAME="ZapFind"

if [ ! -x "$BIN" ]; then
    echo "error: $BIN not found — run 'cargo build --release' first" >&2
    exit 1
fi
command -v hdiutil >/dev/null 2>&1 || {
    echo "error: hdiutil not found — this script only runs on macOS" >&2
    exit 1
}

WORK="$(mktemp -d)"
APP="$WORK/$APP_NAME.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

cp "$BIN" "$APP/Contents/MacOS/zapfind"
chmod 755 "$APP/Contents/MacOS/zapfind"

# App icon from the repo logo (1600x1600 PNG). iconutil needs a
# .iconset with the standard sizes; sips resizes the logo for each.
ICON_OK=0
if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1 \
    && [ -f artwork/logo-app.png ]; then
    ICONSET="$WORK/zapfind.iconset"
    mkdir -p "$ICONSET"
    for size in 16 32 128 256 512; do
        sips -z "$size" "$size" artwork/logo-app.png \
            --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
        double=$((size * 2))
        sips -z "$double" "$double" artwork/logo-app.png \
            --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
    done
    if iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/zapfind.icns" 2>/dev/null; then
        ICON_OK=1
    else
        echo "warning: iconutil failed — building without a custom icon" >&2
    fi
else
    echo "warning: sips/iconutil or artwork/logo-app.png missing — building without a custom icon" >&2
fi

# Info.plist. The icon key is only written when the .icns was built.
if [ "$ICON_OK" = 1 ]; then
    ICON_KEY="	<key>CFBundleIconFile</key>
	<string>zapfind</string>"
else
    ICON_KEY=""
fi
cat > "$APP/Contents/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key>
	<string>ZapFind</string>
	<key>CFBundleDisplayName</key>
	<string>ZapFind</string>
	<key>CFBundleIdentifier</key>
	<string>io.github.ZapFind.zapfind-desktop</string>
	<key>CFBundleVersion</key>
	<string>$VERSION</string>
	<key>CFBundleShortVersionString</key>
	<string>$VERSION</string>
	<key>CFBundleExecutable</key>
	<string>zapfind</string>
$ICON_KEY
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>LSMinimumSystemVersion</key>
	<string>11.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
</dict>
</plist>
EOF

mkdir -p "$OUTDIR"
DMG="$OUTDIR/ZapFind-${VERSION}-arm64.dmg"
hdiutil create -volname "ZapFind $VERSION" -srcfolder "$APP" \
    -ov -format UDZO "$DMG" >/dev/null
rm -rf "$WORK"
echo "Built: $DMG"
ls -lh "$DMG"
shasum -a 256 "$DMG"
