#!/bin/bash
# one trial after the other
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; PY=$(cat .python); L=$A/evidence
B() { python3 -I tools/bench.py "$@" > $L/$1.out.txt 2>&1; echo "$1 $(date -u +%T) $(tail -1 $L/$1.out.txt)" >> $L/queue.txt; }
M() { echo "run:$1:$PY $A/tools/mover.py PORT $L/$2.$1.jsonl $3 $4 $5"; }
B s60 -- "$(M mover s60 step60 16)" wait:mover ask
B c1 +5.0:estop.closed=0 +7.0:estop.closed=1 +10.0:sw.pressed=1 +10.1:sw.pressed=0 -- "$(M mover c1 sweep 16)" until:+6 ask until:+9 ask wait:mover ask
B c3 +5.0:pan.low=-5 +10.0:pan.low=-36000 +12.0:sw.pressed=1 +12.1:sw.pressed=0 -- "$(M mover c3 sweep 17)" until:+9.5 ask until:+11 ask wait:mover ask
B c4 +5.0:supply.volts=8 +6.0:supply.volts=12 +9.0:sw.pressed=1 +9.1:sw.pressed=0 +14.0:supply.volts=0 +15.0:supply.volts=12 -- "$(M mover c4 sweep 21)" until:+8 ask until:+14.6 ask until:+17 ask wait:mover ask
B c2a +5.0:wire.closed=0 +8.0:wire.closed=1 +10.0:sw.pressed=1 +10.1:sw.pressed=0 -- "$(M mover c2a sweep 15)" until:+7.5 ask until:+9 ask wait:mover ask
B c6 -- "$(M mover c6 sweep 30)" until:+5 kill9:mover until:+8 ask "$(M again c6 sweep 6)" wait:again ask
B c8a -- "$(M mover c8a outside 23)" wait:mover ask
B c8b -- "$(M mover c8b jump 21)" wait:mover ask
echo "queue done $(date -u +%T)" >> $L/queue.txt
