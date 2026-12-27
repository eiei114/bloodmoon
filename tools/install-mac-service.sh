#!/bin/bash
# Installs sk-send as a login service on this Mac:
#   ~/Applications/sakusaku-send.app            the sender, as an app bundle so macOS can list it by name
#   ~/Library/LaunchAgents/dev.sakusaku.send.plist   starts it at login and keeps it running
#   ~/Library/Logs/sakusaku/sk-send.log         its log
# macOS must allow it twice in System Settings > Privacy & Security: "Screen & System Audio Recording"
# and "Accessibility". Until both are on, the service waits and a sender started by hand keeps working;
# once they are on, the service takes over by itself within about ten seconds.
#
# The app is signed with the first code signing identity in the keychain (or SK_SIGN_IDENTITY), so that
# the permissions stay valid when a new build is installed. Without an identity the signature is ad hoc
# and the permissions belong to that exact build: after an update they must be switched off and on again.
# usage: tools/install-mac-service.sh            install or update
#        tools/install-mac-service.sh remove     stop and remove the service (the app bundle stays)
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
APP="$HOME/Applications/sakusaku-send.app"
PLIST="$HOME/Library/LaunchAgents/dev.sakusaku.send.plist"
LABEL=dev.sakusaku.send
launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
if [ "$1" = remove ]; then rm -f "$PLIST"; echo "removed the service; $APP is left in place"; exit 0; fi

# Which sender goes into the app: the Blood one (send-blood/, the default) or the Rust one
# (core/, with SK_SENDER=rust). They do the same and measure the same.
if [ "${SK_SENDER:-blood}" = rust ]; then
    (cd "$ROOT" && make >/dev/null && cd core && cargo build --release --bin sk-send 2>&1 | grep -E '^(error|warning)' || true)
    BIN="$ROOT/core/target/release/sk-send"
else
    "$ROOT/tools/build-send-blood.sh" >/dev/null
    BIN="$ROOT/send-blood/bin/sk-send"
fi
mkdir -p "$APP/Contents/MacOS" "$HOME/Library/LaunchAgents" "$HOME/Library/Logs/sakusaku"
cp "$BIN" "$APP/Contents/MacOS/sakusaku-send"
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$LABEL</string>
<key>CFBundleName</key><string>sakusaku-send</string>
<key>CFBundleExecutable</key><string>sakusaku-send</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.4</string>
<key>CFBundleVersion</key><string>4</string>
<key>NSAudioCaptureUsageDescription</key><string>Sends the sound of this Mac to the sakusaku viewer.</string>
<key>LSUIElement</key><true/>
</dict></plist>
EOF
IDENTITY=${SK_SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null | awk -F'"' '/"/ { print $2; exit }')}
codesign --force --sign "${IDENTITY:--}" --identifier "$LABEL" "$APP" 2>/dev/null || { IDENTITY=; codesign --force --sign - --identifier "$LABEL" "$APP" 2>/dev/null; }
echo "signed: ${IDENTITY:-ad hoc}"
# macOS ties a permission to the signature it was given to. When that changed, the old entries would
# stay in System Settings switched on without working: forget them, so that the app asks again.
if [ -n "$BEFORE" ] && [ "$BEFORE" != "$(requirement)" ]; then
    tccutil reset All "$LABEL" >/dev/null 2>&1 || true
    rm -f "$HOME/Library/Application Support/sakusaku/waiting"
    echo "the signature changed: the permissions must be given again"
fi
cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>$LABEL</string>
<key>ProgramArguments</key><array><string>$APP/Contents/MacOS/sakusaku-send</string><string>--service</string></array>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><true/>
<key>ThrottleInterval</key><integer>10</integer>
<key>ProcessType</key><string>Interactive</string>
<key>LimitLoadToSessionType</key><string>Aqua</string>
<key>StandardOutPath</key><string>$HOME/Library/Logs/sakusaku/sk-send.log</string>
<key>StandardErrorPath</key><string>$HOME/Library/Logs/sakusaku/sk-send.log</string>
</dict></plist>
EOF
# Have macOS show its two permission dialogs and list the app (does nothing once it has been asked).
open -n "$APP" --args --ask
launchctl bootstrap "gui/$(id -u)" "$PLIST"
echo "installed: $APP, $PLIST (the ${SK_SENDER:-blood} sender)"
