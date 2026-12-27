#!/bin/bash
# End-to-end latency run: a panel on the Mac flips brightness, the viewer window on Omarchy is sampled
# once per displayed frame, and the time between the two is reported (clock offset measured before and after).
# usage: run.sh <name> moonlight [moonlight options]   |   run.sh <name> sakusaku <variant dir> [viewer options]
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd); OUT=/tmp/sk-bench; mkdir -p $OUT
SSH='ssh -o BatchMode=yes -o ConnectTimeout=8 -o ControlMaster=auto -o ControlPath=/tmp/ssh-omarchy-%C -o ControlPersist=1800 omarchy'
name=$1; kind=$2; shift 2
off() { python3 $ROOT/bench/offset.py $SSH python3 -u Projects/sakusaku-stream/bench/tsrv.py | cut -d' ' -f1; }
o1=$(off)
SP=''
if [ "$kind" = sakusaku ]; then
  variant=$1; shift
  $ROOT/$variant/sk-send > $OUT/send-$name.log 2>&1 & SP=$!
  sleep 1.2
  remote="~/Projects/sakusaku-stream/bench/sk-case.sh 22 ~/Projects/sakusaku-stream/$variant/sk-view $*"; cls=sakusaku
else
  remote="~/Projects/sakusaku-stream/bench/mo-case.sh 22 $*"; cls=oonlight
fi
$ROOT/build/flipper 30 motion > $OUT/flip-$name.log & FP=$!
$SSH "$remote > /tmp/sk-stats-$name.txt 2>&1 & sleep 7; python3 ~/Projects/sakusaku-stream/bench/poll.py 13 $cls; wait; cat /tmp/sk-stats-$name.txt; rm -f /tmp/sk-stats-$name.txt" > $OUT/poll-$name.txt 2>&1
kill $FP 2>/dev/null; wait $FP 2>/dev/null
[ -n "$SP" ] && { kill $SP 2>/dev/null; wait $SP 2>/dev/null; }
o2=$(off)
mean=$(python3 -c "print(($o1+$o2)/2)"); drift=$(python3 -c "print(round(($o2-$o1)*1000,2))")
python3 $ROOT/bench/ana.py $name $mean $OUT | sed "s/\$/ offset=$(python3 -c "print(round($mean*1000,1))")ms drift=${drift}ms/"
grep -vE '^\{' $OUT/poll-$name.txt | sed 's/^/    /' | cut -c1-170
[ -n "$SP" ] && grep -E '^send:' $OUT/send-$name.log | tail -1 | sed 's/^/    /'
exit 0
