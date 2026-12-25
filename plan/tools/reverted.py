#!/usr/bin/env python3
"""reverted.py BASE TIP [PART OF A PATH..]: hunks between BASE and TIP that bring back what stood in a file before BASE, without an ordinary commit doing so: lost in a merge."""
import re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
base, tip = sys.argv[1:3]
only = sys.argv[3:]
def git(*a):
    return subprocess.run(["git", *a], capture_output=True, text=True, errors="replace").stdout
files = [l.split("\t") for l in git("diff", "--no-renames", "--name-status", base, tip).splitlines()]
files = [p for s, p in files if s == "M" and not p.startswith("plan/") and not p.endswith((".lock", ".json", ".txt"))]
if only:
    files = [p for p in files if any(o in p for o in only)]
def plain(lines):
    return [l.strip() for l in lines if len(l.strip()) > 8]
def look(path):
    out = []
    hunks, cur = [], None
    for l in git("diff", "-U0", base, tip, "--", path).splitlines():
        if l.startswith("@@"):
            cur = [l, [], []]
            hunks.append(cur)
        elif cur and l.startswith("-"):
            cur[1].append(l[1:])
        elif cur and l.startswith("+"):
            cur[2].append(l[1:])
    hunks = [h for h in hunks if plain(h[1])]
    if not hunks:
        return out
    now = set(plain(git("show", f"{tip}:{path}").splitlines()))
    olds = git("log", "--format=%h", "-40", base, "--", path).split()
    texts = []
    for c in olds:
        texts.append((c, "\n".join(plain(git("show", f"{c}:{path}").splitlines()))))
    for head, minus, plus in hunks:
        gone = [l for l in plain(minus) if l not in now]
        if not gone:
            continue
        new = plain(plus)
        block = "\n".join(new)
        # The older text: has the plus side as one piece (or the plus side is empty) and lacks what is gone.
        for c, t in texts:
            lines = set(t.split("\n"))
            if any(l in lines for l in gone):
                continue
            if new and block not in t:
                continue
            # Did an ordinary commit take the first of the lines away?
            key = max(gone, key=len)
            log = git("log", "--no-merges", "--format=%h %s", "-S" + key, f"{base}..{tip}", "--", path).splitlines()
            if not log:
                out.append((path, head[:60], c, len(gone), len(new), key[:110]))
            break
    return out
with ThreadPoolExecutor(6) as pool:
    found = [x for r in pool.map(look, files) for x in r]
print(len(files), "changed files,", len(found), "hunks that look lost")
for f in found:
    print(*f, sep=" | ")
