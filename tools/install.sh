#!/bin/bash
# Installs bloodmoon for this machine: the login service on macOS or the desktop entries on Linux.
# Extra arguments are passed through (-- remove / remove).
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
case "$(uname -s)" in
    Darwin)
        exec "$ROOT/tools/install-mac-service.sh" "$@"
        ;;
    Linux)
        exec "$ROOT/tools/install-linux-desktop.sh" "$@"
        ;;
    *)
        echo "bloodmoon: unsupported operating system: $(uname -s)" >&2
        exit 1
        ;;
esac
