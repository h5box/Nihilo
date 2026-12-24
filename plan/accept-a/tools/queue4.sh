#!/bin/bash
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; PY=$(cat .python); L=$A/evidence
while ! grep -q "queue done" $L/queue3.txt 2>/dev/null; do sleep 1; done
B() { python3 -I tools/bench2.py "$@" > $L/$1.out.txt 2>&1; echo "$1 $(date -u +%T) $(tail -1 $L/$1.out.txt)" >> $L/queue4.txt; }
M() { echo "run:$1:$PY $A/tools/mover2.py PORT $L/$2.$1.jsonl $3 $4 $5"; }
B s4 +5.0:~qswitch.m.vto=-30 +7.0:estop.closed=0 +10.0:estop.closed=1 +11:sw.pressed=1 +11.1:sw.pressed=0 -- "$(M mover s4 sweep 14)" until:+6.5 ask until:+7.05 ask until:+7.5 ask until:+9 ask until:+10.7 ask until:+13 ask wait:mover ask
B off =0:estop.closed=0 =8:estop.closed=1 =9:sw.pressed=1 =9.1:sw.pressed=0 -- until:0.6 ask until:2 ask until:7 ask until:10 ask
echo "queue done $(date -u +%T)" >> $L/queue4.txt
