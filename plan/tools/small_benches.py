#!/usr/bin/env python3
"""The small form of every package's own test board, held against the board in full.

    python3 -I plan/tools/small_benches.py PROGRAM REGISTRY OUT [--jobs 3] [--limit 420] [PACKAGE ..]

Boards that somebody has designed use a few dozen of the packages; the test boards of the packages use all of them. PROGRAM is a finished
`nihilo`, REGISTRY the directory of the packages. Each board is copied to OUT first, so that nothing is written into the registry, and is
played with `nihilo small`. OUT/table.txt gets one line for each and is gone on with when the command is given again; OUT/log keeps all that was
said. Without names it takes the packages that have a model, in an order that is mixed, but always the same: a part of them is a fair sample.

At the end the differences stand in groups, each package once in a group, without those that only come when everything is moved by a part of
a millisecond."""
import argparse
import collections
import os
import random
import re
import shutil
import subprocess
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

GROUPS = [("volts of a promise", r"`expect volts"), ("current of a promise", r"`expect current"), ("another promise", r"`expect"), ("a warning of a model", r"`env:"),
          ("current of the supply", r"(supply|cell) gives"), ("average of a net", r"on the average"), ("edges of a net", r"goes up and down")]


def with_model(registry):
    names = [str(p.parent.parent.relative_to(registry)) for p in registry.glob("**/test/nihilo.toml")
             if 'behavior "' in (p.parent.parent / "package.nhl").read_text("utf-8")]
    names.sort()
    random.Random(27).shuffle(names)
    return names


def play(a, name):
    work = a.out / "work" / name
    shutil.rmtree(work, ignore_errors=True)
    shutil.copytree(a.registry / name / "test", work, ignore=shutil.ignore_patterns("build", "nihilo.lock", "wrong"))
    env = {**os.environ, "NIHILO_REGISTRY": str(a.registry)}
    began = time.time()
    try:
        r = subprocess.run([a.program, "small"], cwd=work, env=env, capture_output=True, text=True, timeout=a.limit)
        code, text = str(r.returncode), r.stdout + r.stderr
    except subprocess.TimeoutExpired as e:
        code, text = "late", "".join((x or b"").decode() for x in (e.stdout, e.stderr))
    (a.out / "log" / (name.replace("/", "_") + ".txt")).write_text(text, "utf-8")
    shutil.rmtree(work, ignore_errors=True)
    return f"{name} {code} {time.time() - began:.0f}s"


def differences(a):
    found = collections.defaultdict(list)
    for name, code, _ in (line.split() for line in (a.out / "table.txt").read_text("utf-8").splitlines()):
        if code == "0":
            continue
        text = (a.out / "log" / (name.replace("/", "_") + ".txt")).read_text("utf-8")
        seen = {}
        for number, what in re.findall(r"^error\[(\w+)\]: (.*)", text, re.M):
            if not re.search(r"with all [\d.]+ ?us later", what):
                group = next((g for g, pattern in GROUPS if re.search(pattern, what)), number)
                seen.setdefault(group, what)
        for group, what in (seen or {"no result": f"exit {code}"}).items():
            found[group].append(f"{name}: {what}")
    return found


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("program", type=lambda x: str(Path(x).resolve()))
    p.add_argument("registry", type=lambda x: Path(x).resolve())
    p.add_argument("out", type=lambda x: Path(x).resolve())
    p.add_argument("--jobs", type=int, default=3)
    p.add_argument("--limit", type=int, default=420, help="seconds for one board")
    p.add_argument("packages", nargs="*")
    a = p.parse_args()
    (a.out / "log").mkdir(parents=True, exist_ok=True)
    table = a.out / "table.txt"
    table.touch()
    done = {line.split()[0] for line in table.read_text("utf-8").splitlines()}
    names = [n for n in a.packages or with_model(a.registry) if n not in done]
    with ThreadPoolExecutor(a.jobs) as pool:
        for finished in as_completed([pool.submit(play, a, n) for n in names]):
            print(finished.result(), flush=True)
            with table.open("a", encoding="utf-8") as f:
                f.write(finished.result() + "\n")
    codes = collections.Counter(line.split()[1] for line in table.read_text("utf-8").splitlines())
    print(f"\n{codes['0']} of {codes.total()} are the same")
    for group, lines in sorted(differences(a).items(), key=lambda x: -len(x[1])):
        print(f"\n{group}: {len(lines)}")
        for line in sorted(lines):
            print("  ", line[:260])


if __name__ == "__main__":
    main()
