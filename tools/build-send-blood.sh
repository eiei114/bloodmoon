#!/bin/bash
# Builds the Blood sender (macOS, Apple silicon).
set -e -o pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BLOOD=${BLOOD:-mise x github:anomalyco/blood@0.0.23 -- blood}
[ -f "$ROOT/build/libskcore.a" ] || make -C "$ROOT" >/dev/null
mkdir -p "$ROOT/send-blood/vendor/lib" "$ROOT/send-blood/bin"
cp "$ROOT/build/libskcore.a" "$ROOT/send-blood/vendor/lib/"
# Opus for the sound, linked statically so that the sender needs nothing installed where it runs.
OPUS=${SK_OPUS_LIB:-/opt/homebrew/opt/opus/lib}
[ -f "$OPUS/libopus.a" ] || { echo "no libopus.a in $OPUS (brew install opus, or set SK_OPUS_LIB)"; exit 1; }
cp -f "$OPUS/libopus.a" "$ROOT/send-blood/vendor/lib/"
cd "$ROOT/send-blood"
# (Homebrew builds libopus for the newest macOS only; the linker says so for every object in it.)
$BLOOD build sksend.main --release -o bin/sk-send 2>&1 | grep -v "was built for newer"
