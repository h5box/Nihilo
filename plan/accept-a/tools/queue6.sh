#!/bin/bash
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; PY=$(cat .python); L=$A/evidence
while ! grep -q "queue done" $L/queue5.txt 2>/dev/null; do sleep 1; done
B() { python3 -I tools/bench2.py "$@" > $L/$1.out.txt 2>&1; echo "$1 $(date -u +%T) $(tail -1 $L/$1.out.txt)" >> $L/queue6.txt; }
# rate: ping 1; write register 55 lock=0, register 6 := 4 (another rate) to servo 1 and to all; ping 1 again; sockets: write 33 := 3 to number 200, read 32..33
B raw -- until:2 say:ffff010201fb say:ffff0104030604ed say:ffff010201fb say:fffffe04030604f0 say:ffff010201fb say:ffff0104020601f1 say:ffffc8040321030c say:ffffc8040220020f say:ffffc8040321010e ask
echo "queue done $(date -u +%T)" >> $L/queue6.txt
