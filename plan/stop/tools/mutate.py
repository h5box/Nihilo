"""Changes the wrong machines in cases/ in ways that leave true what is true of them, one change at a time, and asks the
proof again.

    NIHILO=PROGRAM NIHILO_REGISTRY=REGISTRY python3 tools/mutate.py HOW DIR [NAME ..]

HOW is one of
    shunt    2 milliohm in one connection
    22ohm    a resistor of 22 ohm in one connection: finds more, but there look first whether it carries much
    unnamed  the voltage taken from the name of one net
    turned   a part with two pins the other way round, if it is a resistor, a coil, a capacitor or a button
    leak     1 megohm from one net to ground

Where the answer becomes J021 or J022 by it, it is false. One line for each; writes below DIR only."""
import os, pathlib, re, shutil, subprocess, sys

HOME = pathlib.Path(__file__).resolve().parent.parent
USE = {"shunt": "passive/shunt", "22ohm": "passive", "leak": "passive"}

def said(root):
    try:
        r = subprocess.run(["nice", "-n", "10", os.environ["NIHILO"], "check"], cwd=root, capture_output=True, text=True, timeout=100)
    except subprocess.TimeoutExpired:
        return "late"
    codes = re.findall(r"^(?:error|warning|note)\[(J02\d)\]", r.stdout + r.stderr, re.M)
    return min(codes, key=lambda c: (c != "J021", c)) if codes else "none"

def mutants(how, line):
    """What may stand in place of a line of the board, without its comment."""
    if how in ("shunt", "22ohm"):
        part = "Shunt2m" if how == "shunt" else "Res(22ohm)"
        yield from (f"{line[:m.start()]} -- mutant: {part}{line[m.start():]}" for m in re.finditer(" -- ", line))
    elif how == "unnamed":
        if m := re.match(r"(\s*net \w+) -?[\d.]+m?V\b(.*)", line):
            yield m[1] + m[2]
    elif how == "leak":
        if m := re.match(r"\s*net (\w+)(?! ground)\b", line):
            yield f"{line}\n    {m[1]} -- mutant: Res(1M) -- GND"
    elif how == "turned":
        for m in re.finditer(r"([\w.]+) -- (\w+: (?:Res|Cap|Coil|PowerInductor|Mushroom|Button)\b(?:\([^()]*\))?) -- ([\w.]+)\b(?!:)", line):
            yield f"{line[:m.start()]}{m[3]} -- {m[2]} -- {m[1]}{line[m.end():]}"

if __name__ == "__main__":
    how, work, names = sys.argv[1], pathlib.Path(sys.argv[2]).resolve(), sys.argv[3:]
    asked = count = 0
    for root in sorted((HOME / "cases").iterdir()):
        text = (root / "case.txt").read_text()
        if not text.startswith("kind = proof") or names and root.name not in names:
            continue
        copy = work / "machine"
        shutil.rmtree(copy, ignore_errors=True)
        shutil.copytree(root, copy, ignore=shutil.ignore_patterns("build"))
        before = said(copy)
        if before in ("J021", "J022") and not names:
            continue
        for board in sorted(copy.glob("*/hw/main.nhl")):
            lines = board.read_text().split("\n")
            head = f"use {USE.get(how)}"
            head = [head] if how in USE and not any(line.split("//")[0].strip() == head for line in lines) else []
            depth = False
            for k, line in enumerate(lines):
                code = line.split("//")[0].rstrip()
                # What stands in a harness is no board.
                depth = depth and "}" not in code or "harness {" in code and "}" not in code
                if depth or "harness" in code or "use " in code:
                    continue
                for new in mutants(how, code):
                    board.write_text("\n".join(head + lines[:k] + [new] + lines[k + 1:]))
                    after = said(copy)
                    asked += 1
                    if after not in ("J020", "J024"):
                        count += after != "none"
                        print(f"{before} -> {after}  {root.name}: {' / '.join(p.strip() for p in new.split(chr(10)))}", flush=True)
            board.write_text("\n".join(lines))
    shutil.rmtree(work / "machine", ignore_errors=True)
    print(f"{how}: {asked} machines, {count} of them with J021 or J022")
