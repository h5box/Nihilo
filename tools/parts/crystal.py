"""Crystals. The simulated one does not swing: what a chip needs to know of it is its frequency and its load."""

from case import case_name
from package import Part, call, words
from sheet import Missing, Product, number, plain, si

GROUP = "crystal"
TITLE = "Crystal"
# The capacitors that `passive` has, and what pins and tracks add between the ends, as C061 counts.
STOCK = (10e-12, 12e-12, 15e-12, 18e-12, 20e-12, 22e-12, 33e-12, 47e-12)
STRAY = 4.5e-12
# What the simulation has at every net for its tracks.
TRACKS = 4e-12


def off(p, item):
    """How far it may be off, in ppm; some documents have it in percent."""
    for line in p.lines(item)[:1]:
        cell = line.most or line.typical
        return number(cell) * (1e6 if cell.endswith("%") else 1) if cell else None
    return None


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    inside, grounds = p.value("capacitors"), [name for name, kind, _ in pins if kind == "ground"]
    if inside and not grounds:
        raise Missing("pins.csv: the ground of the capacitors inside")
    ends = [name for name, kind, _ in pins if kind == "passive"]
    if len(ends) != 2:
        raise Missing("pins.csv: two ends that are `passive`")
    if not p.of("lands") and len([pad for _, _, pads in pins for pad in pads]) == 4 and (p.size("body_across") or 0) > (p.size("body_along") or 0):
        # Two rows across the long side would have pad 2 below pad 1, where the drawing has pad 4.
        raise Missing("lands.csv: four pads in the corners, and the sizes do not tell which of them is beside pad 1")
    hertz, load = p.need("frequency"), p.value("load")
    slow = hertz < 100e3
    part = Part(p, "crystal", "%s, %s%s, %s" % (p.number, words(si(hertz, "Hz", 6)), ", " + words(si(load, "F")) if load else "", case_name(p)))
    part.uses = ["passive"]
    part.params = [("hertz", "frequency"), ("load", "capacitance")]
    part.always = ["hertz"]
    part.color = "#c8c8cc"
    part.atom("hertz", si(hertz, "Hz", 6))
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    if not any(kind == "ground" for _, kind, _ in pins):
        part.through = " ".join(ends)
    if load:
        part.needs.append("need load %s %s %s" % (*ends, part.atom("load", si(load, "F"))))
    elif not inside:
        part.notes.append("Its document does not say the load of this number, so nobody looks whether the capacitors beside it fit.")
    shunt = p.value("shunt", ("typical", "most", "least"))
    if not shunt:
        shunt = 1e-12 if slow else 3e-12
        part.estimate("Its shunt capacitance is an estimate, %s." % words(si(shunt, "F")))
    part.model.append("capacitor c0 %s %s farads %s" % (*ends, part.atom("shunt", si(shunt, "F"))))
    if inside:
        for end in ends:
            part.model.append("capacitor at_%s %s %s farads %s" % (end.lower(), end, grounds[0], part.atom("inside", si(inside, "F"))))
        part.notes.append("The capacitors from both ends to ground, %s each, are inside: the board needs none." % words(si(inside, "F")))
    esr, drive = p.value("esr", ("most", "typical")), p.value("drive", ("most", "typical"))
    told = ["it has %s" % words(si(esr, "ohm")) if esr else "", "bears %s" % words(si(drive, "W")) if drive else ""]
    part.notes.append("It does not swing here, but is the capacitance between its ends. Whether a chip starts it depends on its resistance%s." % (": " + " and ".join(one for one in told if one) if any(told) else ", which its document does not tell"))
    away = [(off(p, "tolerance"), "at 25 C"), (off(p, "stability"), "more over its range of temperature"), (off(p, "aging"), "more in the first year")]
    if any(one for one, _ in away):
        part.notes.append("It may be off by %s." % ", ".join("%s ppm %s" % (plain(one), when) for one, when in away if one))
    bend = p.value("parabola")
    if slow and bend:
        part.notes.append("Away from %s C it is slower by %s ppm for each degree squared." % (plain(p.value("turnover") or 25), plain(abs(bend))))
    part.rate_as_read("ambient")
    part.draw([line[0] for line in part.table])
    part.told = dict(ends=ends, load=load, inside=inside, shunt=shunt, grounds=[name for name, kind, _ in pins if kind == "ground"], idle=[name for name, kind, _ in pins if kind == "no-connect"])
    return part


def bench(names):
    """With the capacitors that its load asks for; no direct current passes, and of a step what the capacitances divide."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            a, b = t["ends"]
            size = t["inside"] or min(STOCK, key=lambda one: abs(one / 2 + STRAY - (t["load"] or 12e-12)))
            device += ["net A%s" % n, "net B%s" % n, "y%s: %s" % (n, call(name, group, part)), "y%s.%s -- A%s" % (n, a, n), "y%s.%s -- B%s" % (n, b, n)] + ["y%s.%s -- GND" % (n, one) for one in t["grounds"]]
            if not t["inside"]:
                device += ["A%s -- ca%s: Cap(%s) -- GND" % (n, n, si(size, "F")), "B%s -- cb%s: Cap(%s) -- GND" % (n, n, si(size, "F"))]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- A%s" % (n, n), "s%s.N -- GND" % n]
            volts = 3 * t["shunt"] / (t["shunt"] + size + TRACKS)
            steps += ["set s%s.volts 0V" % n, "at 1ms set s%s.volts 3V over 1us" % n, "expect volts B%s %s..%s from 1.1ms to 1.2ms" % (n, si(0.8 * volts, "V"), si(1.2 * volts, "V"))]
    text = "// With the capacitors that its load asks for. No direct current passes: of 3 V only what the capacitances divide gets through.\n"
    text += "use passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario blocks for 2ms {\n" + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    name, group = names[0]
    t = group[0].told
    if t["load"] and 47e-12 / 2 + 2e-12 > 1.1 * t["load"]:
        a, b = t["ends"]
        files["wrong/too-much-load.nhl"] = "// C061\n// Far more capacitance than it swings with at its frequency.\nuse passive\nuse %s\n\ndevice Wrong {\n    net GND ground\n    net A\n    net B\n    y: %s\n    y.%s -- A\n    y.%s -- B\n%s" % (
            group[0].path, call(name, group, group[0]), a, b, "".join("    y.%s -- GND\n" % one for one in t["grounds"])) + "    A -- ca: Cap(47pF) -- GND\n    B -- cb: Cap(47pF) -- GND\n    board { test-points none }\n}\n"
    return files
