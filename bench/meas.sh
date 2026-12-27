#!/bin/bash
# Resource sample of one process: CPU over <seconds>, then memory. usage: meas.sh <exact process name> <seconds>
pid=$(pgrep -x "$1" | head -1)
[ -z "$pid" ] && { echo "$1: not running"; exit 0; }
ticks() { sed 's/^.*) //' /proc/$pid/stat | awk '{print $12+$13}'; }
a=$(ticks); sleep "$2"; b=$(ticks)
hz=$(getconf CLK_TCK)
cpu=$(awk -v a=$a -v b=$b -v s=$2 -v hz=$hz 'BEGIN{printf "%.1f", (b-a)*100/hz/s}')
mem=$(awk '/^Rss:/{r=$2} /^Pss:/{p=$2} /^Pss_Anon:/{pa=$2} END{printf "rss=%.0fMB pss=%.0fMB anon=%.0fMB", r/1024, p/1024, pa/1024}' /proc/$pid/smaps_rollup)
thr=$(awk '/^Threads:/{print $2}' /proc/$pid/status)
echo "$1 pid=$pid cpu=${cpu}% $mem threads=$thr"
