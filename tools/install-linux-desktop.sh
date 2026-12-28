#!/bin/bash
# Puts bloodmoon into the application menu of this user, with its icon:
#   ~/.local/share/applications/bloodmoon.desktop            the launcher
#   ~/.local/share/applications/dev.bloodmoon.view.desktop   gives the stream window its icon (not listed)
#   ~/.local/share/icons/hicolor/...                         the icon
# usage: tools/install-linux-desktop.sh           install or update
#        tools/install-linux-desktop.sh remove    take it out again
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONS="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor"
if [ "$1" = remove ]; then
    rm -f "$APPS/bloodmoon.desktop" "$APPS/dev.bloodmoon.view.desktop" "$ICONS/scalable/apps/bloodmoon.svg" "$ICONS/256x256/apps/bloodmoon.png"
    echo removed
    exit 0
fi
[ -x "$ROOT/ui-blood/bin/bloodmoon" ] || { echo "build the launcher first: tools/build-ui-blood.sh"; exit 1; }
mkdir -p "$APPS" "$ICONS/scalable/apps" "$ICONS/256x256/apps"
cp "$ROOT/docs/brand/bloodmoon-icon.svg" "$ICONS/scalable/apps/bloodmoon.svg"
cp "$ROOT/docs/brand/bloodmoon-icon-256.png" "$ICONS/256x256/apps/bloodmoon.png"
cat > "$APPS/bloodmoon.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=bloodmoon
Comment=Operate a Mac that runs bloodmoon-send
Exec=$ROOT/ui-blood/bin/bloodmoon
Icon=bloodmoon
Terminal=false
Categories=Network;RemoteAccess;
StartupWMClass=bloodmoon
EOF
# A window finds its icon through the desktop entry named like its application id.
cat > "$APPS/dev.bloodmoon.view.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=bloodmoon stream
Exec=$ROOT/ui-blood/bin/bloodmoon
Icon=bloodmoon
Terminal=false
NoDisplay=true
StartupWMClass=dev.bloodmoon.view
EOF
command -v update-desktop-database >/dev/null && update-desktop-database "$APPS" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$ICONS" 2>/dev/null || true
echo "installed: $APPS/bloodmoon.desktop, the icon in $ICONS"
