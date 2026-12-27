#!/bin/bash
# Runs Moonlight against the Mac for <seconds> and prints its end-of-session statistics.
# usage: mo-case.sh <seconds> [moonlight stream options...]
export XDG_RUNTIME_DIR=/run/user/$(id -u)
export WAYLAND_DISPLAY=$(ls $XDG_RUNTIME_DIR | grep -E '^wayland-[0-9]+$' | head -1)
export HYPRLAND_INSTANCE_SIGNATURE=$(ls -t $XDG_RUNTIME_DIR/hypr 2>/dev/null | head -1)
export QT_QPA_PLATFORM=wayland
dur="$1"; shift
log=$(mktemp /tmp/mo-case-XXXXXX.log)
timeout -s INT -k 5 "$dur" moonlight stream my-macbook.local Desktop --resolution 1280x800 --bitrate 10000 --fps 60 --display-mode windowed --no-frame-pacing "$@" > $log 2>&1
grep -iE 'Incoming frame rate|Host processing latency|dropped due to network jitter|Average network latency|Average decoding time|Average rendering time' $log | sed 's/^.*SDL Info ([0-9]*): //' | cut -c1-140
rm -f $log
