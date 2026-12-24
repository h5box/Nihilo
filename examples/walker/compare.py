"""Which joints walk, and how surely: each kind takes eight walks that differ by 2 mm in the length of a step.

    compare.py [--nihilo nihilo] [--at-once 4] [--load 2] [--sole 0.015]
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys

KINDS = {"ideal": ["ideal"], "servos, P 16": ["whole", "--gain", "16"], "servos, P 32": ["whole", "--gain", "32"]}
LENGTHS = [0.024, 0.026, 0.028, 0.030, 0.032, 0.034, 0.036, 0.038]
BALANCE = [(0, 0), (0.5, 0.05), (1, 0.05)]


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--nihilo", default="nihilo")
    p.add_argument("--at-once", type=int, default=4)
    p.add_argument("--load", type=float, default=2)
    p.add_argument("--sole", type=float, default=0.015)
    a = p.parse_args()

    def one(job):
        (gain, damping), kind, length = job
        more = dict(nihilo=a.nihilo, load=a.load, sole=a.sole, balance=gain, damping=damping, length=length)
        more = [x for name, value in more.items() for x in (f"--{name}", str(value))]
        script = Path(__file__).with_name("walk.py")
        out = subprocess.run([sys.executable, "-B", script, *KINDS[kind], *more], stdout=subprocess.PIPE, check=True)
        return json.loads(out.stdout)

    jobs = [(b, k, n) for b in BALANCE for k in KINDS for n in LENGTHS]
    with ThreadPoolExecutor(a.at_once) as pool:
        done = dict(zip(jobs, pool.map(one, jobs)))
    for b in BALANCE:
        for k in KINDS:
            walks = [done[b, k, n] for n in LENGTHS]
            stood = [w for w in walks if w["fell"] is None]
            far = f"{100 * sum(w['metres'] / w['wanted'] for w in stood) / len(stood):.0f} % of the way" if stood else ""
            fell = ", ".join(f"{w['fell']:.1f}" for w in walks if w["fell"] is not None)
            print(f"balance {b[0]:3} {k:13} {len(stood)} of {len(walks)} {far:16} fell after s: {fell or '-'}")


if __name__ == "__main__":
    main()
