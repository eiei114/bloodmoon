#!/bin/bash
# Builds the Blood stream window (Linux). Generates consts.blood from this machine's SDL3 and FFmpeg headers first.
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BLOOD=${BLOOD:-mise x github:anomalyco/blood@0.0.30 -- blood}
[ -f "$ROOT/build/libbmcore.a" ] || make -C "$ROOT" >/dev/null
mkdir -p "$ROOT/view-blood/vendor/lib" "$ROOT/view-blood/bin"
cp "$ROOT/build/libbmcore.a" "$ROOT/view-blood/vendor/lib/"
gen=$(mktemp)
cc $(pkg-config --cflags sdl3 libavcodec libavutil) "$ROOT/tools/gen-ffi.c" -o "$gen"
"$gen" --blood > "$ROOT/view-blood/consts.blood"
rm -f "$gen"
cd "$ROOT/view-blood"
$BLOOD build bmview.main --release -o bin/bloodmoon-view
