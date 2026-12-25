#!/usr/bin/env python3
"""lost.py BASE TIP: functions and tests that stand in BASE and nowhere in TIP although no ordinary commit took them away: lost in a merge."""
import re, subprocess, sys
base, tip = sys.argv[1:3]
def git(*a):
    return subprocess.run(["git", *a], capture_output=True, text=True, errors="replace").stdout
pat = r"^\s*(pub(\([a-z]+\))? )?(async )?fn [a-z_0-9]+|^def [a-z_0-9]+|^    def test_[a-z_0-9]+"
def names(ref):
    out = {}
    for line in git("grep", "-E", "-I", pat, ref, "--", "*.rs", "*.py").splitlines():
        _, path, text = line.split(":", 2)
        m = re.search(r"(?:fn|def) ([a-z_0-9]+)", text)
        if m:
            out.setdefault(m.group(1), set()).add(path)
    return out
a, b = names(base), names(tip)
gone = sorted(set(a) - set(b))
print(len(a), "names in the base,", len(gone), "of them nowhere in the tip")
for n in gone:
    paths = sorted(a[n])
    log = git("log", "--no-merges", "--format=%h %s", f"-S{n}(", f"{base}..{tip}", "--", *paths).splitlines()
    if not log:
        print("LOST ", n, *paths)
