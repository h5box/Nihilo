"""Four rectifiers in a case, PLUS MINUS AC1 AC2."""

from case import case_name
from diode import fit
from package import Part, call, derived_watts, stacked, words
from sheet import Missing, Product, number, plain, si

GROUP = "diode"
TITLE = "Bridge of four rectifiers"
NEAR = 0.08


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = [name for name, kind, _ in pins if kind != "no-connect"]
    if sorted(names) != ["AC1", "AC2", "MINUS", "PLUS"]:
        raise Missing("a model for a bridge with the pins " + " ".join(names))
    volts, amps = p.limit("volts")[1], p.limit("amps")[1]
    if not volts or not amps:
        raise Missing("limits volts and amps")
    part = Part(p, "diode", "%s, four diodes, %s, %s, %s" % (p.number, words(volts), words(amps), case_name(p)))
    part.uses = ["passive"]
    part.params = [("volts", "voltage at-least")]
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    start, n, rs = fit(p, part, number(amps))
    cj = p.value("capacitance") or 0.0
    part.estimate("It breaks down at 1.2 times the rated voltage, an estimate.")
    if not cj:
        part.notes.append("Left out: its capacitance, which the document does not tell.")
    slow = p.value("recovery")
    part.notes.append("Left out: that it conducts backwards for up to %s after it has carried current." % words(si(slow, "s")) if slow else
                      "How long it conducts backwards after it has carried current the document does not say: for the mains, not for a converter.")
    values = [("is", plain(start, 3) + "A"), ("n", plain(n, 4)), ("rs", si(rs, "ohm")), ("cj", si(cj, "F")), ("bv", si(1.2 * number(volts), "V", 4)), ("rbv", "1ohm")]
    text = " ".join("%s %s" % (name, part.atom(name, value)) for name, value in values if value != "0F")
    part.model = ["diode %s %s %s %s" % (name, a, k, text) for name, a, k in (("up1", "AC1", "PLUS"), ("up2", "AC2", "PLUS"), ("down1", "MINUS", "AC1"), ("down2", "MINUS", "AC2"))]
    part.notes.append("Two of its diodes are always in the way, and their heat is judged together.")
    part.rate_as_read("volts", "amps", "theta-ja", "esd-hbm", "junction")
    if "junction" not in part.ratings:
        raise Missing("limits junction")
    part.rate("ambient", part.atoms["junction"], None)
    peak, time = p.limit("peak-amps"), p.text("surge_time")
    if peak[1]:
        part.rate("peak-amps", peak[1], peak[2])
        if time and 1e-3 <= number(time) <= 0.02:
            part.ratings["surge"] = part.atom("surge", time)
    if "theta-ja" in part.ratings:
        derived_watts(part)
    else:
        part.rate_as_read("watts")
        if "watts" not in part.ratings:
            raise Missing("limits theta-ja or watts")
    where = (p.lines("amps_temperature") or [None])[0]
    if where:
        part.notes.append("The rated current holds up to %s C at its %s." % (plain(number(where.typical or where.most)), where.condition.get("where", "case")))
    part.draw([line[0] for line in part.table])
    part.told = dict(lines=p.lines("forward"), volts=number(volts), amps=number(amps), idle=[name for name, kind, _ in pins if kind == "no-connect"])
    return part


def bench(names):
    """The currents of the table, whichever way round the supply comes, which hangs in the air: the bridge decides which of its ends is ground."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            n = "%d%d" % (g + 1, i + 1)
            device += ["net ONE%s" % n, "net TWO%s" % n, "net OUT%s 10V" % n, "b%s: %s" % (n, call(name, group, part)), "b%s.AC1 -- ONE%s" % (n, n), "b%s.AC2 -- TWO%s" % (n, n), "b%s.PLUS -- OUT%s" % (n, n), "b%s.MINUS -- GND" % n,
                       "ONE%s -- ra%s: Res(1M) -- GND" % (n, n), "TWO%s -- rb%s: Res(1M) -- GND" % (n, n), "OUT%s -- rc%s: Res(100k) -- GND" % (n, n)]
            harness += ["s%s: BenchSource(0.05ohm)" % n, "s%s.P -- ONE%s" % (n, n), "s%s.N -- TWO%s" % (n, n), "l%s: BenchLoad" % n, "l%s.P -- OUT%s" % (n, n), "l%s.N -- GND" % n]
            now = 0.0
            for volts in ("12V", "-12V"):
                steps.append("at %sms set s%s.volts %s over 200us" % (plain(now), n, volts))
                now += 1
                for line in sorted((one for one in part.told["lines"] if one.condition.get("if", "-") != "-"), key=lambda one: number(one.condition["if"]))[:3]:
                    flow = number(line.condition["if"])
                    typical = number(line.typical) if line.typical else None
                    top = number(line.most) * 1.005 if line.most else typical * (1 + NEAR)
                    low = number(line.least) if line.least else typical * (1 - NEAR) if typical else 0.4 * top
                    given = 12 - 0.05 * flow
                    steps += ["at %sms set l%s.amps %s" % (plain(now), n, si(flow, "A", 4)), "expect volts OUT%s %s..%s from %sms to %sms" % (n, si(given - 2 * top, "V", 5), si(given - 2 * low, "V", 5), plain(now + 0.5), plain(now + 1))]
                    now += 1
                steps.append("at %sms set l%s.amps 0A" % (plain(now), n))
                now += 0.1
    text = "// The currents of the table whichever way round the supply comes, with the voltages that it allows for two diodes.\n"
    text += "use passive\nuse world/bench-source\nuse world/bench-load\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario drops for 1000ms {\n" + "".join("    %s\n" % line for line in steps) + "}\n"
    return {"main.nhl": text, "wrong/too-much-voltage.nhl": too_much(names[0][0], names[0][1])}


def too_much(name, group):
    nets, device, harness, sets = stacked(1.1 * group[0].told["volts"])
    return """// S003
// A tenth more than it blocks.
use passive
use %s
use world/bench-supply

device Wrong {
%s    net LOW
    net HIGH
    net GND ground
    b: %s
    b.AC1 -- %s
    b.AC2 -- GND
    b.PLUS -- HIGH -- r: Res(1M) -- LOW
    b.MINUS -- LOW
    harness {
%s    }
    board { test-points none }
}

scenario blocks for 10ms {
%s}
""" % (group[0].path, device, call(name, group, group[0]), nets[-1], harness, sets)
