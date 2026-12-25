#!/usr/bin/env python3
"""loosened.py TRAIN WHO..: checks that an ordinary commit of claude/nihilo-WHO, not yet in TRAIN, has removed or changed. A person reads them."""
import subprocess, sys, re
def git(*a): return subprocess.run(['git', *a], capture_output=True, text=True).stdout
def check(l): return re.search(r'\bassert|\bexpect .*(\.\.|never|by )|TOLERANCE|_MAX\b|LIMIT|within|#\[ignore', l)
train = sys.argv[1]
for who in sys.argv[2:]:
    for c in git('rev-list', '--no-merges', '--reverse', f'{train}..origin/claude/nihilo-{who}').split():
        name = git('log', '-1', '--format=%h %s', c).strip()[:100]
        out = git('show', '-U0', '--format=', c, '--', ':(glob)crates/*/tests/**', ':(glob)crates/*/src/**', 'registry', 'examples')
        file, told = '', False
        for part in re.split(r'(?m)^(?=diff --git |@@ )', out):
            if part.startswith('diff --git'):
                file = part.split(' b/')[-1].split('\n')[0]
                continue
            minus = [l for l in part.split('\n')[1:] if l.startswith('-')]
            plus = [l for l in part.split('\n')[1:] if l.startswith('+')]
            old = {l[1:].strip() for l in minus}; new = {l[1:].strip() for l in plus}
            gone = [l for l in minus if l[1:].strip() not in new and check(l)]
            if not gone: continue
            if not told:
                print(f'#### {who} {name}'); told = True
            print(f'== {file} {part.split(chr(10))[0][:60]}')
            for l in gone[:6]: print('  ' + l[:230])
            for l in [l for l in plus if l[1:].strip() not in old and check(l)][:6]: print('  ' + l[:230])
