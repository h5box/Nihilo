#!/bin/bash
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; PY=$(cat .python); L=$A/evidence
while ! grep -q "queue done" $L/queue4.txt 2>/dev/null; do sleep 1; done
B() { python3 -I tools/bench2.py "$@" > $L/$1.out.txt 2>&1; echo "$1 $(date -u +%T) $(tail -1 $L/$1.out.txt)" >> $L/queue5.txt; }
M() { echo "run:$1:$PY $A/tools/mover2.py PORT $L/$2.$1.jsonl $3 $4 $5"; }
B c3h =5.5:supply.volts=0 =6.5:supply.volts=12 '*4.0:gripper.low=20' '*15:gripper.low=-36000' -- "$(M first c3h sweep 2)" wait:first until:8.5 ask "$(M mover c3h grip 17)" until:20 ask wait:mover ask
B c1p +5.0:estop.closed=0 +7.0:estop.closed=1 -- "$(M mover c1p sweep 30 --naive)" wait:mover until:+8 "run:clear:$PY $A/tools/clear.py PORT" wait:clear ask until:+10 ask "$(M again c1p sweep 6 --naive)" wait:again ask
B c1w +5.0:estop.closed=0 -- "$(M mover c1w work 10)" wait:mover
B c1u +5.0:estop.closed=0 -- "$(M mover c1u upright 10)" wait:mover
B c1s +5.0:estop.closed=0 -- "$(M mover c1s stretched 10)" wait:mover
B c8c +11:sw.pressed=1 +11.1:sw.pressed=0 -- "$(M mover c8c roll 15)" until:+8.5 ask until:+10 ask wait:mover ask
echo "queue done $(date -u +%T)" >> $L/queue5.txt
