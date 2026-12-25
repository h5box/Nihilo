#!/bin/bash
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; PY=$(cat .python); L=$A/evidence
B() { python3 -I tools/bench2.py "$@" > $L/$1.out.txt 2>&1; echo "$1 $(date -u +%T) $(tail -1 $L/$1.out.txt)" >> $L/queue7.txt; }
M() { echo "run:$1:$PY $A/tools/mover2.py PORT $L/$2.$1.jsonl $3 $4 $5"; }
B raw2 -- until:1.5 ask say:ffff0104032801ce say:ffff0105032af409cf until:3 say:ffffc8040320020e ask say:ffff0105032adc05eb until:3.6 say:ffff0105042adc05ea say:fffffe0205fa until:4.2 say:fffffe07832a0201dc0569 until:4.8 say:ffff0104032800cf until:5.2 ask say:ffffc8040320010f until:5.5 say:ffff0105032ae40cdc until:6.2 say:ffff0105042a2003a8 say:fffffe0205fa until:7 say:ffff010a032900200300000000a5 until:10 ask
B c3k +3.0:pan.low=-28 +10.0:pan.low=-36000 -- "$(M mover c3k press 13)" until:+9 ask wait:mover ask
B c3r +5.0:pan.low=-5 +8.0:pan.low=-36000 +13:sw.pressed=1 +13.1:sw.pressed=0 -- "$(M mover c3r sweep 40)" until:+9 kill9:mover until:+9.3 "$(M again1 c3r sweep 5)" wait:again1 ask until:+14 "$(M again2 c3r sweep 5)" wait:again2 ask
B c1t +5.0:estop.closed=0 +5.02:estop.closed=1 -- "$(M mover c1t sweep 8)" until:+7 ask wait:mover ask
B c1g +5.0:estop.closed=0 +5.001:estop.closed=1 -- "$(M mover c1g sweep 8)" until:+7 ask wait:mover ask
echo "queue done $(date -u +%T)" >> $L/queue7.txt
