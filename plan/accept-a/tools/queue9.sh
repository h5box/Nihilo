#!/bin/bash
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; PY=$(cat .python); L=$A/evidence
B() { python3 -I tools/bench2.py "$@" > $L/$1.out.txt 2>&1; echo "$1 $(date -u +%T) $(tail -1 $L/$1.out.txt)" >> $L/queue9.txt; }
M() { echo "run:$1:$PY $A/tools/mover2.py PORT $L/$2.$1.jsonl $3 $4 $5"; }
B c3m =5.5:supply.volts=0 =6.5:supply.volts=12 '*4.0:gripper.low=5' '*15:gripper.low=-36000' -- "$(M first c3m sweep 2)" wait:first until:8.5 ask "$(M mover c3m grip 17)" until:20 ask wait:mover ask
echo "queue done $(date -u +%T)" >> $L/queue9.txt
B c1j +4.25:estop.closed=0 -- "$(M mover c1j jump 5.8)" wait:mover ask
B c2j +4.25:wire.closed=0 -- "$(M mover c2j jump 5.8)" wait:mover ask
B c5j +4.25:pc.connected=0,host.connected=0 -- "$(M mover c5j jump 5.8)" wait:mover ask
