#!/bin/bash
# Builds the package for this operating system: a relocatable tar.gz on Linux, a DMG on macOS.
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
case "$(uname -s)" in
    Darwin)
        exec "$ROOT/tools/package-mac-dmg.sh" "$@"
        ;;
    Linux)
        exec "$ROOT/tools/package-linux.sh" "$@"
        ;;
    *)
        echo "bloodmoon: unsupported operating system: $(uname -s)" >&2
        exit 1
        ;;
esac
