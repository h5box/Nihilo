#!/bin/bash
# start_live.sh <directory> <scenario> <log>: starts `nihilo sim <scenario> --live` there, waits for the port, prints pid and port
A=$(cd "$(dirname "$0")/.." && pwd)
export NIHILO_CACHE=$A/cache PATH=$A/bin:$PATH
cd "$A/$1" || exit 1
rm -f "$3.pid"
setsid nohup bash -c 'echo $$ > "'"$3"'.pid"; date +%s.%N > "'"$3"'.t0"; exec nice -n 10 nihilo sim '"$2"' --live' > >(python3 -I $A/tools/stamp.py > "$3") 2>&1 < /dev/null &
for i in $(seq 1 1200); do
  p=$(grep -o "is /dev/pts/[0-9]*" "$3" 2>/dev/null | head -1 | cut -c4-)
  [ -n "$p" ] && grep -q "a serial port" "$3" && { echo "$(cat "$3.pid") $p"; exit 0; }
  sleep 0.1
done
echo "no port"; cat "$3"; exit 1
