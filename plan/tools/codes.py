#!/usr/bin/env python3
"""codes.py BASE REF..: codes of docs/DIAGNOSTICS.md whose title at a branch differs from the base, new ones, and clashes between branches."""
import re, subprocess, sys
def titles(ref):
    t = subprocess.run(['git', 'show', f'{ref}:docs/DIAGNOSTICS.md'], capture_output=True, text=True).stdout
    return dict(re.findall(r'(?m)^###+ ([A-Z]\d{3}) - (.*)$', t))
base = titles(sys.argv[1]); seen = {}
for ref in sys.argv[2:]:
    for code, title in titles(ref).items():
        if base.get(code) != title:
            seen.setdefault(code, {}).setdefault(title, []).append(ref.rsplit('nihilo-', 1)[-1])
for code in sorted(seen):
    many = len(seen[code]) + (code in base) > 1
    print(('CLASH ' if many else 'new   ') + code)
    if code in base: print(f'      base: {base[code]}')
    for title, who in seen[code].items(): print(f'      {",".join(who)}: {title}')
used = sorted(set(base) | set(seen))
for letter in sorted({c[0] for c in used}):
    have = {int(c[1:]) for c in used if c[0] == letter}
    print(letter, 'highest', max(have), 'free below:', [n for n in range(1, max(have)) if n not in have])
