#!/bin/bash
# Builds the Blood launcher. pkg/ui only builds for Linux from inside a Blood checkout, so the
# sources are copied into its apps/ folder first.
# usage: tools/build-ui-blood.sh   (BLOOD_SRC = Blood checkout at the toolchain's tag)
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BLOOD_SRC=${BLOOD_SRC:-$HOME/.local/share/bloodmoon/blood-src}
BLOOD=${BLOOD:-mise x github:anomalyco/blood@0.0.23 -- blood}
[ -d "$BLOOD_SRC/pkg/ui" ] || { echo "no Blood checkout at $BLOOD_SRC (git clone --branch v0.0.23 https://github.com/anomalyco/blood)"; exit 1; }
[ -f "$ROOT/build/libbmcore.a" ] || make -C "$ROOT" >/dev/null
mkdir -p "$BLOOD_SRC/apps/bmui/vendor/lib" "$ROOT/ui-blood/bin"
cp "$ROOT"/ui-blood/*.blood "$BLOOD_SRC/apps/bmui/"
# Inside the checkout's workspace only workspace.blood may name a toolchain, so the copy goes without that line.
grep -v '^ *toolchain:' "$ROOT/ui-blood/package.blood" > "$BLOOD_SRC/apps/bmui/package.blood"
cp "$ROOT/build/libbmcore.a" "$BLOOD_SRC/apps/bmui/vendor/lib/"
cd "$BLOOD_SRC"
if [ "$(uname -s)" = Linux ]; then export BLOOD_CC=${BLOOD_CC:-$ROOT/tools/wgpu-cc}; fi
$BLOOD build bmui.main --release -o "$ROOT/ui-blood/bin/bloodmoon"
