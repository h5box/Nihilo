#!/bin/bash
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; PY=$(cat .python); L=$A/evidence
while ! grep -q "queue done" $L/queue.txt; do sleep 1; done
B() { python3 -I tools/bench.py "$@" > $L/$1.out.txt 2>&1; echo "$1 $(date -u +%T) $(tail -1 $L/$1.out.txt)" >> $L/queue2.txt; }
M() { echo "run:$1:$PY $A/tools/mover2.py PORT $L/$2.$1.jsonl $3 $4 $5"; }
PATCH=c001 B r1 =3.0:sw.pressed=1 =3.1:sw.pressed=0 -- until:2 ask until:4 ask until:5
PATCH=stop-touch B s3 =0:touch.closed=0 +5.0:touch.closed=1 +6.0:estop.closed=0 +9:touch.closed=0 -- "$(M mover s3 sweep 11)" until:+8.5 ask wait:mover ask
PATCH=dead-switch B s1 =0:dead.closed=0 +5.0:dead.closed=1 +7.0:estop.closed=0 +10.0:estop.closed=1 +11:sw.pressed=1 +11.1:sw.pressed=0 -- "$(M mover s1 sweep 14)" until:+6.5 ask until:+9 ask until:+10.7 ask until:+13 ask wait:mover ask
PATCH=chain-cable B c2c +5.0:wire.closed=0,power34.closed=0 +8.0:wire.closed=1,power34.closed=1 +10.0:sw.pressed=1 +10.1:sw.pressed=0 -- "$(M mover c2c sweep 15)" until:+7.5 ask until:+9 ask wait:mover ask
B c5 +5.0:pc.connected=0,host.connected=0 +8.0:pc.connected=1,host.connected=1 +10.0:sw.pressed=1 +10.1:sw.pressed=0 -- "$(M mover c5 sweep 15)" until:+9 ask wait:mover ask
B c7 -- "$(M mover c7 sweep 16)" until:+5 "$(M second c7 other 5)" wait:second wait:mover ask
B c3g +4.0:gripper.low=20 +15:gripper.low=-36000 -- "$(M mover c3g grip 17)" until:+12 ask wait:mover ask
B c1n +5.0:estop.closed=0 +7.0:estop.closed=1 +11.0:sw.pressed=1 +11.1:sw.pressed=0 -- "$(M mover c1n sweep 30 --naive)" wait:mover until:+8 "$(M again1 c1n sweep 5 --naive)" wait:again1 until:+13 "$(M again2 c1n sweep 6 --naive)" wait:again2 ask
PATCH=chain-data B c2b +5.0:wire.closed=0 +8.0:wire.closed=1 +10.0:sw.pressed=1 +10.1:sw.pressed=0 -- "$(M mover c2b sweep 15)" until:+7.5 ask until:+9 ask wait:mover ask
PATCH=dead-switch B s2 =6:sw.pressed=1 =6.1:sw.pressed=0 =8:estop.closed=0 -- until:2 ask until:5 ask until:7 ask until:9 ask
echo "queue done $(date -u +%T)" >> $L/queue2.txt
