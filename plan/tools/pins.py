#!/usr/bin/env python3
"""pins.py BASE [TIP]: pins of a controller that moved between two states, by the lock files below examples/.

A board and its firmware belong to the pins in `nihilo.lock`. Whoever copies a device without that file, or settles a conflict in it by writing it anew,
has them chosen again: the device still fits itself, and no longer the board that somebody judged, ordered or made files for. Prints them and ends with 1.
"""
import subprocess
import sys
import tomllib


def git(*words):
    return subprocess.run(["git", *words], capture_output=True, text=True, check=True).stdout


def pins(state, path):
    return tomllib.loads(git("show", f"{state}:{path}")).get("pins", {})


def locks(state):
    return {p for p in git("ls-tree", "-r", "--name-only", state, "examples").split("\n") if p.endswith("nihilo.lock")}


base, tip = sys.argv[1], (sys.argv[2:] or ["HEAD"])[0]
bad = False
for path in sorted(locks(base) & locks(tip)):
    old, new = pins(base, path), pins(tip, path)
    for name in sorted(old.keys() & new.keys()):
        if old[name] != new[name]:
            bad = True
            print(f"{path.removesuffix('/nihilo.lock')}: {name} moved from {'+'.join(old[name])} to {'+'.join(new[name])}")
sys.exit(bad)
