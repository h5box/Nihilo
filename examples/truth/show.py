"""Prints a log of board.py.

show.py LOG          its lines, each with the time of its first piece, and what was done meanwhile
show.py --said LOG   only what the board said, as `nihilo compare` reads it
"""
import json
import sys


def said(log):
    return "".join(x.get("data", "") for x in log).replace("\r\n", "\n")


def show(log):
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


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3) or len(sys.argv) == 3 and sys.argv[1] != "--said":
        sys.exit(__doc__)
    with open(sys.argv[-1], encoding="utf-8") as f:
        log = json.load(f)
    if len(sys.argv) == 3:
        print(said(log), end="")
    else:
        show(log)
