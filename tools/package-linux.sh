#!/bin/bash
# Builds a relocatable Linux package: a tar.gz holding the launcher, the stream window, wgpu-native,
# the icons and desktop entries, plus an install.sh that copies them under a prefix (~/.local by
# default). The launcher is a small wrapper that sets BLOODMOON_VIEW and LD_LIBRARY_PATH.
# usage: tools/package-linux.sh [--no-build]
set -e
ROOT=$(cd "$(dirname "$0")/.." && pwd)
if [ "${1:-}" != "--no-build" ]; then
    "$ROOT/tools/build.sh"
fi
VERSION=${BLOODMOON_VERSION:-$(tr -d '\n\r' < "$ROOT/VERSION")}
ARCH=${BLOODMOON_ARCH:-$(uname -m)}
OUT="$ROOT/dist"
NAME="bloodmoon-$VERSION-linux-$ARCH"
STAGE="$OUT/$NAME"
WGPU=${WGPU_NATIVE:-$HOME/.local/wgpu-native}
WGPU_LIB="$WGPU/lib/libwgpu_native.so"
[ -x "$ROOT/ui-blood/bin/bloodmoon" ] || { echo "missing ui-blood/bin/bloodmoon (run tools/build.sh)"; exit 1; }
[ -x "$ROOT/view-blood/bin/bloodmoon-view" ] || { echo "missing view-blood/bin/bloodmoon-view (run tools/build.sh)"; exit 1; }
[ -f "$WGPU_LIB" ] || { echo "missing $WGPU_LIB (set WGPU_NATIVE to a wgpu-native v29 tree)"; exit 1; }

rm -rf "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/lib/bloodmoon" "$STAGE/share/applications" \
    "$STAGE/share/icons/hicolor/scalable/apps" "$STAGE/share/icons/hicolor/256x256/apps" \
    "$STAGE/share/licenses/bloodmoon"
cp "$ROOT/ui-blood/bin/bloodmoon" "$STAGE/lib/bloodmoon/bloodmoon"
cp "$ROOT/view-blood/bin/bloodmoon-view" "$STAGE/lib/bloodmoon/bloodmoon-view"
cp "$WGPU_LIB" "$STAGE/lib/bloodmoon/libwgpu_native.so"
cp "$ROOT/docs/brand/bloodmoon-icon.svg" "$STAGE/share/icons/hicolor/scalable/apps/bloodmoon.svg"
cp "$ROOT/docs/brand/bloodmoon-icon-256.png" "$STAGE/share/icons/hicolor/256x256/apps/bloodmoon.png"
cp "$ROOT/LICENSE" "$STAGE/share/licenses/bloodmoon/LICENSE"

cat > "$STAGE/bin/bloodmoon" <<'EOF'
#!/bin/sh
prefix=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
lib="$prefix/lib/bloodmoon"
export BLOODMOON_VIEW="$lib/bloodmoon-view"
export LD_LIBRARY_PATH="$lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$lib/bloodmoon" "$@"
EOF
chmod 755 "$STAGE/bin/bloodmoon" "$STAGE/lib/bloodmoon/bloodmoon" "$STAGE/lib/bloodmoon/bloodmoon-view"

# @PREFIX@ is replaced by install.sh with the installation prefix.
cat > "$STAGE/share/applications/bloodmoon.desktop.in" <<'EOF'
[Desktop Entry]
Type=Application
Name=bloodmoon
Comment=Operate a Mac that runs bloodmoon-send
Exec=@PREFIX@/bin/bloodmoon
Icon=bloodmoon
Terminal=false
Categories=Network;RemoteAccess;
StartupWMClass=bloodmoon
EOF
cat > "$STAGE/share/applications/dev.bloodmoon.view.desktop.in" <<'EOF'
[Desktop Entry]
Type=Application
Name=bloodmoon stream
Exec=@PREFIX@/bin/bloodmoon
Icon=bloodmoon
Terminal=false
NoDisplay=true
StartupWMClass=dev.bloodmoon.view
EOF

cat > "$STAGE/install.sh" <<'EOF'
#!/bin/sh
# Installs the package under a prefix: ./install.sh [--remove] [PREFIX]
# PREFIX defaults to $PREFIX or $HOME/.local.
set -e
BASE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
MODE=install
PREFIX=${PREFIX:-$HOME/.local}
while [ $# -gt 0 ]; do
    case "$1" in
        --remove) MODE=remove ;;
        --prefix)
            [ $# -ge 2 ] || { echo "install.sh: --prefix needs a directory" >&2; exit 1; }
            PREFIX=$2
            shift
            ;;
        -h|--help) echo "usage: install.sh [--remove] [--prefix DIR]"; exit 0 ;;
        *) PREFIX=$1 ;;
    esac
    shift
done
case "$PREFIX" in
    /*) ;;
    *) PREFIX="$PWD/$PREFIX" ;;
esac
PREFIX=${PREFIX%/}

if [ "$MODE" = remove ]; then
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

# Check the libraries the binaries need before copying anything. The bundled wgpu-native is found
# through the same library path the launcher wrapper uses.
if command -v ldd >/dev/null 2>&1; then
    MISSING=$(LD_LIBRARY_PATH="$BASE/lib/bloodmoon${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
        ldd "$BASE/lib/bloodmoon/bloodmoon" "$BASE/lib/bloodmoon/bloodmoon-view" 2>/dev/null \
        | awk '/not found/ { print $1 }' | sort -u)
    if [ -n "$MISSING" ]; then
        echo "bloodmoon: missing runtime libraries:" >&2
        printf '%s\n' "$MISSING" | sed 's/^/  /' >&2
        if command -v pacman >/dev/null 2>&1; then
            echo "On Arch, install them with:" >&2
            echo "  sudo pacman -S --needed sdl3 ffmpeg opus libglvnd wayland libva intel-media-driver" >&2
        fi
        exit 1
    fi
fi

mkdir -p "$PREFIX/bin" "$PREFIX/lib/bloodmoon" "$PREFIX/share/applications" \
    "$PREFIX/share/icons/hicolor/scalable/apps" "$PREFIX/share/icons/hicolor/256x256/apps" \
    "$PREFIX/share/licenses/bloodmoon"
cp "$BASE/bin/bloodmoon" "$PREFIX/bin/bloodmoon"
cp "$BASE/lib/bloodmoon/bloodmoon" "$BASE/lib/bloodmoon/bloodmoon-view" \
    "$BASE/lib/bloodmoon/libwgpu_native.so" "$PREFIX/lib/bloodmoon/"
cp "$BASE/share/icons/hicolor/scalable/apps/bloodmoon.svg" \
    "$PREFIX/share/icons/hicolor/scalable/apps/bloodmoon.svg"
cp "$BASE/share/icons/hicolor/256x256/apps/bloodmoon.png" \
    "$PREFIX/share/icons/hicolor/256x256/apps/bloodmoon.png"
cp "$BASE/share/licenses/bloodmoon/LICENSE" "$PREFIX/share/licenses/bloodmoon/LICENSE"
chmod 755 "$PREFIX/bin/bloodmoon" "$PREFIX/lib/bloodmoon/bloodmoon" "$PREFIX/lib/bloodmoon/bloodmoon-view"
sed "s|@PREFIX@|$PREFIX|g" "$BASE/share/applications/bloodmoon.desktop.in" \
    > "$PREFIX/share/applications/bloodmoon.desktop"
sed "s|@PREFIX@|$PREFIX|g" "$BASE/share/applications/dev.bloodmoon.view.desktop.in" \
    > "$PREFIX/share/applications/dev.bloodmoon.view.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$PREFIX/share/applications" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" 2>/dev/null || true
echo "installed bloodmoon under $PREFIX"
case ":$PATH:" in
    *":$PREFIX/bin:"*) echo "run: bloodmoon" ;;
    *)
        echo "note: $PREFIX/bin is not in PATH; add it with:"
        echo "  export PATH=\"$PREFIX/bin:\$PATH\""
        echo "or run: $PREFIX/bin/bloodmoon"
        ;;
esac
EOF
chmod 755 "$STAGE/install.sh"

rm -f "$OUT/$NAME.tar.gz" "$OUT/$NAME.tar.gz.sha256"
tar -C "$OUT" -czf "$OUT/$NAME.tar.gz" "$NAME"
if command -v sha256sum >/dev/null; then
    (cd "$OUT" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")
fi
echo "$OUT/$NAME.tar.gz"
