#!/usr/bin/env python3
"""Says which tests a push needs, as a matrix for ci.yml.

    parts.py <branch> <commit of the main line>

The main line and the merge train get everything. Any other branch gets the crates it
touched and those that show most about them; what that misses, the train finds.
"""
import json
import pathlib
import subprocess
import sys

EVERYTHING = ("main", "claude/trusting-ride-beymu0", "claude/nihilo-campaigns")

# What runs side by side, each part on a machine of its own.
PARTS = {
    "language and board": ["ir", "lang", "check", "geom", "fab"],
    "simulator": ["native"],
    "case, heat, attacks and production test": ["mech", "physics", "lab"],
    "program and decompiler": ["decompile", ""],
}

# A path begins with this: test these crates ("" is the program). The first line that fits counts.
SHOWS = [
    ("crates/nihilo-lang/", ["lang", "check", ""]),
    ("crates/nihilo-check/", ["check", ""]),
    ("crates/nihilo-geom/", ["geom", "fab", "mech", "physics"]),
    ("crates/nihilo-fab/", ["fab", "decompile"]),
    ("crates/nihilo-native/", ["native", "lab"]),
    ("crates/nihilo-mech/", ["mech", "check"]),
    ("crates/nihilo-physics/", ["physics"]),
    ("crates/nihilo-lab/", ["lab"]),
    ("crates/nihilo-decompile/", ["decompile"]),
    ("crates/nihilo/", [""]),
    ("registry/", ["lang", "check"]),
    ("examples/", ["lang", "check", "fab", "mech", "physics", "native", "decompile", ""]),
    # Everybody writes here, and the tests of the program are the longest: the train has them.
    ("docs/", ["lang"]),
    # What depends on what follows from the manifests of the crates, which count for themselves.
    ("Cargo.lock", []),
    ("Cargo.toml", []),
    ("README", []),
    ("STATUS", []),
    ("CHARTER", []),
    ("plan/", []),
]


def crates():
    """Short names of all crates in the workspace."""
    return sorted(p.parent.name.removeprefix("nihilo").removeprefix("-") for p in pathlib.Path("crates").glob("*/Cargo.toml"))


def touched(files, known):
    wanted = set()
    for f in files:
        if f.startswith("registry/") and f.endswith((".c", ".h")):
            wanted.add("native")
        shows = next((c for start, c in SHOWS if f.startswith(start)), None)
        if shows is None and f.startswith("crates/"):
            shows = [f.split("/")[1].removeprefix("nihilo").removeprefix("-")]  # a new crate stands for itself
        wanted |= set(known) if shows is None else set(shows)
    return wanted & set(known)


def matrix(wanted, known):
    placed = {c for part in PARTS.values() for c in part}
    parts = {**PARTS, "new crates": [c for c in known if c not in placed]}
    include = []
    for name, members in parts.items():
        run = [c for c in members if c in wanted]
        if run:
            include.append({"part": name, "crates": " ".join(f"-p nihilo-{c}" if c else "-p nihilo" for c in run)})
    return include


def main(branch, main_line):
    known = crates()
    wanted = set(known)
    if branch not in EVERYTHING:
        base = subprocess.run(["git", "merge-base", main_line, "HEAD"], capture_output=True, text=True)
        if base.returncode == 0:
            diff = ["git", "diff", "--name-only", base.stdout.strip(), "HEAD"]
            wanted = touched(subprocess.run(diff, capture_output=True, text=True, check=True).stdout.split("\n")[:-1], known)
    print(json.dumps({"include": matrix(wanted, known)}))


if __name__ == "__main__":
    main(*sys.argv[1:])
