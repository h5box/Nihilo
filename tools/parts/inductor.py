"""Inductors with one winding: inductance, resistance and the two currents that it bears."""

from case import case_name
from package import Part, call, words
from sheet import Missing, Product, number, plain, si

GROUP = "inductor"
TITLE = "Inductor"
# The simulation follows the current of a coil more closely than this.
NEAR = 0.05


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    ends = [name for name, kind, _ in pins if kind != "no-connect"]
    if len(ends) != 2:
        raise Missing("a model for a coil with %d ends" % len(ends))
    henries, ohms = p.need("inductance"), p.lines("resistance")
    if not ohms:
        raise Missing("resistance")
    ohms = ohms[0]
    amps = p.limit("amps")
    if not amps[1]:
        raise Missing("limits amps")
    warm, peak = amps[1], p.limit("peak-amps")
    if peak[1] and number(peak[1]) < number(warm):
        amps = peak
    part = Part(p, "inductor", "%s, %s, %s, %s" % (p.number, words(si(henries, "H")), words(amps[1]), case_name(p)))
    # What a designer asks for: so much inductance, and at least so much current.
    part.params = [("value", "inductance"), ("amps", "current at-least 1mA")]
    part.color = "#303034"
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    part.through = " ".join(ends)
    worst = ohms.most or ohms.typical or ohms.least
    part.model.append("inductor l %s %s henries %s dcr %s" % (*ends, part.atom("value", si(henries, "H")), part.atom("dcr", worst)))
    part.notes.append("Its resistance is the highest that the document has, at 25 C." if ohms.most else "Its resistance is the typical one, at 25 C.")
    part.rate("amps", amps[1], amps[2])
    if amps is peak:
        part.notes.append("The document allows %s for its warmth; before that it saturates, and `amps` is no more than `peak-amps`." % words(warm))
    part.rate_as_read("peak-amps", "volts", "ambient")
    drop = p.text("saturation_drop")
    if "peak-amps" in part.ratings:
        part.notes.append("The simulated coil keeps its inductance whatever flows; the real one has lost %s at `peak-amps`, which is therefore judged as a limit."
                          % (words(drop) if drop else "a part of it"))
    else:
        part.notes.append("The document does not say at which current it saturates.")
    part.draw([line[0] for line in part.table])
    part.told = dict(ends=ends, henries=henries, ohms=ohms, worst=number(worst), amps=number(amps[1]), idle=[n for n, k, _ in pins if k == "no-connect"])
    return part


def bench(names):
    """The voltage that it loses at its rated current, and how its current grows behind a resistor."""
    device, harness, sets, loses, grows = [], [], [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            a, b = t["ends"]
            device += ["net IN%s 2V" % n, "net OUT%s 2V" % n, "l%s: %s" % (n, call(name, group, part)), "l%s.%s -- IN%s" % (n, a, n), "l%s.%s -- OUT%s" % (n, b, n)]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- IN%s" % (n, n), "s%s.N -- GND" % n, "a%s: BenchLoad" % n, "a%s.P -- OUT%s" % (n, n), "a%s.N -- GND" % n]
            volts, flow = 2.0, min(t["amps"], 100)
            most = t["worst"] * 1.005
            low = number(t["ohms"].typical) * 0.95 if t["ohms"].typical else 0.5 * t["worst"]
            sets.append("set s%s.volts %s" % (n, si(volts, "V")))
            grows.append("set s%s.volts 0V" % n)
            loses += ["at 5ms set a%s.amps %s" % (n, si(flow, "A", 4))]
            # The supply has 50 mohm.
            left = volts - 0.05 * flow
            loses.append("expect volts OUT%s %s..%s from 9ms" % (n, si(left - most * flow - 0.0001, "V", 6), si(left - low * flow + 0.0001, "V", 6)))
            # Into the short of the load, 0.1 ohm: after one time constant 63 % of the current flows.
            ohms = 0.15 + t["worst"]
            if t["henries"] is None:
                grows.pop()
                continue
            tau, full = t["henries"] / ohms, flow / 2
            grows += ["set a%s.shorted 1" % n, "at 1ms set s%s.volts %s" % (n, si(full * ohms, "V", 5))]
            grows.append("expect current l%s %s..%s from %sus to %sus" % (n, si(full * (0.632 - NEAR), "A", 4), si(full * (0.632 + NEAR), "A", 4),
                                                                           plain(1000 + tau * 1e6 * 0.95, 9), plain(1000 + tau * 1e6 * 1.05, 9)))
    text = "// What it loses at its rated current%s.\n" % (", and how fast the current grows into a short: 63 % after L / R" if any("expect" in line for line in grows) else "")
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario loses for 12ms {\n" + "".join("    %s\n" % line for line in sets + loses)
    text += "}\n"
    if any("expect" in line for line in grows):
        text += "\nscenario grows for 2ms {\n" + "".join("    %s\n" % line for line in grows) + "}\n"
    return {"main.nhl": text, "wrong/too-much-current.nhl": too_much(names[0][0], names[0][1])}


def too_much(name, group):
    part, t = group[0], group[0].told
    return """// S003
// A fifth more than it bears for long.
use passive
use %s
use world/bench-supply
use world/bench-load

device Wrong {
    net IN 5V
    net OUT 5V
    net GND ground
    l: %s
    l.%s -- IN
    l.%s -- OUT
    harness {
        s: BenchSupply
        s.P -- IN
        s.N -- GND
        a: BenchLoad
        a.P -- OUT
        a.N -- GND
    }
    board { test-points none }
}

scenario carries for 1200ms {
    set s.volts 5V
    at 5ms set a.amps %s
}
""" % (part.path, call(name, group, part), *t["ends"], si(1.2 * t["amps"], "A", 4))
