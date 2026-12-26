#!/usr/bin/env python3
"""Compiles the C files of one simulator, as nihilo has asked its compiler to, for WebAssembly.

    build.py LINK OUT.wasm [flags]

`work/notes` holds what nihilo has asked its compiler for (see work/clang); LINK is the note of the simulator to be built.
host.c gives way to host_page.c, page.c takes serve.c in, and with --plain the circuit and its solvers give way to
plain_circuit.c. Everything else, the firmware first, is what the native simulator is made of."""
import pathlib, re, subprocess, sys, concurrent.futures as cf

W = pathlib.Path(__file__).resolve().parent.parent
link_note, target, extra = sys.argv[1], sys.argv[2], sys.argv[3:]
plain = '--plain' in extra
extra = [a for a in extra if a != '--plain']
obj = W / 'obj' / pathlib.Path(target).stem
obj.mkdir(parents=True, exist_ok=True)
for old in obj.iterdir():
    old.unlink()
made = {}
for note in (W / 'work' / 'notes').iterdir():
    cwd, *args = note.read_text().split('\n')[:-1]
    if '-c' in args:
        made[re.search('([0-9a-f]{64})[.]o$', args[args.index('-o') + 1])[1]] = args
jobs = []
for o in re.findall('([0-9a-f]{64})[.]o\n', pathlib.Path(link_note).read_text()):
    args = made[o]
    at = args.index('-c')
    source = pathlib.Path(args[at + 1])
    out = args.index('-o')
    flags = [a for i, a in enumerate(args) if i not in (at, at + 1, out, out + 1) and a not in ('-Wall', '-Wextra', '-O2')]
    ours = {'host.c': 'host_page.c', 'serve.c': 'page.c'}
    if plain and source.name == 'wires.c':
        continue
    if plain and source.name == 'circuit.c':
        ours['circuit.c'] = 'plain_circuit.c'
    if source.name in ours:
        flags.append('-I' + str(source.parent))
        source = W / 'src' / ours[source.name]
    jobs.append((flags, source))
common = ['clang-18', '--target=wasm32-wasi', '-D_WASI_EMULATED_SIGNAL', '-w', '-O2', '-mbulk-memory', '-msign-ext', '-mnontrapping-fptoint', *extra]

def one(job):
    flags, source = job
    o = obj / (source.parent.name + '-' + source.stem + '.o')
    done = subprocess.run([*common, *flags, '-c', str(source), '-o', str(o)], capture_output=True, text=True)
    if done.returncode:
        sys.exit(f'{source}: {done.stderr[:3000]}')
    return str(o)

with cf.ThreadPoolExecutor(3) as pool:
    objects = list(pool.map(one, jobs))
link = subprocess.run([*common, '-mexec-model=reactor', *objects, '-o', target, '-Wl,-z,stack-size=1048576', '-Wl,--gc-sections',
                       *([] if '-g2' in extra else ['-Wl,--strip-debug']), '-lwasi-emulated-signal', '-lm'], capture_output=True, text=True)
if link.returncode:
    sys.exit(link.stderr[:3000])
print(len(objects), 'files:', ' '.join(sorted(s.name for _, s in jobs)), pathlib.Path(target).stat().st_size, 'bytes')
