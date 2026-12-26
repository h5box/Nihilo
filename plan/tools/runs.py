#!/usr/bin/env python3
"""runs.py OLD.json NEW.json: what two versions of the program compute for the same device, scenario by scenario, net by net.

OLD and NEW are what `nihilo --json sim` of the one and of the other has written, each with the packages built into it and a NIHILO_CACHE of its own.
A test that is green says that a promise was kept, not that the volts are right: on 26 December 2026 every test was green, and behind one cable a
supply of 3.3 V was computed as 9 V. Names the nets whose highest or lowest volts, and the parts whose peak or mean current, have moved, first those
that have lost all of it, and ends with 1.
"""
import json
import sys


def runs(path):
    result = json.load(open(path)).get("result") or {}
    return {(r["scenario"], i): (r["passed"], node) for r in result.get("runs", []) for i, node in enumerate(r["nodes"])}


def moved(old, new):
    """(by how much, a line) of what differs: volts by 0.15 and by a twentieth, peaks by 0.2 A and by a third, means by 2 mA and by half."""
    for name in old["nets"].keys() & new["nets"].keys():
        a, b = old["nets"][name], new["nets"][name]
        by = max(abs(a[k] - b[k]) for k in ("min_volts", "max_volts"))
        if by > max(0.15, 0.05 * abs(a["max_volts"])):
            yield by, f"{name}: {a['min_volts']:.2f} to {a['max_volts']:.2f} V, now {b['min_volts']:.2f} to {b['max_volts']:.2f} V"
    for name in old["parts"].keys() & new["parts"].keys():
        a, b = old["parts"][name].get("peak_amps") or 0, new["parts"][name].get("peak_amps") or 0
        if abs(a - b) > 0.2 + max(a, b) / 4:
            yield abs(a - b), f"{name}: {a:.2f} A at most, now {b:.2f} A"
        a, b = old["parts"][name].get("avg_amps") or 0, new["parts"][name].get("avg_amps") or 0
        if abs(a - b) > max(2e-3, max(abs(a), abs(b)) / 2):
            # What is not counted any more is judged by nobody.
            lost = 1000 if min(abs(a), abs(b)) < max(abs(a), abs(b)) / 50 else 0
            yield lost + abs(a - b), f"{name}: {1e3 * a:.0f} mA on average, now {1e3 * b:.0f} mA"


old, new = map(runs, sys.argv[1:3])
bad = old.keys() != new.keys()
for scenario, i in sorted(old.keys() ^ new.keys()):
    print(f"{scenario}: only one of the two has run it")
for key in sorted(old.keys() & new.keys()):
    (was, a), (now, b) = old[key], new[key]
    found = sorted(moved(a, b), reverse=True)
    if found or was != now:
        bad = True
        print(f"{key[0]}: {'passed' if was else 'failed'}, now {'passed' if now else 'failed'}; {len(found)} differ")
        for _, line in found[:8]:
            print(f"  {line}")
print(f"{len(old.keys() & new.keys())} scenarios compared")
sys.exit(bad)
