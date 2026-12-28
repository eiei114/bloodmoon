#!/bin/bash
# Installs bloodmoon-send.app from the mounted DMG as a login service on this Mac.
# Double-click "Install bloodmoon-send.command" on the disk image, or run this script from a terminal.
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
APP_SRC="$HERE/bloodmoon-send.app"
APP="$HOME/Applications/bloodmoon-send.app"
PLIST="$HOME/Library/LaunchAgents/dev.bloodmoon.send.plist"
LABEL=dev.bloodmoon.send
[ -d "$APP_SRC" ] || { echo "bloodmoon-send.app is missing beside this script; run this from the mounted DMG"; exit 1; }

BEFORE=""
if [ -d "$APP" ]; then
    BEFORE=$(codesign -dr - "$APP" 2>&1 | sed -n 's/.*designated => //p' || true)
fi
launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
mkdir -p "$HOME/Applications" "$HOME/Library/LaunchAgents" "$HOME/Library/Logs/bloodmoon"
rm -rf "$APP"
ditto "$APP_SRC" "$APP"
AFTER=$(codesign -dr - "$APP" 2>&1 | sed -n 's/.*designated => //p' || true)
if [ -n "$BEFORE" ] && [ "$BEFORE" != "$AFTER" ]; then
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
open -n "$APP" --args --ask
launchctl bootstrap "gui/$(id -u)" "$PLIST"
echo "installed: $APP, $PLIST"
echo "Allow bloodmoon-send in System Settings > Privacy & Security:"
echo "  - Screen & System Audio Recording"
echo "  - Accessibility"
