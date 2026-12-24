"""Prints a log of board.py as lines, each with the time of its first piece."""
import json
import sys

log = json.load(open(sys.argv[1], encoding="utf-8"))
line, at = "", None
for x in log:
    if "data" in x:
        for c in x["data"]:
            if at is None:
                at = x["at"]
            line += c
            if c == "\n":
                text = line.rstrip("\r\n")
                print(f"{at:8.4f}  {text if len(text) < 130 else text[:60] + f' ... ({len(text)} characters)'}")
                line, at = "", None
    else:
        print(f"{x['at']:8.4f}  >>> {x.get('sent') or x.get('did')!r}")
if line:
    print(f"{at:8.4f}  {line!r} (no end)")
