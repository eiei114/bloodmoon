#!/bin/bash
# Installs bloodmoon-send as a login service on this Mac:
#   ~/Applications/bloodmoon-send.app            the sender, as an app bundle so macOS can list it by name
#   ~/Library/LaunchAgents/dev.bloodmoon.send.plist   starts it at login and keeps it running
#   ~/Library/Logs/bloodmoon/send.log         its log
# macOS must allow it twice in System Settings > Privacy & Security: "Screen & System Audio Recording"
# and "Accessibility". Until both are on, the service waits and a sender started by hand keeps working;
# once they are on, the service takes over by itself within about ten seconds.
#
# The app is signed with the first code signing identity in the keychain (or BLOODMOON_SIGN_IDENTITY), so that
# the permissions stay valid when a new build is installed. Without an identity the signature is ad hoc
# and the permissions belong to that exact build: after an update they must be switched off and on again.
# usage: tools/install-mac-service.sh            install or update
#        tools/install-mac-service.sh remove     stop and remove the service (the app bundle stays)
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
APP="$HOME/Applications/bloodmoon-send.app"
PLIST="$HOME/Library/LaunchAgents/dev.bloodmoon.send.plist"
LABEL=dev.bloodmoon.send
launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
if [ "$1" = remove ]; then rm -f "$PLIST"; echo "removed the service; $APP is left in place"; exit 0; fi

"$ROOT/tools/build-send-blood.sh" >/dev/null
BIN="$ROOT/send-blood/bin/bloodmoon-send"
mkdir -p "$APP/Contents/MacOS" "$HOME/Library/LaunchAgents" "$HOME/Library/Logs/bloodmoon"
# Inside the app the program has a name of its own, so that the service can tell a sender that was
# started by hand (bloodmoon-send) from itself when it takes over the port.
cp "$BIN" "$APP/Contents/MacOS/bloodmoon-send-service"
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$LABEL</string>
<key>CFBundleName</key><string>bloodmoon-send</string>
<key>CFBundleExecutable</key><string>bloodmoon-send-service</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.5</string>
<key>CFBundleVersion</key><string>5</string>
<key>NSAudioCaptureUsageDescription</key><string>Sends the sound of this Mac to the bloodmoon viewer.</string>
<key>LSUIElement</key><true/>
</dict></plist>
EOF
# The icon: an .icns made from the 1024 pixel picture in docs/brand.
ICONSET=$(mktemp -d)/AppIcon.iconset
mkdir -p "$ICONSET" "$APP/Contents/Resources"
for size in 16 32 128 256 512; do
    sips -z $size $size "$ROOT/docs/brand/bloodmoon-icon-macos-1024.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) "$ROOT/docs/brand/bloodmoon-icon-macos-1024.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"
rm -rf "$(dirname "$ICONSET")"
IDENTITY=${BLOODMOON_SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null | awk -F'"' '/"/ { print $2; exit }')}
codesign --force --sign "${IDENTITY:--}" --identifier "$LABEL" "$APP" 2>/dev/null || { IDENTITY=; codesign --force --sign - --identifier "$LABEL" "$APP" 2>/dev/null; }
echo "signed: ${IDENTITY:-ad hoc}"
# macOS ties a permission to the signature it was given to. When that changed, the old entries would
# stay in System Settings switched on without working: forget them, so that the app asks again.
if [ -n "$BEFORE" ] && [ "$BEFORE" != "$(requirement)" ]; then
    tccutil reset All "$LABEL" >/dev/null 2>&1 || true
    rm -f "$HOME/Library/Application Support/bloodmoon/waiting"
    echo "the signature changed: the permissions must be given again"
fi
cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>$LABEL</string>
<key>ProgramArguments</key><array><string>$APP/Contents/MacOS/bloodmoon-send-service</string><string>--service</string></array>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><true/>
<key>ThrottleInterval</key><integer>10</integer>
<key>ProcessType</key><string>Interactive</string>
<key>LimitLoadToSessionType</key><string>Aqua</string>
<key>StandardOutPath</key><string>$HOME/Library/Logs/bloodmoon/send.log</string>
<key>StandardErrorPath</key><string>$HOME/Library/Logs/bloodmoon/send.log</string>
</dict></plist>
EOF
# Have macOS show its two permission dialogs and list the app (does nothing once it has been asked).
open -n "$APP" --args --ask
launchctl bootstrap "gui/$(id -u)" "$PLIST"
echo "installed: $APP, $PLIST"
