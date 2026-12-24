#!/bin/bash
# what a stalling computer spoilt, again: up to three times each. One at a time.
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; export HF_HOME=$A/hf PATH=$A/bin:$PATH NIHILO_CACHE=$A/cache
rm -rf t/ctrlc; cp -r device t/ctrlc; python3 -I tools/ctrl_c.py t/ctrlc lerobot 6 > evidence/47-ctrl-c.txt 2>&1; echo "ctrl-c over $(date -u +%T)"
(python3 -I tools/net.py t/p-plain 0.24 0.04 SWITCHED,VSERVO,monitor.IN_P,monitor.IN_N; echo; python3 -I tools/net.py t/p-leak 1.0 0.1 SWITCHED,VSERVO,monitor.IN_P,monitor.IN_N 0:leak1.closed=0,leak2.closed=0,leak3.closed=0,leak4.closed=0) 2>&1 | grep -v stimuli | cut -c1-110 > evidence/42b-leak.txt; echo "leak over $(date -u +%T)"
for n in c12 c10s; do for k in 1 2 3; do tools/repeat.sh $n > /dev/null 2>&1; grep -q "| connected" evidence/$n.mover.txt && break; cp evidence/$n.mover.txt evidence/48-connect-failed-$n-$k.txt; done; echo "$n over after $k tries $(date -u +%T)"; done
for k in 1 2 3; do
  rm -f evidence/46-live-usb.txt; R=$(tools/start_live.sh t/live-f my-usb $A/evidence/46-live-usb.txt); set -- $R; echo "live $R"
  timeout 170 python3 -I tools/enter.py evidence/46-live-usb-user.txt -- $(cat .python) $A/tools/live_user.py $2 $A/evidence/46-live-usb.jsonl 90 > /dev/null; kill -TERM $1; sleep 1
  grep -q "| connected" evidence/46-live-usb-user.txt && break; cp evidence/46-live-usb-user.txt evidence/48-connect-failed-live-$k.txt
done; echo "usb over after $k tries $(date -u +%T)"
echo "all done $(date -u +%T)"
