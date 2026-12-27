#!/bin/bash
# Runs a sakusaku viewer binary for <seconds> and prints its last statistics lines.
# usage: sk-case.sh <seconds> <viewer binary> [viewer options...]
export XDG_RUNTIME_DIR=/run/user/$(id -u)
export WAYLAND_DISPLAY=$(ls $XDG_RUNTIME_DIR | grep -E '^wayland-[0-9]+$' | head -1)
export HYPRLAND_INSTANCE_SIGNATURE=$(ls -t $XDG_RUNTIME_DIR/hypr 2>/dev/null | head -1)
export SDL_VIDEODRIVER=wayland
dur="$1"; bin="$2"; shift 2
timeout -s INT -k 5 "$dur" "$bin" "$@" 2>&1 | grep -E '^view:' | tail -3
