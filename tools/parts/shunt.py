"""Resistors for measuring a current, with two contacts or with four."""

import math
from case import case_name
from package import Part, call, words
from sheet import Missing, Product, number, plain, si

GROUP = "resistor"
TITLE = "Shunt"
WHERE = {"ambient": "around it", "terminal": "at its terminals", "case": "at its case"}
CONTACT = 1e-3  # ohm, to a contact that measures, an estimate


def spread(p, item):
    """The larger end of a tolerance as a share, however it is written."""
    line = (p.lines(item) or [None])[0]
    found = [abs(number(end)) for end in (line.least, line.typical, line.most) if end] if line else []
    return max(found) if found else None


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = [name for name, kind, _ in pins if kind != "no-connect"]
    four = sorted(names) == ["I1", "I2", "S1", "S2"]
    if not four and sorted(names) != ["A", "B"]:
        raise Missing("a model for these names of pins: it knows A and B, or I1, I2, S1 and S2")
    ends = ["I1", "I2"] if four else ["A", "B"]
    ohms, share = p.need("resistance"), spread(p, "tolerance")
    watts = p.limit("watts")[1]
    if ohms <= 0:
        raise Missing("a use for a bridge of no resistance")
    if not watts:
        raise Missing("limits watts")
    if share is None:
        raise Missing("tolerance")
    percent = plain(100 * share) + "%"
    part = Part(p, "resistor", "%s, %s, %s, %s, %s" % (p.number, words(si(ohms, "ohm")), percent.replace("%", " %"), words(watts), case_name(p)))
    part.params = [("value", "resistance"), ("bears", "power at-least 1mW"), ("tolerance", "ratio")]
    part.color = "#1c1c20"
    part.atom("tolerance", percent)
    part.atom("bears", watts)
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    if not four:
        part.through = " ".join(ends)
    part.model.append("resistor r %s %s ohms %s" % (*ends, part.atom("value", si(ohms, "ohm"))))
    if four:
        part.model += ["resistor s1 I1 S1 ohms %s" % si(CONTACT, "ohm"), "resistor s2 I2 S2 ohms %s" % si(CONTACT, "ohm")]
        part.estimate("The way to the contacts that measure, 1 mohm, is an estimate: they are for a voltage and carry no current.")
    drift = spread(p, "drift")
    part.notes.append("Left out: that a piece is off by up to %s at 25 C%s." % (percent.replace("%", " %"), ", and by up to %s ppm more for each degree, one way or the other" % plain(drift) if drift else ""))
    holds, end, where = p.value("rated_temperature"), p.value("derating_end"), p.text("rated_where")
    if holds is not None:
        part.notes.append("`watts` holds up to %s C %s%s." % (plain(holds), WHERE.get(where, "of a place that the document does not name"), "; from there it falls to nothing at %s C" % plain(end) if end else ""))
    over, lasts = p.value("overload_watts"), p.value("overload_time")
    if over and lasts:
        part.notes.append("It bears %s for %s." % (words(si(over, "W")), words(si(lasts, "s"))))
    # The language takes the numbers of `watts` and of `bears` from one column.
    part.rate("watts", watts, p.limit("watts")[2])
    part.rate_as_read("amps", "ambient")
    part.draw([line[0] for line in part.table])
    part.told = dict(ends=ends, four=four, ohms=ohms, watts=number(watts), amps=number(p.limit("amps")[1]) if p.limit("amps")[1] else None, idle=[n for n, k, _ in pins if k == "no-connect"])
    return part


def flow(t):
    """The current of the bench: half of what its power allows, no more than a supply of the bench bears."""
    return min(math.sqrt(0.5 * t["watts"] / t["ohms"]), 20.0, 0.9 * (t["amps"] or 1e9))


def bench(names):
    """The voltage across it, between the contacts that measure if it has them."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            amps = float("%.3g" % flow(t))
            drop = amps * t["ohms"]
            device += ["net IN%s 12V" % n, "net HIGH%s %s" % (n, si(drop, "V", 4)), "r%s: %s" % (n, call(name, group, part)), "r%s.%s -- HIGH%s" % (n, t["ends"][0], n), "r%s.%s -- GND" % (n, t["ends"][1])]
            seen, low = "HIGH" + n, "GND"
            if t["four"]:
                device += ["net SH%s" % n, "net SL%s" % n, "r%s.S1 -- SH%s" % (n, n), "r%s.S2 -- SL%s" % (n, n), "SH%s -- m%s: Res(10k) -- SL%s" % (n, n, n)]
                seen, low = "SH" + n, "SL" + n
            harness += ["s%s: BenchSupply" % n, "s%s.P -- IN%s" % (n, n), "s%s.N -- GND" % n, "a%s: BenchLoad" % n, "a%s.P -- IN%s" % (n, n), "a%s.N -- HIGH%s" % (n, n)]
            steps += ["set s%s.volts 12V" % n, "at 1ms set a%s.amps %s" % (n, si(amps, "A")),
                      "expect volts %s %s..%s from 5ms" % (seen, si(0.99 * drop, "V", 4), si(1.01 * drop, "V", 4)), "expect volts %s -1uV..1uV from 5ms" % low] if t["four"] else [
                      "set s%s.volts 12V" % n, "at 1ms set a%s.amps %s" % (n, si(amps, "A")), "expect volts %s %s..%s from 5ms" % (seen, si(0.99 * drop, "V", 4), si(1.01 * drop, "V", 4))]
    text = "// The voltage that half of its power makes, by Ohm's law.\n" + frame(names, device, harness) + "\nscenario measures for 10ms {\n" + "".join("    %s\n" % line for line in steps) + "}\n"
    return {"main.nhl": text, "wrong/too-hot.nhl": too_hot(names[0][0], names[0][1])}


def frame(names, device, harness, called="Test"):
    return "use passive\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\ndevice %s {\n    net GND ground\n" % (names[0][1][0].path, called) + "".join("    %s\n" % line for line in device) + (
        "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n")


def too_hot(name, group):
    # Of several the one that needs the least current for it.
    part = max(group, key=lambda one: one.told["ohms"] / one.told["watts"])
    t = part.told
    amps = math.sqrt(1.1 * t["watts"] / t["ohms"])
    each = max(1, math.ceil(amps / 90))
    # What the net is written down for it bears, with less to spare than `check` likes; what comes is less than a fifth more, so nobody asks after it.
    device = ["net IN 12V", "net HIGH %s" % si(math.sqrt(0.78 * t["watts"] * t["ohms"]), "V", 3), "r: " + call(name, group, part), "r.%s -- HIGH" % t["ends"][0], "r.%s -- GND" % t["ends"][1]]
    if t["four"]:
        device += ["net SH", "net SL", "r.S1 -- SH", "r.S2 -- SL", "SH -- m: Res(10k) -- SL"]
    harness = []
    for i in range(each):
        harness += ["s%d: BenchSupply" % i, "s%d.P -- IN" % i, "s%d.N -- GND" % i, "a%d: BenchLoad" % i, "a%d.P -- IN" % i, "a%d.N -- HIGH" % i]
    steps = "".join("    set s%d.volts 12V\n    at 1ms set a%d.amps %s\n" % (i, i, si(amps / each, "A", 4)) for i in range(each))
    told = "// S003 C022\n// A tenth more power than it bears.\n"
    return told + frame([(name, group)], device, harness, "Wrong") + "\nscenario heats for 1100ms {\n" + steps + "}\n"
