#!/bin/bash
# Builds everything that runs on this machine: the shared C shim, then the Mac sender on macOS
# or the stream window and launcher on Linux.
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
make -C "$ROOT"
case "$(uname -s)" in
    Darwin)
        "$ROOT/tools/build-send-blood.sh"
        ;;
    Linux)
        "$ROOT/tools/build-view-blood.sh"
        "$ROOT/tools/build-ui-blood.sh"
        ;;
    *)
        echo "bloodmoon: unsupported operating system: $(uname -s)" >&2
        exit 1
        ;;
esac
