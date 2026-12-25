"""Counts what can break in a device, one thing at a time: the referee of `src/faults/list.rs`, whose rules it follows without its code.

It reads the netlist as `check` prints it, and the packages as text. A device of this directory and its list in `names/`:

    nihilo -C DEVICE check --netlist --json > netlist.json
    python3 -I count.py --list netlist.json ../../../../registry DEVICE > names/DEVICE.txt

`--list` prints every fault by its name, and `= NAME` behind those that make a circuit that is in the list already. Without it: how many of each
kind. When the two disagree, neither is right by itself: look which of them breaks a rule.

- An element fails in the ways of MODES. The name says which one only where a part has several.
- The gate or base of a transistor comes off. So does each pin of a chip that has more than three, and it touches ground or the chip's supply.
- Neighbouring pads of a part with three pins or more touch: closer than 1.4 mm, and no third pad is closer to both.
- Each contact of a connector opens, and the plug comes out. The wires of one thing outside touch, any two of up to four, of more only neighbours; one
  that arrives at no connector breaks. A source outside does neither.
- A controller hangs, stands still, restarts, runs at half or twice its clock. A sensor keeps its value, is silent, or wrong to either side.
- A part beside the board breaks only as its package says: `fails lost at 1 ".."`.
- Two faults that join the same nets are one circuit.
"""
import json, os, re, sys, math
from collections import Counter, defaultdict

def strip(text):
    out = []
    for line in text.split("\n"):
        i, quoted = 0, False
        while i < len(line):
            c = line[i]
            if c == '"':
                quoted = not quoted
            if not quoted and line.startswith("//", i):
                break
            i += 1
        out.append(line[:i])
    return "\n".join(out)

def blocks(text, word):
    """name, body of every `word NAME .. { .. }`"""
    for m in re.finditer(r"(?m)^\s*" + word + r"\s+([A-Za-z_][\w\-]*)[^{\n]*\{", text):
        depth, i = 1, m.end()
        while depth:
            c = text[i]
            depth += c == "{"
            depth -= c == "}"
            i += 1
        yield m.group(1), text[m.end():i - 1]

def inner(body, word):
    m = re.search(r"(?m)^\s*" + word + r"\b[^{\n]*\{", body)
    if not m:
        return ""
    depth, i = 1, m.end()
    while depth:
        c = body[i]
        depth += c == "{"
        depth -= c == "}"
        i += 1
    return body[m.end():i - 1]

KINDS = "resistor capacitor inductor diode nmos pmos npn pnp ldo switch supply load opamp sense bridge battery pmsm dcmotor".split()

def parts_of(files):
    defs = {}
    for f in files:
        text = strip(open(f, encoding="utf-8").read())
        for name, body in blocks(text, "part"):
            d = {"name": name, "file": f}
            m = re.search(r"\bclass\s+([\w\-]+)", body)
            d["class"] = m.group(1) if m else "?"
            pins = {}
            for m in re.finditer(r"(?:^|[;\n])\s*pin\s+([\w]+)\s+([\w+\-/~.]+)\s+(power-in|power-out|ground|input|output|bidir|open-drain|analog|passive|no-connect)", body):
                pins[m.group(2)] = (m.group(1), m.group(3))
            # `pins 1 2 3 NAME kind`
            for m in re.finditer(r"(?:^|[;\n])\s*pin\s+((?:[\w]+\s+){2,}?)([A-Za-z_][\w+\-/~.]*)\s+(power-in|power-out|ground|input|output|bidir|open-drain|analog|passive|no-connect)", body):
                pins.setdefault(m.group(2), (m.group(1).split()[0], m.group(3)))
            d["pins"] = pins
            model = inner(body, "model")
            d["elements"] = [(k, n) for k, n in re.findall(r"(?:^|[;\n{])\s*(" + "|".join(KINDS) + r")\s+(\w+)\b", model)]
            d["stuck"] = re.findall(r'(?:^|[;\n])\s*fails\s+([\w\-]+)\s+at\s+([\w.+\-%]+)', body)
            pads = []
            foot = inner(body, "footprint")
            for m in re.finditer(r"pad\s+(\w+)\s+(?:(tht)\s+)?(\w+)\s+([\d.]+)mm(?:\s*x\s*([\d.]+)mm)?\s+at\s+(-?[\d.]+)mm\s+(-?[\d.]+)mm", foot):
                w = float(m.group(4)); h = float(m.group(5) or m.group(4))
                pads.append((m.group(1), float(m.group(6)), float(m.group(7)), w, h))
            d["pads"] = pads
            defs[name] = d
    return defs

def beside(d):
    """Pairs of pins whose pads are neighbours within one package."""
    number = {num: pin for pin, (num, _) in d["pins"].items()}
    pads = d["pads"]
    pairs = set()
    def gap(a, b):
        dx = max(0.0, abs(a[1] - b[1]) - (a[3] + b[3]) / 2)
        dy = max(0.0, abs(a[2] - b[2]) - (a[4] + b[4]) / 2)
        return math.hypot(dx, dy)
    for i, a in enumerate(pads):
        for j in range(i + 1, len(pads)):
            b = pads[j]
            g = gap(a, b)
            if g > 1.4 or a[0] not in number or b[0] not in number or a[0] == b[0]:
                continue
            if any(k != i and k != j and gap(a, pads[k]) < g and gap(b, pads[k]) < g for k in range(len(pads))):
                continue
            pairs.add(tuple(sorted((number[a[0]], number[b[0]]))))
    return pairs

MODES = {  # what one circuit element may do wrong: names of the modes that are played
    "resistor": ["open", "short", "half", "double"], "capacitor": ["open", "short"], "inductor": ["open", "short"], "diode": ["open", "short"],
    "nmos": ["open", "always on", "gate to source and drain"], "pmos": ["open", "always on", "gate to source and drain"],
    "npn": ["open", "always on", "gate to source and drain"], "pnp": ["open", "always on", "gate to source and drain"], "ldo": ["output off", "output at the input", "output 10% low", "output 10% high"],
    "switch": ["stays open", "stays closed"], "opamp": ["output low", "output high"], "sense": ["output low", "output high"],
    "bridge": ["one switch stays on", "one switch stays off"], "battery": ["open", "short"], "supply": [], "load": [], "pmsm": ["phase open", "phase to phase"], "dcmotor": ["open", "short"],
}
SUPPLIES = ("power-in", "power-out", "ground")
WORDS = {"always on": "always-on", "gate to source and drain": "through", "output off": "off", "output at the input": "through", "output 10% low": "low",
    "output 10% high": "high", "stays open": "stays-open", "stays closed": "stays-closed", "output low": "low", "output high": "high"}

def count(defs, parts, nets, functions, cables):
    net_of = {}
    for n in nets:
        for p in n["pins"]:
            net_of[p] = n
    rows = Counter(); effect = defaultdict(set); per_part = Counter()
    names = []; first = {}; switch = {}
    ground = next((n["name"] for n in nets if n["kind"] == "ground"), "GND")
    def joined(a, b):
        return ("joined", tuple(sorted((a, b))))
    # `wire`: how many switches it takes, 0 for what a running simulation takes as a value, a level or a touch from outside.
    def add(kind, part, key, name, wire):
        if key[0] == "joined" and ground in key[1]:
            wire = 0
        switch[key] = min(switch.get(key, 9), int(wire))
        rows[kind] += 1
        effect[key].add((kind, part))
        per_part[part] += 1
        names.append((name, first.get(key)))
        first.setdefault(key, name)
    # An open pin that listens hangs on nothing: one fault, two circuits, one switch.
    def listens(kind, part, pin, name):
        add(kind, part, ("open", part, pin, "at ground"), name, 1)
        effect[("open", part, pin, "at its supply")].add((kind, part))
    hears = {f["pins"][p] for f in functions for p in f["pins"] if f["interface"] in ("input", "adc", "i2c", "usbfs") or p in ("rx", "miso", "sda", "scl", "in", "exti")}
    chips = {}
    # What hangs outside, and is no source: the nets of each.
    outside = {}
    for p in parts:
        d = defs.get(p["type"])
        if d and d["class"] == "harness" and not any(k == "power-out" for _, k in d["pins"].values()):
            outside[p["path"]] = [w for w in d["pins"] if p["path"] + "." + w in net_of]
    classes = {p["path"]: defs[p["type"]]["class"] for p in parts if p["type"] in defs}
    def around(n):
        return {classes.get(x.rsplit(".", 1)[0]) for x in n["pins"]}
    def wires_touch(path, pins, fits=lambda a, b: True):
        for i, a in enumerate(pins):
            for b in pins[i + 1:] if len(pins) <= 4 else pins[i + 1:i + 2]:
                x, y = sorted((path + "." + a, path + "." + b))
                if net_of[x]["name"] != net_of[y]["name"] and fits(a, b) and not any(n == x + " to " + y for n, _ in names):
                    add("two wires that touch", path, joined(net_of[x]["name"], net_of[y]["name"]), x + " to " + y, True)
    for p in parts:
        d = defs.get(p["type"])
        path = p["path"]
        if d is None:
            print("  no definition:", p["type"]); continue
        for what, value in d["stuck"]:
            add("as its package says", path, ("stuck", path, what, value), f"{path} {what} at {value}", False)
        if path in outside:
            plugs = lambda w: {x.rsplit(".", 1)[0] for x in net_of[path + "." + w]["pins"] if classes.get(x.rsplit(".", 1)[0]) in ("connector", "cable")}
            ends = [w for w in outside[path] if around(net_of[path + "." + w]) - {"harness", "test-point", None}]
            for w in ends:
                if not plugs(w):
                    add("wire open", path, ("open", path, w), path + "." + w + " open", True)
            wires_touch(path, ends, lambda a, b: not plugs(a) & plugs(b))
        if d["class"] in ("harness", "test-point"):
            continue
        wired = [pin for pin in d["pins"] if path + "." + pin in net_of]
        net = lambda pin: net_of[path + "." + pin]["name"]
        simple = len(d["elements"]) >= 1 and not d["class"] in ("mcu", "sensor", "display", "logic", "regulator", "module") and len(wired) <= 3
        for k, n in d["elements"]:
            for mode in MODES[k]:
                ends = sorted({net(w) for w in wired})
                # Equal: two capacitors between the same nets are one short circuit.
                key = joined(*ends) if mode == "short" and len(ends) == 2 else (mode, path, n)
                wire = (k, mode) in (("inductor", "open"), ("capacitor", "short"), ("inductor", "short"), ("diode", "short"))
                if WORDS.get(mode) == "through":
                    wire = 1 if k == "ldo" else 2
                of = path if len(d["elements"]) == 1 else path + "." + n
                add("part: " + k + " " + mode, path, key, of + " " + WORDS.get(mode, mode), wire)
            if k in ("nmos", "pmos", "npn", "pnp"):
                gate = next((w for w in wired if w in ("G", "B", "GATE", "BASE") or w.startswith("G")), "G")
                listens("part: gate or base open", path, gate, path + "." + gate + " open")
        if d["class"] == "connector" or d["class"] == "cable":
            for w in wired:
                add("contact open", path, ("open", path, w), path + "." + w + " open", True)
            add("plug pulled out", path, ("unplugged", path), path + " unplugged", False)
        elif len(wired) > 3 or not d["elements"]:
            for w in wired:
                kind = d["pins"][w][1]
                if len(net_of[path + "." + w]["pins"]) > 1:
                    name = path + "." + w + " open"
                    if (w in hears) if d["class"] == "mcu" else kind in ("input", "bidir", "analog"):
                        listens("pin of a chip open, listens", path, w, name)
                    else:
                        add("pin of a chip open", path, ("open", path, w), name, 1)
                if kind not in SUPPLIES and net(w) != ground:
                    add("pin of a chip to ground", path, joined(net(w), ground), path + "." + w + " to " + ground, False)
                    vcc = [net(x) for x in wired if d["pins"][x][1] == "power-in"]
                    if vcc and net(w) != vcc[0]:
                        add("pin of a chip to its supply", path, joined(net(w), vcc[0]), path + "." + w + " to " + vcc[0], True)
        # Of two pads with an element between them that is the element's `short`.
        for a, b in sorted(beside(d)) if len(d["pins"]) > 2 or not d["elements"] else []:
            na, nb = net_of.get(path + "." + a), net_of.get(path + "." + b)
            if na is None or nb is None or na["name"] == nb["name"]:
                continue
            add("two pins beside each other joined", path, joined(na["name"], nb["name"]), path + "." + a + " to " + path + "." + b, True)
        if d["class"] in ("connector", "cable"):
            for thing, pins in outside.items():
                there = {net_of[thing + "." + x]["name"] for x in pins}
                wires_touch(path, [w for w in wired if net(w) in there])
        if d["class"] == "mcu":
            for what, word in (("frozen", "stands-still"), ("hangs", "hangs"), ("restarts for ever", "restarts"), ("clock half as fast", "slow"), ("clock twice as fast", "fast")):
                add("controller " + what, path, (what, path), path + " " + word, False)
        if d["class"] in ("sensor",) or re.search(r"monitor|imu|encoder|load-cell", d["file"]):
            for what, word in (("keeps its last value", "keeps"), ("silent", "silent"), ("wrong by a plausible amount, up", "high"), ("wrong by a plausible amount, down", "low")):
                add("sensor " + what.split(",")[0], path, (what, path), path + " " + word, False)
    count.names = names
    count.places = sum(switch.values())
    return rows, effect, per_part

if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if a != "--list"]
    netfile, dirs = args[0], args[1:]
    files = []
    for x in dirs:
        for r, _, fs in os.walk(x):
            if os.sep + "test" + os.sep in r + os.sep:
                continue
            files += [os.path.join(r, f) for f in fs if f.endswith(".nhl")]
    defs = parts_of(files)
    j = json.load(open(netfile))
    n = j["result"]["netlist"] if "result" in j else j
    rows, effect, per_part = count(defs, n["parts"], n["nets"], n["functions"], [])
    real = [p for p in n["parts"] if p["type"] in defs and defs[p["type"]]["class"] not in ("harness", "test-point")]
    if "--list" in sys.argv:
        for name, same in count.names:
            print(name + (" = " + same if same else ""))
        sys.exit()
    print(netfile.split("/")[-1], "real parts", len(real), "nets", len(n["nets"]))
    for k, v in sorted(rows.items()):
        print("  %5d  %s" % (v, k))
    print("  %5d  in all, %d different circuits" % (sum(rows.values()), len(effect)))
    print("         %d switches in the circuit play them, the rest are values, levels and touches that a running simulation takes" % count.places)
