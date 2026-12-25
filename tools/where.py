#!/usr/bin/env python3
"""Where the processor time of a simulation goes: solving the circuit, the cores, the models, and what keeps them together.

    tools/where.py [--perf /path/to/perf] nihilo sim SCENARIO

runs the command under `perf` of Linux and sorts the samples taken in simulated devices by the file
their function comes from. Compiling, and what nihilo does itself, is counted apart. The numbers
are samples of the processor's time, so another load on the machine hardly moves the shares. A run
that is kept from an earlier time simulates nothing: change the scenario or the cache then.
"""

import argparse
import collections
import os
import re
import subprocess
import sys
import tempfile

HERTZ = 250
# Files of crates/nihilo-native/rt by their work. What is in none of them is a model or generated.
KINDS = {
    "circuit": ["circuit", "wires", "nh_math"],
    "cores": ["cpu", "interp", "nh_cortex", "nh_float"],
    "order, wires, messages": ["core", "bus", "talk", "body", "shaft"],
    "talk with nihilo": ["serve", "story", "tape"],
}
OF_FILE = {name: kind for kind, names in KINDS.items() for name in names}


def files(image):
    """The source file of each function of a program, as its symbol table tells."""
    out, current = {}, "?"
    text = subprocess.run(["readelf", "-sW", image], capture_output=True, text=True, check=True).stdout
    for line in text.splitlines():
        part = line.split()
        if len(part) < 8 or part[0] == "Num:":
            continue
        kind, bind, name = part[3], part[4], part[7]
        if kind == "FILE":
            current = name
        elif kind == "FUNC":
            out[name] = current if bind == "LOCAL" else "?"
    return out


def public(root):
    """Functions that several files use: the symbol table names no file for them."""
    out = {}
    for name in sorted(os.listdir(root)):
        if name.endswith(".c"):
            with open(os.path.join(root, name), encoding="utf-8") as f:
                for m in re.finditer(r"^(?!static)[a-z][\w *]*?\b(\w+)\([^;]*?\)\s*\{", f.read(), re.M):
                    out.setdefault(m.group(1), name)
    return out


def kind_of(name, file):
    stem = os.path.splitext(os.path.basename(file))[0]
    if stem in OF_FILE:
        return OF_FILE[stem]
    if re.match(r"firmware|code|aot|chip_\d+", stem):
        return "cores"
    if file == "?":
        return "libraries and system"
    return "models"


def main():
    a = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    a.add_argument("--perf", default="perf")
    a.add_argument("--functions", type=int, default=12, help="how many functions to name")
    a.add_argument("command", nargs=argparse.REMAINDER)
    a = a.parse_args()
    if not a.command:
        sys.exit("where.py: no command; try: tools/where.py nihilo sim boot")
    rt = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../crates/nihilo-native/rt")
    shared = public(rt)
    with tempfile.TemporaryDirectory() as d:
        data = os.path.join(d, "perf.data")
        code = subprocess.run([a.perf, "record", "-q", "-e", "cpu-clock", "-F", str(HERTZ), "-o", data, *a.command]).returncode
        if not os.path.exists(data):
            sys.exit(f"where.py: `{a.perf}` has recorded nothing")
        fields = [a.perf, "script", "-i", data, "-F", "comm,ip,sym,dso"]
        text = subprocess.run(fields, capture_output=True, text=True, check=True).stdout
    known = {}
    apart, kinds, functions = collections.Counter(), collections.Counter(), collections.Counter()
    images = {}
    for line in text.splitlines():
        m = re.match(r"\s*(.+?)\s+[0-9a-f]+ (.+?) \((.*)\)$", line)
        if not m:
            continue
        comm, name, dso = m.groups()
        # The program of a device is called by its hash, of which the system keeps 15 letters.
        if not re.fullmatch(r"[0-9a-f]{15}", comm):
            apart["compiling" if re.match(r"clang|ld", comm) else "nihilo itself"] += 1
            continue
        file = "?"
        if os.path.basename(dso).startswith(comm):
            images[comm] = dso
            if dso not in known:
                known[dso] = files(dso)
            file = known[dso].get(name, "?")
            if file == "?":
                file = shared.get(name, "?")
        kind = kind_of(name, file)
        kinds[kind] += 1
        functions[(name, file)] += 1
    total = sum(kinds.values())
    if not total:
        sys.exit("where.py: no device was simulated; was the result kept?")
    print(f"\nsimulating    {total / HERTZ:8.1f} s of processor time in {len(images)} program(s)")
    for name, count in apart.most_common():
        print(f"{name:13} {count / HERTZ:8.1f} s")
    print()
    for kind, count in kinds.most_common():
        print(f"{100 * count / total:5.1f} %  {kind}")
    print()
    for (name, file), count in functions.most_common(a.functions):
        print(f"{100 * count / total:5.1f} %  {name}  {file}")
    sys.exit(code)


if __name__ == "__main__":
    main()
