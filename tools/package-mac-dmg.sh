#!/bin/bash
# Builds a DMG for the macOS sender: bloodmoon-send.app, an installer script and a short readme.
# The app is ad hoc signed unless a code signing identity is available (or BLOODMOON_SIGN_IDENTITY).
# usage: tools/package-mac-dmg.sh
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
if [ "$(uname -s)" != Darwin ]; then
    echo "bloodmoon: DMG packaging runs on macOS" >&2
    exit 1
fi
VERSION=${BLOODMOON_VERSION:-$(tr -d '\n\r' < "$ROOT/VERSION")}
BUILD=${BLOODMOON_BUILD:-1}
OUT="$ROOT/dist"
NAME="bloodmoon-send-$VERSION"
DMG="$OUT/$NAME.dmg"
LABEL=dev.bloodmoon.send

"$ROOT/tools/build-send-blood.sh" >/dev/null
mkdir -p "$OUT"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT

APP="$STAGE/bloodmoon-send.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$ROOT/send-blood/bin/bloodmoon-send" "$APP/Contents/MacOS/bloodmoon-send-service"
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$LABEL</string>
<key>CFBundleName</key><string>bloodmoon-send</string>
<key>CFBundleExecutable</key><string>bloodmoon-send-service</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>$BUILD</string>
<key>NSAudioCaptureUsageDescription</key><string>Sends the sound of this Mac to the bloodmoon viewer.</string>
<key>LSUIElement</key><true/>
</dict></plist>
EOF
ICONSET=$(mktemp -d)/AppIcon.iconset
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
    sips -z $size $size "$ROOT/docs/brand/bloodmoon-icon-macos-1024.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) "$ROOT/docs/brand/bloodmoon-icon-macos-1024.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"
rm -rf "$(dirname "$ICONSET")"

IDENTITY=${BLOODMOON_SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null | awk -F'"' '/"/ { print $2; exit }')}
if ! codesign --force --sign "${IDENTITY:--}" --identifier "$LABEL" "$APP" 2>/dev/null; then
    IDENTITY=
    codesign --force --sign - --identifier "$LABEL" "$APP"
fi
echo "signed: ${IDENTITY:-ad hoc}"

cp "$ROOT/packaging/mac/install-bloodmoon-send.sh" "$STAGE/Install bloodmoon-send.command"
chmod 755 "$STAGE/Install bloodmoon-send.command"
cat > "$STAGE/README.txt" <<EOF
bloodmoon-send $VERSION

Double-click "Install bloodmoon-send.command" to install the sender as a login
service. It copies bloodmoon-send.app to ~/Applications and registers
dev.bloodmoon.send with launchd. Allow it in System Settings > Privacy &
Security under Screen & System Audio Recording and Accessibility.
EOF

rm -f "$DMG" "$DMG.sha256"
hdiutil create -volname "bloodmoon-send $VERSION" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
if [ -n "$IDENTITY" ] && [ "$IDENTITY" != "-" ]; then
    codesign --force --sign "$IDENTITY" "$DMG" 2>/dev/null || true
fi
if command -v shasum >/dev/null; then
    (cd "$OUT" && shasum -a 256 "$NAME.dmg" > "$NAME.dmg.sha256")
fi
echo "$DMG"
