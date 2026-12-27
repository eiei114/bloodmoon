#!/bin/bash
# Builds the Blood sender (macOS, Apple silicon).
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BLOOD=${BLOOD:-mise x github:anomalyco/blood@0.0.23 -- blood}
[ -f "$ROOT/build/libskcore.a" ] || make -C "$ROOT" >/dev/null
mkdir -p "$ROOT/send-blood/vendor/lib" "$ROOT/send-blood/bin"
cp "$ROOT/build/libskcore.a" "$ROOT/send-blood/vendor/lib/"
cd "$ROOT/send-blood"
$BLOOD build sksend.main --release -o bin/sk-send
