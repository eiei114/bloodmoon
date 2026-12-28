#!/bin/bash
# Installs bloodmoon for this machine.
#   macOS: builds and installs the sender as a login service.
#   Linux: builds the package and installs it under ~/.local (or a given prefix).
# usage: tools/install.sh [--remove] [--prefix DIR]   (Linux)
#        tools/install.sh [remove]                   (macOS)
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
case "$(uname -s)" in
    Darwin)
        exec "$ROOT/tools/install-mac-service.sh" "$@"
        ;;
    Linux)
        VERSION=$(tr -d '\n\r' < "$ROOT/VERSION")
        ARCH=${BLOODMOON_ARCH:-$(uname -m)}
        NAME="bloodmoon-$VERSION-linux-$ARCH"
        PREFIX=${PREFIX:-$HOME/.local}
        MODE=install
        while [ $# -gt 0 ]; do
            case "$1" in
                remove|--remove) MODE=remove ;;
                --prefix)
                    [ $# -ge 2 ] || { echo "install.sh: --prefix needs a directory" >&2; exit 1; }
                    PREFIX=$2
                    shift
                    ;;
                *) PREFIX=$1 ;;
            esac
            shift
        done
        case "$PREFIX" in
            /*) ;;
            *) PREFIX="$PWD/$PREFIX" ;;
        esac
        PREFIX=${PREFIX%/}
        STAGE="$ROOT/dist/$NAME"
        if [ "$MODE" = remove ]; then
            if [ -x "$STAGE/install.sh" ]; then
                exec "$STAGE/install.sh" --remove --prefix "$PREFIX"
            fi
            rm -f "$PREFIX/bin/bloodmoon" \
                "$PREFIX/share/applications/bloodmoon.desktop" \
                "$PREFIX/share/applications/dev.bloodmoon.view.desktop" \
                "$PREFIX/share/icons/hicolor/scalable/apps/bloodmoon.svg" \
                "$PREFIX/share/icons/hicolor/256x256/apps/bloodmoon.png" \
                "$PREFIX/share/licenses/bloodmoon/LICENSE"
            rm -rf "$PREFIX/lib/bloodmoon"
            rmdir "$PREFIX/share/licenses/bloodmoon" 2>/dev/null || true
            echo "removed bloodmoon from $PREFIX"
            exit 0
        fi
        "$ROOT/tools/package-linux.sh" >/dev/null
        exec "$STAGE/install.sh" --prefix "$PREFIX"
        ;;
    *)
        echo "bloodmoon: unsupported operating system: $(uname -s)" >&2
        exit 1
        ;;
esac
