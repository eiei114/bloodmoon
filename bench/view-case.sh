#!/bin/bash
# Runs a bloodmoon viewer binary for <seconds> and prints its last statistics lines.
# usage: view-case.sh <seconds> <viewer binary> [viewer options...]
export XDG_RUNTIME_DIR=/run/user/$(id -u)
export WAYLAND_DISPLAY=$(ls $XDG_RUNTIME_DIR | grep -E '^wayland-[0-9]+$' | head -1)
export HYPRLAND_INSTANCE_SIGNATURE=$(ls -t $XDG_RUNTIME_DIR/hypr 2>/dev/null | head -1)
export SDL_VIDEODRIVER=wayland
dur="$1"; bin="$2"; shift 2
# Options that are environment switches, not viewer flags: e.g. "env:BLOODMOON_NO_HIDPI=1".
args=()
for a in "$@"; do case "$a" in env:*) export "${a#env:}" ;; *) args+=("$a") ;; esac; done
set -- "${args[@]}"
timeout -s INT -k 5 "$dur" "$bin" "$@" 2>&1 | grep -E '^view:' | tail -3
