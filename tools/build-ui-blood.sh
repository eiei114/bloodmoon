#!/bin/bash
# Builds the Blood launcher. pkg/ui only builds for Linux from inside a Blood checkout, so the
# sources are copied into its apps/ folder first.
# usage: tools/build-ui-blood.sh   (BLOOD_SRC = Blood checkout at the toolchain's tag)
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BLOOD_SRC=${BLOOD_SRC:-$HOME/.local/share/sakusaku/blood-src}
BLOOD=${BLOOD:-mise x github:anomalyco/blood@0.0.23 -- blood}
[ -d "$BLOOD_SRC/pkg/ui" ] || { echo "no Blood checkout at $BLOOD_SRC (git clone --branch v0.0.23 https://github.com/anomalyco/blood)"; exit 1; }
[ -f "$ROOT/build/libskcore.a" ] || make -C "$ROOT" >/dev/null
mkdir -p "$BLOOD_SRC/apps/skui/vendor/lib" "$ROOT/ui-blood/bin"
cp "$ROOT"/ui-blood/*.blood "$BLOOD_SRC/apps/skui/"
cp "$ROOT/build/libskcore.a" "$BLOOD_SRC/apps/skui/vendor/lib/"
cd "$BLOOD_SRC"
if [ "$(uname -s)" = Linux ]; then export BLOOD_CC=${BLOOD_CC:-$HOME/.local/share/sakusaku/wgpu-cc}; fi
$BLOOD build skui.main --release -o "$ROOT/ui-blood/bin/sakusaku"
