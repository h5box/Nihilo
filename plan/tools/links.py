#!/usr/bin/env python3
"""links.py REF: every relative link in the Markdown files of a commit, with its anchor, that leads nowhere."""
import re, subprocess, sys, posixpath
ref = sys.argv[1]
git = lambda *a: subprocess.run(['git', *a], capture_output=True, text=True).stdout
files = set(git('ls-tree', '-r', '--name-only', ref).split('\n'))
dirs = {posixpath.dirname(f) for f in files}
for d in list(dirs):
    while d: d = posixpath.dirname(d); dirs.add(d)
def slug(h):
    h = re.sub(r'`|\*', '', h.strip().lower())
    return re.sub(r'[^\w\- ]', '', h).replace(' ', '-')
heads = {}
def anchors(f):
    if f not in heads:
        text = re.sub(r'```.*?```', '', git('show', f'{ref}:{f}'), flags=re.S)
        heads[f] = {slug(m) for m in re.findall(r'^#+ (.+)$', text, flags=re.M)}
    return heads[f]
bad = n = 0
for f in sorted(files):
    if not f.endswith('.md') or f.startswith('plan/'): continue
    text = re.sub(r'```.*?```', '', git('show', f'{ref}:{f}'), flags=re.S)
    for t in re.findall(r'\]\(([^)\s]+)\)', text):
        if re.match(r'[a-z]+:', t): continue
        n += 1
        path, _, anchor = t.partition('#')
        p = posixpath.normpath(posixpath.join(posixpath.dirname(f), path)) if path else f
        if p not in files and p not in dirs and p != '.': print(f'{f}: {t}: nothing there'); bad += 1
        elif anchor and p.endswith('.md') and anchor.lower() not in anchors(p): print(f'{f}: {t}: no such heading'); bad += 1
print(n, 'links,', bad, 'lead nowhere')
