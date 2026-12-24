#!/usr/bin/env python3
"""Runs every referee on finished packages of the two devices.

usage: judge.py SENTINEL_PACKAGE LAMPE_PACKAGE [WORK_DIR]

A package is the directory build/fab that `nihilo fab` wrote."""
import json, os, re, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
if len(sys.argv) < 3:
    sys.exit(__doc__)
PK = {n: os.path.abspath(p) for n, p in zip(("sentinel", "lampe"), sys.argv[1:3])}
WORK = os.path.abspath(sys.argv[3] if len(sys.argv) > 3 else "referee-out")
SIZE = {"sentinel": ("50", "38"), "lampe": ("56", "34")}
PY = os.environ.get("NIHILO_PYTHON", sys.executable)
# pcbnew comes with the python of the system
KICAD = os.environ.get("KICAD_PYTHON", "/usr/bin/python3")
ENV = dict(os.environ, NIHILO_REPO=os.path.dirname(os.path.dirname(HERE)), PACKAGES=json.dumps(PK), PYTHONDONTWRITEBYTECODE="1")

for n, p in PK.items():
    if not os.path.exists(f"{p}/manifest.json"):
        sys.exit(f"{p} is no finished package of {n}")


def run(name, cmd, need=None, never=None, sub=""):
    """In a directory of its own: some write pictures under fixed names."""
    d = f"{WORK}/{sub or name}"
    shutil.copytree(HERE, d, dirs_exist_ok=True, ignore=shutil.ignore_patterns("devices", "judge.py", "README.md"))
    r = subprocess.run(cmd, cwd=d, env=ENV, shell=isinstance(cmd, str), executable="/bin/bash" if isinstance(cmd, str) else None, capture_output=True, text=True)
    text = r.stdout + r.stderr
    open(f"{WORK}/{name}.txt", "w").write(text)
    bad = r.returncode != 0 or need and not re.search(need, text) or never and re.search(never, text)
    return name, "LOOK" if bad else "ok" if need or never else "read"


os.makedirs(WORK, exist_ok=True)
jobs = []
for n, p in PK.items():
    w, h = SIZE[n]
    nets = [p, n, w, h, f"{n}_ref.py"]
    j = " ".join(f"'{x}'" for x in nets)
    # nets.py leaves NAME-nets.json for the others
    jobs.append((f"nets-{n}", f"'{PY}' nets.py {j} && cp {n}-nets.json '{WORK}'", "SAME CIRCUIT", "BARREL|COPPER IN|island without|parts differ"))
    jobs.append((f"masks-{n}", [PY, "masks.py", *nets], "openings", "shows|via hole"))
    jobs.append((f"gap-{n}", [PY, "gap.py", *nets], None, None))
    jobs.append((f"plots-{n}", [PY, "plots.py", *nets], None, None))
    jobs.append((f"drc-{n}", [KICAD, "drc.py", f"{p}/electronics/{n}.kicad_pcb"], r"own Counter\(\)[\s\S]*factory Counter\(\)", None))
    jobs.append((f"solids-{n}", [PY, "m1.py", p], "base-lid common", "valid False|closed False|stl False"))
    jobs.append((f"fit-{n}", [PY, "m2.py", n, p], None, "COLLISION|parts overlap|board vs"))
    jobs.append((f"jig-{n}", [PY, "jig.py", n, p], r"right way: \[\]\n[\s\S]*assembly: \[\]", None))
    jobs.append((f"probes-{n}", [PY, "probes.py", n, p, w, h], None, "centre False"))
    jobs.append((f"print-{n}", [PY, "print.py", p], None, None))
    elf = f"{p}/firmware/{n}.elf"
    jobs.append((f"stack-{n}", f"llvm-objdump-18 -d --no-show-raw-insn '{elf}' > s.dis && '{PY}' stack.py s.dis && llvm-size-18 '{elf}'", None, "REC "))
s = PK["sentinel"]
elf = f"{s}/firmware/sentinel.elf"
jobs += [
    ("probe-pads", [KICAD, "pp.py"], None, "WRONG"),
    ("drc-planted", [KICAD, "drcfault.py", f"{s}/electronics/sentinel.kicad_pcb"], r"\[clearance\]", None),
    ("screws", [PY, "screw.py"], None, None),
    ("lands", [KICAD, "lands.py"], None, None),
    ("drop", f"'{KICAD}' pads.py '{s}/electronics/sentinel.kicad_pcb' 50 38 sp.json && '{PY}' drop.py '{s}'", "drop uV", None),
    ("spice", "cd spice && for f in up plug tone; do echo \"== $f\"; ngspice -b $f.cir; done", "tb1", None),
    # Routines of the image itself, against the instructions of qemu's larger core.
    ("qemu", f"""set -e; at() {{ llvm-nm-18 '{elf}' | awk -v s=$1 '$3==s {{print "0x"$1}}'; }}
cp '{s}/firmware/sentinel.bin' x.bin
clang-18 --target=riscv32-unknown-elf -march=rv32imc -mabi=ilp32 -O1 -ffreestanding -nostdlib -mno-relax -fuse-ld=lld \\
  -DUDIV=$(at __udivsi3) -DMUL=$(at __mulsi3) -DFIXED=$(at text_fixed) -Wl,-T,stub.ld -o stub.elf stub.c img.s
qemu-riscv32 -B 0x100000000 ./stub.elf""", "arith same", None),
]
with ThreadPoolExecutor(int(os.environ.get("REFEREE_JOBS", "4"))) as pool:
    done = list(pool.map(lambda j: run(*j), jobs))
# These two need the names that nets.py has found.
for name, cmd, need, never in [("lists", [PY, "cpl.py"], "rows", r"(?m)^\w+ [^C\s]\w* \S+ \[")] + [
    (f"caps-{n}", [PY, "caps.py", PK[n], n, *SIZE[n], f"{n}_ref.py"], None, None) for n in PK
]:
    os.makedirs(f"{WORK}/{name}", exist_ok=True)
    for n in PK:
        if os.path.exists(f"{WORK}/{n}-nets.json"):
            shutil.copy(f"{WORK}/{n}-nets.json", f"{WORK}/{name}")
    done.append(run(name, cmd, need, never))
for name, verdict in done:
    print(f"{verdict:5} {name}")
print(f"the words of each are in {WORK}/NAME.txt; `read` means: compare the numbers yourself")
sys.exit(any(v == "LOOK" for _, v in done))
