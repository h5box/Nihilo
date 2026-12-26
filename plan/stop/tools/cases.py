"""Asks the program about every case in cases/ and ngspice what is true; one line for each.

    NIHILO=PROGRAM NIHILO_REGISTRY=REGISTRY python3 tools/cases.py [--sim] [--press] [-v] [NAME ..]

`--sim` asks the simulator of the program as well, `--press` asks it whether a button that is pressed once, with
nothing prepared, contradicts a false proof, `-v` prints what it says.

FALSE PROOF: J021, and the net stays alive; NAMED if J021 itself says that it has counted on what is wrong here.
FALSE ALARM: J020 as an error, and the stop cuts; NOT PROVED if it is only a warning, as J024.
TOO SOFT: the net stays alive through ordinary parts, and there is only a warning; TOO HARD: an error although only a
small way is left (see SMALL). NOT LISTED: something on which the proof rests is not named.
Ends with 2 if a case could not be read by the program or by ngspice, with 1 as long as there is a false proof, a false
alarm, something too soft or not listed, and with 0 otherwise."""
import os, pathlib, re, shutil, subprocess, sys

HOME = pathlib.Path(__file__).resolve().parent.parent
ENV = dict(os.environ)
ENV.setdefault("NIHILO", "nihilo")
ENV.setdefault("NIHILO_CACHE", str(HOME / "cache"))
ENV.setdefault("TMPDIR", str(HOME / "tmp"))

# What a proof may count on, if it says so.
MAY = {"thin-ground-wire": r"the grounds of .* differ by less than", "beat-from-outside": r"beat\b[^;]*\b(still|swing|constant|move)"}

# Ways that are small: diodes and resistors inside of chips, what moves (pumps, coils that are switched, a beat from
# outside), leakage, a gate in the air. J024 is enough for them; every other way goes through ordinary parts.
SMALL = set("""beat-from-outside boost-converter chip-without-a-model clamp-of-an-analog-input coil-at-a-bridge
doubler-on-a-supply feedback-through-a-regulator gate-line-from-a-panel ground-line-of-a-reader internal-pull
leak-of-a-diode multiplexer-feeds-its-supply pump-at-a-converter pump-at-a-held-supply pump-beside-a-minus-supply
pump-of-a-pin random-corner-of-a-zener random-rail-above-its-name relay-coil-as-a-boost slow-gate-and-pulsed-supply
zener-below-its-voltage p-channel-behind-pulses n-channel-behind-pulses n-channel-on-a-moving-source
heater-in-pulses-and-a-slow-gate rail-that-sags-as-a-pump coil-behind-a-resistor pin-behind-a-resistor-at-a-dead-regulator
coil-fed-through-a-resistor boost-converter-fed-through-a-resistor pump-at-a-converter-with-a-shunt
pump-at-a-converter-without-a-named-voltage boost-converter-with-a-shunt coil-at-a-bridge-with-a-shunt
coil-with-a-zener-diode-of-too-many-volts megohm-at-a-coil-behind-a-contact bridge-with-a-weak-feed-and-little-load""".split())

def run(*words, cwd):
    r = subprocess.run(["nice", "-n", "10", *words], cwd=cwd, env=ENV, capture_output=True, text=True)
    return r.stdout + r.stderr

def limits(text):
    ends = [float(v.removesuffix("V")) for v in text.split("..") if v]
    return (min(ends[0], 0.0) if len(ends) > 1 else 0.0, ends[-1])

def pressed_once(root, case):
    """What the simulator says when somebody presses the button after 0.8 s and does nothing else. The stop itself is left
    out, so that it answers for programs that refuse it, too."""
    copy = HOME / "tmp" / "press"
    shutil.rmtree(copy, ignore_errors=True)
    shutil.copytree(root, copy)
    main = copy / "hw/main.nhl"
    text = main.read_text().split("\nscenario")[0]
    button = re.search(r"press (\S+);", text)[1]
    main.write_text("\n".join(l for l in text.splitlines() if not l.strip().startswith("stop ")) + f"""
scenario pressed for 1100ms {{
    at 800ms set {button}.pressed 1
    expect volts {case['net']} {case['limit'] if '..' in case['limit'] else '..' + case['limit']} from 900ms
}}
""")
    text = run(ENV["NIHILO"], "sim", cwd=copy)
    said = re.findall(r"^\s*FAIL\s+expect volts (\S+ \S+ from \S+\s+.*)$|(FAULT\s+\S+: the gate .*)$|^\S+\s+(passed)\s.*simulated", text, re.M)
    shutil.rmtree(copy, ignore_errors=True)
    return "; ".join(" ".join("".join(f).split()) for f in said) or "NO ANSWER: " + " ".join(text.split())[-300:]

def one(root, sim, loud, press=False):
    case = dict(line.split(" = ", 1) for line in (root / "case.txt").read_text().splitlines())
    text = run(ENV["NIHILO"], "check", cwd=root)
    # A proof counts whatever else is said beside it, then an error, then what is no error.
    codes = re.findall(r"^(error|warning|note)\[(J02\d)\]: (.*)\n(?:(?!^\w+\[).*\n)*?\s*help: (.*)", text, re.M)
    codes.sort(key=lambda c: (c[1] != "J021", c[0] != "error"))
    errors = [c for c in re.findall(r"^error\[(\w+)\]", text, re.M) if not c.startswith("J02")]
    warned = [c for c in re.findall(r"^warning\[(J\w+)\]", text, re.M) if c != "J005"]
    volts = {k: float(v) for k, v in re.findall(r"^v\((\S+)\) = (\S+)", run("ngspice", "-b", "truth.cir", cwd=root), re.M)}
    # In the decks of random machines a net has the name of its board in front.
    out = "out" if "out" in volts else case["net"].replace("/", "_").lower()
    if not codes or out not in volts or any(e.startswith("E") for e in errors):
        return "NOT READ", f"no answer: {codes} {volts} {text[:300]}"
    hard, code, message, help_text = codes[0]
    low, high = limits(case["limit"])
    cut = low - 0.05 <= volts[out] <= high + 0.05
    needless = "FALSE ALARM" if hard == "error" else "NOT PROVED"
    if case["kind"] == "list":
        # A right machine; its net stays alive in truth.cir only because the part in question has failed there.
        verdict = needless if code != "J021" else "ok" if case["names"] in help_text else "NOT LISTED"
    else:
        # J022 says that the net has no more than allowed, before the press and after it.
        said = {("J021", False): "FALSE PROOF", ("J021", True): "ok", ("J022", False): "WRONG J022"}
        small = root.name in SMALL
        alive = "TOO HARD" if small and hard == "error" else "ok" if small or hard == "error" else "TOO SOFT"
        verdict = said.get((code, cut), needless if cut else alive)
        if verdict == "FALSE PROOF" and root.name in MAY and re.search(MAY[root.name], help_text):
            verdict = "NAMED"
    line = f"{code}  {case['net']:7} has {volts[out]:8.3f} V, allowed {case['limit']:8}"
    if out == "out":
        line += "".join(f", v({k}) {v:.3f}" for k, v in volts.items() if k != out)
    line += f"  other errors: {' '.join(errors)}" if errors else ""
    line += f"  warned: {' '.join(warned)}" if warned else ""
    if loud:
        line += f"\n    {message}\n    {help_text}"
    if press and case["kind"] == "proof":
        line += "\n    pressed once: " + pressed_once(root, case)
    if sim and "random" in root.name:
        line += "\n    its simulator: not asked"
    elif sim:
        if case["kind"] == "alarm":
            # Nothing is built from a machine with an error: without the stop, and with the button pressed by hand.
            copy = HOME / "tmp" / "sim"
            shutil.rmtree(copy, ignore_errors=True)
            shutil.copytree(root, copy)
            main = copy / "hw/main.nhl"
            kept = [l for l in main.read_text().split("\nscenario")[0].splitlines() if not l.strip().startswith("stop ")]
            main.write_text("\n".join(kept) + f"""
scenario pressed for 300ms {{
    {'at 0s ' + case['start'] if 'start' in case else ''}
    at 100ms {case['press']}
    expect volts {case['net']} 2V.. from 60ms to 95ms
    expect volts {case['net']} ..{high}V from 200ms
}}
""")
            root = copy
        text = run(ENV["NIHILO"], "sim", cwd=root)
        found = re.findall(r"^\s*(FAIL .*)$|^\S+\s+(passed)\s.*simulated|^(error\[(?:S0(?:0[2-9]|1\d)|J023|J025)\].*)$", text, re.M)
        line += "\n    its simulator: " + ("; ".join(sorted({" ".join("".join(f).split()) for f in found})) or text[-300:])
        shutil.rmtree(root / "build", ignore_errors=True)
    return verdict, line

if __name__ == "__main__":
    names = [a for a in sys.argv[1:] if not a.startswith("-")]
    found, kinds, lines = {}, {}, []
    for root in sorted((HOME / "cases").iterdir()):
        if (root / "case.txt").exists() and (not names or root.name in names):
            verdict, line = one(root, "--sim" in sys.argv, "-v" in sys.argv, "--press" in sys.argv)
            kind = re.match(r"kind = (\w+)", (root / "case.txt").read_text())[1]
            found[verdict] = found.get(verdict, 0) + 1
            kinds[kind] = kinds.get(kind, 0) + 1
            lines.append((kind, line))
            print(f"{verdict:12}{root.name:32}{line}", flush=True)
    n = lambda verdict: found.get(verdict, 0)
    contradicted = sum(k == "proof" and bool(re.search("its simulator: .*(FAIL|J023|J025)|pressed once: b", line)) for k, line in lines)
    if {"--sim", "--press"} & set(sys.argv):
        print(f"its simulator contradicts {contradicted} of {kinds.get('proof', 0)} proofs that are false or have been once")
    print(f"cases: false proofs {n('FALSE PROOF')} of {kinds.get('proof', 0)} ({n('NAMED')} more by what J021 names), "
          f"false alarms {n('FALSE ALARM')} of {kinds.get('alarm', 0) + kinds.get('list', 0)}, "
          f"ordinary ways with a warning only {n('TOO SOFT')}, wrong lists {n('NOT LISTED')} of {kinds.get('list', 0)}, "
          f"wrong J022 {n('WRONG J022')}; not proved as a warning {n('NOT PROVED')}, errors for small ways {n('TOO HARD')}, "
          f"not read {n('NOT READ')}")
    bad = sum(n(v) for v in ("FALSE PROOF", "FALSE ALARM", "TOO SOFT", "NOT LISTED", "WRONG J022"))
    sys.exit(2 if n("NOT READ") else 1 if bad else 0)
