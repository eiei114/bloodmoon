#!/bin/bash
# Renders the PNGs in docs/brand from the SVGs beside them (macOS: sips reads SVG).
# The SVGs are the source; run this after changing one.
set -e
cd "$(dirname "$0")/../docs/brand"
tmp=$(mktemp -d)
sips -s format png bloodmoon-icon.svg --out "$tmp/icon.png" >/dev/null
sips -Z 256 "$tmp/icon.png" --out bloodmoon-icon-256.png >/dev/null
sips -s format png bloodmoon-icon-macos.svg --out bloodmoon-icon-macos-1024.png >/dev/null
sips -s format png social-preview.svg --out social-preview.png >/dev/null
rm -rf "$tmp"
ls -la *.png | awk '{ print $5, $9 }'
