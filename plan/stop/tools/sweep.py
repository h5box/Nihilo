"""Every part of a registry alone on a board: what does the proof say of a net that the button takes a resistor away from,
while a pin of the part goes on lying at it?

    NIHILO=PROGRAM NIHILO_REGISTRY=REGISTRY python3 tools/sweep.py [--world] [--pump] [--kind=CLASS] DIR [NAME ..]

Each supply pin has a supply of its own inside its range, inputs hang on the controller, and each pin that may give something
has a net, a load of 10 kohm and a button of its own. J021 or J022 at a pin that can give more than 1 V is a false proof: read
the package. `--world` takes the parts of the world outside instead, `--kind` those of one class. With `--pump` the net hangs
at the pin through a capacitor and two diodes, all inputs are pulled up, and there J021 is false at a pin that goes up and down while the part works.
One line for each pin; writes below DIR only."""
import os, pathlib, re, subprocess, sys

ROOT = pathlib.Path(os.environ["NIHILO_REGISTRY"]).resolve()
HOME = pathlib.Path(__file__).resolve().parent.parent
WORLD = "--world" in sys.argv
PUMP = "--pump" in sys.argv
KIND = next((a.split("=")[1] for a in sys.argv if a.startswith("--kind=")), None)
SKIP = {"harness", "connector", "mcu", "resistor", "capacitor", "test-point"}
TESTED = ["power-out", "output", "passive", "analog", "bidir"]
MOST = 12

def volts(text):
    m = re.search(r"operating (-?[\d.]+)?(m?V)?\.\.(-?[\d.]+)?(m?V)?", text)
    if not m:
        return None, None
    unit = lambda v, u: None if v is None else float(v) * (1e-3 if u == "mV" else 1)
    return unit(m[1], m[2] or m[4]), unit(m[3], m[4])

def parts():
    for f in sorted(ROOT.rglob("package.nhl")):
        if "test" in f.relative_to(ROOT).parts:
            continue
        for text in re.split(r"^part ", f.read_text(), flags=re.M)[1:]:
            text = text.split("\n}")[0]
            kind = (re.search(r"^\s*class ([\w-]+)", text, re.M) or [0, "?"])[1]
            pins = re.findall(r'^\s*pin ((?:[\w-]+ )+?)("[^"]+"|[\w+\-~/]+) (ground|power-in|power-out|input|output|bidir|open-drain|passive|analog|no-connect)\b(.*)$', text, re.M)
            if pins and (kind == "harness" if WORLD else kind not in SKIP) and KIND in (None, kind):
                yield f.parent.relative_to(ROOT), re.match(r"\w+", text)[0], kind, pins

def board(package, name, pins, only=None):
    """`only`: the one supply pin that has a supply."""
    lines, tested, used = [], [], 0
    for i, (_, pin, kind, rest) in enumerate(pins):
        at = f"u.{pin}"
        if kind == "ground":
            lines.append(f"    {at} -- GND")
        elif kind == "power-in":
            low, high = volts(rest)
            if high is not None and high <= 0:
                lines.append(f"    {at} -- GND")
                continue
            if only not in (None, pin):
                continue
            v = 5.0 if high is None else min(high * 0.9, 24.0)
            v = round(max(v, low or 0.0), 1)
            lines.append(f"    net S{i} {v}V\n    harness {{ s{i}: Fixed({v}V); s{i}.P -- S{i}; s{i}.N -- GND }}\n    {at} -- S{i}")
        elif kind == "input":
            if PUMP:
                lines.append(f"    {at} -- on{i}: Res(100k) -- V5")
            elif used < 12:
                lines.append(f"    {at} -- mcu.out(x{used})")
                used += 1
    for want in TESTED:
        for i, (_, pin, kind, _) in enumerate(pins):
            if kind == want and len(tested) < MOST:
                n = len(tested)
                tested.append((pin, kind))
                way = f"net P{n}; u.{pin} -- P{n}; P{n} -- c{n}: Cap(100nF) -- Q{n}; GND -- da{n}: Diode4148 -- Q{n}; Q{n} -- db{n}: Diode4148 -- OUT{n}\n    net Q{n}"
                way = way if PUMP else f"u.{pin} -- OUT{n}"
                lines.append(f"    net OUT{n} 5V\n    {way}\n    V5 -- stop{n}: Mushroom -- r{n}: Res(10k) -- OUT{n}\n    OUT{n} -- l{n}: Res(10k) -- GND")
    head = f"use case/parts\nuse passive\nuse mcu/ch32v003\nuse world/bench-supply\n{'use diode/1n4148w' + chr(10) if PUMP and str(package) != 'diode/1n4148w' else ''}use {package}\n\ndevice Board {{\n    net V5 5V\n    net GND ground\n"
    head += "    harness { main: BenchSupply; main.P -- V5; main.N -- GND }\n    mcu: Ch32v003; mcu.VDD -- V5; mcu.VSS -- GND\n"
    if not WORLD:
        return head + f"    u: {name}\n" + "\n".join(lines) + "\n}\n", tested
    # What is no part of the board stands in a harness with all its wires.
    lines = "\n".join(lines).split("\n")
    ours = [l.strip() for l in lines if l.strip().startswith("u.")]
    return head + "\n".join(l for l in lines if not l.strip().startswith("u.")) + f"\n    harness {{\n        u: {name}\n        " + "\n        ".join(ours) + "\n    }\n}\n", tested

def ask(d, text, tested):
    for sub in ("board/hw", "hw", "board/packages/case/parts"):
        (d / sub).mkdir(parents=True, exist_ok=True)
    for f in (HOME / "tmp/parts").iterdir():
        (d / "board/packages/case/parts" / f.name).write_text(f.read_text())
    (d / "nihilo.toml").write_text('[machine]\nname = "sweep"\n')
    (d / "board/nihilo.toml").write_text('[device]\nname = "board"\n')
    (d / "board/hw/main.nhl").write_text(text)
    stops = "\n".join(f"    stop halt{n} {{ press b/stop{n}; cuts b/OUT{n} ..1V; within 50ms }}" for n in range(len(tested)))
    (d / "hw/main.nhl").write_text(f"use board\n\nmachine M {{\n    b: Board\n{stops}\n}}\n")
    try:
        r = subprocess.run(["nice", "-n", "10", os.environ["NIHILO"], "check"], cwd=d, capture_output=True, text=True, timeout=100)
    except subprocess.TimeoutExpired:
        return None, "no answer in 100 s"
    said = r.stdout + r.stderr
    codes = {}
    for hard, code, n in re.findall(r"^(error|warning|note)\[(J02[0124])\]: .*?halt(\d+)\b", said, re.M):
        codes.setdefault(int(n), code)
    return codes, "; ".join(re.findall(r"^error\[(E.*)$", said, re.M))[:160]

if __name__ == "__main__":
    words = [a for a in sys.argv[1:] if not a.startswith("--")]
    d, names = pathlib.Path(words[0]).resolve(), words[1:]
    count = {}
    for package, name, kind, pins in parts():
        if names and name not in names:
            continue
        fed = [p for _, p, k, _ in pins if k == "power-in"]
        for only in [None] + (fed if 1 < len(fed) < 5 else []):
            text, tested = board(package, name, pins, only)
            if not tested:
                break
            codes, wrong = ask(d / f"{name}-{only}" if names else d, text, tested)
            if not codes:
                print(f"NOT READ  {package}:{name}: {wrong}", flush=True)
                count["not read"] = count.get("not read", 0) + 1
                break
            for n, (pin, k) in enumerate(tested):
                code = codes.get(n, "none")
                count[code] = count.get(code, 0) + 1
                if code in ("J021", "J022", "none"):
                    rest = next(r for _, p, _, r in pins if p == pin)
                    alone = f"  with {only} alone" if only else ""
                    print(f"{code}  {k:10} {package}:{name}.{pin}{alone}  [{' '.join(rest.split())[:70]}]", flush=True)
    print("pins by answer:", ", ".join(f"{k} {v}" for k, v in sorted(count.items())))
