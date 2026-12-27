#!/bin/bash
# End-to-end latency run: a panel on the Mac flips brightness, the viewer window on Omarchy is sampled
# once per displayed frame, and the time between the two is reported (clock offset measured before and after).
# It measures the pair that is installed: the sender running on the Mac and view-blood/bin/bloodmoon-view.
# usage: run.sh <name> [viewer options]
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd); OUT=/tmp/bm-bench; mkdir -p $OUT
SSH='ssh -o BatchMode=yes -o ConnectTimeout=8 -o ControlMaster=auto -o ControlPath=/tmp/ssh-omarchy-%C -o ControlPersist=1800 omarchy'
name=$1; shift
off() { python3 $ROOT/bench/offset.py $SSH python3 -u Projects/bloodmoon/bench/tsrv.py | cut -d' ' -f1; }
o1=$(off)
remote="~/Projects/bloodmoon/bench/view-case.sh 22 ~/Projects/bloodmoon/view-blood/bin/bloodmoon-view $*"; cls=bloodmoon
$ROOT/build/flipper 30 motion > $OUT/flip-$name.log & FP=$!
$SSH "$remote > /tmp/bm-stats-$name.txt 2>&1 & sleep 7; python3 ~/Projects/bloodmoon/bench/poll.py 13 $cls; wait; cat /tmp/bm-stats-$name.txt; rm -f /tmp/bm-stats-$name.txt" > $OUT/poll-$name.txt 2>&1
kill $FP 2>/dev/null; wait $FP 2>/dev/null
o2=$(off)
mean=$(python3 -c "print(($o1+$o2)/2)"); drift=$(python3 -c "print(round(($o2-$o1)*1000,2))")
python3 $ROOT/bench/ana.py $name $mean $OUT | sed "s/\$/ offset=$(python3 -c "print(round($mean*1000,1))")ms drift=${drift}ms/"
grep -vE '^\{' $OUT/poll-$name.txt | sed 's/^/    /' | cut -c1-170
exit 0
