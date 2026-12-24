#!/bin/bash
# the two trials that were started by hand; tools/repeat.sh reads this file
B b0 -- "$(M mover b0 sweep 4)" wait:mover ask
B p1 -- "run:poses:$PY $A/tools/poses.py PORT $L/p1.poses.jsonl" wait:poses ask
