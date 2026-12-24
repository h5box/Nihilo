#!/bin/bash
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; PY=$(cat .python); L=$A/evidence
B() { python3 -I tools/bench2.py "$@" > $L/$1.out.txt 2>&1; echo "$1 $(date -u +%T) $(tail -1 $L/$1.out.txt)" >> $L/queue8.txt; }
M() { echo "run:$1:$PY $A/tools/mover2.py PORT $L/$2.$1.jsonl $3 $4 $5"; }
PATCH=leak B s5 =0:leak1.closed=0,leak2.closed=0,leak3.closed=0,leak4.closed=0 -- until:1 ask until:2 ask until:4 ask
B c9 +5.0:supply.volts=14.5 +5.5:supply.volts=12 +9:sw.pressed=1 +9.1:sw.pressed=0 -- "$(M mover c9 sweep 13)" until:+8 ask wait:mover ask
B c10 +3.0:pan.low=-28,elbow.low=-8,wrist.low=-8,roll.low=-28 -- "$(M mover c10 press4 20)" until:+7 ask until:+19 ask wait:mover ask
B c11 +5.0:pc.restart=1 +5.01:pc.restart=0 +9:sw.pressed=1 +9.1:sw.pressed=0 -- until:1.2 say:ffff0104021503e0 say:ffff0104021002e6 say:ffff0104023002c6 "$(M mover c11 sweep 13)" until:+8 ask wait:mover ask say:ffff0104021503e0 say:ffff0104021002e6 say:ffff0104023002c6 until:+16 ask
B c12 -- "$(M mover c12 first 4)" wait:mover ask
B c10s +3.0:pan.low=-28,elbow.low=-8,wrist.low=-8,roll.low=-28 -- until:0.6 say:ffffc8040321040b until:0.8 "$(M mover c10s press4 20)" until:+7 ask until:+19 ask wait:mover ask
echo "queue done $(date -u +%T)" >> $L/queue8.txt
