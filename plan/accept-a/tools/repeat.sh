#!/bin/bash
# repeat.sh NAME: runs one trial of tools/queue*.sh again (a fresh copy of device/, 25 to 70 s) and prints what happened. Evidence: evidence/NAME.*
A=$(cd "$(dirname "$0")/.." && pwd); cd "$A"; PY=$(cat .python); L=$A/evidence
export NIHILO_CACHE=$A/cache PATH=$A/bin:$PATH
B() { python3 -I tools/bench2.py "$@"; }
M() { echo "run:$1:$PY $A/tools/mover2.py PORT $L/$2.$1.jsonl $3 $4 $5"; }
line=$(grep -hE "^(PATCH=[^ ]+ )?B $1 " tools/queue*.sh | tail -1); [ -n "$line" ] || { echo "no trial $1; there are:"; grep -ohE "B [a-z0-9]+ " tools/queue*.sh | sort -u | tr -d '\n'; echo; exit 1; }
eval "$line"
