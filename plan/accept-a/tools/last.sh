#!/bin/bash
# waits for the ten-minute trial (pid $1), then: the last batch, Ctrl-C at a real terminal, the USB cable with --live. One at a time.
A=$(cd "$(dirname "$0")/.." && pwd); cd $A; export HF_HOME=$A/hf
while kill -0 "$1" 2>/dev/null; do sleep 1; done; echo "hold trial over $(date -u +%T)"
tools/queue8.sh; echo "batch over $(date -u +%T)"
rm -rf t/ctrlc; cp -r device t/ctrlc; python3 -I tools/ctrl_c.py t/ctrlc lerobot 8 > evidence/47-ctrl-c.txt 2>&1; echo "ctrl-c over $(date -u +%T)"
rm -f evidence/46-live-usb.txt; R=$(tools/start_live.sh t/live-f my-usb $A/evidence/46-live-usb.txt); set -- $R; echo "live $R"
timeout 170 python3 -I tools/enter.py evidence/46-live-usb-user.txt -- $(cat .python) $A/tools/live_user.py $2 $A/evidence/46-live-usb.jsonl 90 > /dev/null; kill -TERM $1; echo "usb over $(date -u +%T)"
echo "all done $(date -u +%T)"
