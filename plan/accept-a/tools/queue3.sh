#!/bin/bash
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; PY=$(cat .python); L=$A/evidence
while ! grep -q "queue done" $L/queue2.txt; do sleep 1; done
B() { python3 -I tools/bench.py "$@" > $L/$1.out.txt 2>&1; echo "$1 $(date -u +%T) $(tail -1 $L/$1.out.txt)" >> $L/queue3.txt; }
M() { echo "run:$1:$PY $A/tools/mover2.py PORT $L/$2.$1.jsonl $3 $4 $5"; }
PATCH=rated8 B r2 =3.0:sw.pressed=1 =3.1:sw.pressed=0 -- until:2 ask until:4 ask until:5
echo "queue done $(date -u +%T)" >> $L/queue3.txt
