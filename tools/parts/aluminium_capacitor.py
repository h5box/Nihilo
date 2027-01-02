"""Aluminium capacitors with a wet electrolyte, a polymer or both, on the board or on wires."""

import math
from case import case_name
from package import Part, call, words
from sheet import Missing, Product, ends, number, plain, si, split
from shunt import spread

GROUP = "capacitor"
TITLE = "Aluminium capacitor"
KINDS = {"electrolyte": "aluminium electrolytic", "polymer": "polymer aluminium", "hybrid": "hybrid aluminium"}


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    if sorted(name for name, kind, _ in pins if kind != "no-connect") != ["MINUS", "PLUS"]:
        raise Missing("a model for these names of pins: it knows PLUS and MINUS")
    kind = p.text("kind")
    if kind not in KINDS:
        raise Missing("kind")
    farads, share, volts = p.need("capacitance"), spread(p, "tolerance"), p.limit("volts")[1]
    if share is None:
        raise Missing("tolerance")
    if not volts:
        raise Missing("limits volts")
    esr = (p.lines("esr") or [None])[0]
    loss = p.value("loss", ("most", "typical"))
    notes = []
    if esr:
        ohms = number(esr.most or esr.typical or esr.least)
        at = esr.condition.get("f", "-")
        cold = "; in the cold it is several times that" if kind != "polymer" else ""
        notes.append("Its series resistance is that%s at 20 C%s%s." % (
            " at " + words(at) if at != "-" else "", cold, ", %s at %s" % (words(p.text("esr_cold", "most") or p.text("esr_cold")), words(p.lines("esr_cold")[0].condition.get("t", "its lowest temperature"))) if p.lines("esr_cold") else ""))
    elif loss:
        at = p.lines("loss")[0].condition.get("f", "-")
        if at == "-":
            raise Missing("loss with its f")
        ohms = loss / (2 * math.pi * number(at) * farads)
        notes.append("The document has no series resistance. This is what its dissipation factor makes at %s: at higher frequencies it is less%s." % (words(at), ", in the cold several times as much" if kind != "polymer" else ""))
    else:
        raise Missing("esr, or loss")
    ripple = (p.lines("ripple") or p.lines("ripple_low") or [None])[0]
    if not ripple:
        raise Missing("ripple")
    amps = ripple.typical or ripple.most or ripple.least
    part = Part(p, "capacitor", "%s, %s, %s, %s, %s, %s" % (p.number, KINDS[kind], words(si(farads, "F")), words(volts), words(si(ohms, "ohm")), case_name(p)))
    part.params = [("value", "capacitance"), ("volts", "voltage at-least 1V"), ("tolerance", "ratio"), ("esr", "resistance")]
    part.color = "#c8ccd0"
    part.atom("tolerance", plain(100 * share) + "%")
    for name, sort, pads in pins:
        part.pin(name, sort, pads)
    part.through = "PLUS MINUS"
    part.needs.append("need polarity PLUS MINUS")
    part.model.append("capacitor c PLUS MINUS farads %s esr %s" % (part.atom("value", si(farads, "F")), part.atom("esr", si(ohms, "ohm"))))
    place, hot = (ripple.condition.get(what, "-") for what in ("f", "t"))
    notes.append("`amps` is the ripple current%s%s%s." % (" at " + words(place) if place != "-" else "", " and " + words(hot) if hot != "-" else "", "" if p.lines("ripple") else ", the only one that the document has"))
    factors = sorted((ends(line.condition["f"])[0], number(line.typical or line.least or line.most)) for line in p.lines("ripple_factor") if line.condition.get("f", "-") != "-")
    if factors and factors[0][1] < 1:
        notes.append("At %s it may be only %s times that." % (words(si(factors[0][0], "Hz")), plain(factors[0][1])))
    hours = split(p.text("life") or p.text("life", "least") or "")
    if hours:
        # Its own column, for numbers of one series live differently long.
        part.params.append(("hours", "number"))
        part.always.append("hours")
        part.atom("hours", hours[0])
        notes.append("`hours` is how long it lasts%s with that ripple." % (" at " + words(p.lines("life")[0].condition["t"]) if p.lines("life")[0].condition.get("t", "-") != "-" else ""))
    if p.text("vent") == "yes":
        notes.append("It has a vent that needs room above it.")
    if any(line.cells != [None] * 3 for line in p.lines("surge")):
        notes.append("For a moment it bears more than `volts`, which nobody counts on here.")
    notes.append("Left out: that a piece is off by up to %s %%, its leakage, and that it dries out." % plain(100 * share))
    part.notes += notes
    part.rate("volts", volts, p.limit("volts")[2])
    part.rate("amps", amps, ripple.page)
    part.rate_as_read("ambient")
    if p.size("leads_down"):
        part.leads = min(p.size("leads_down"), 3.5)
    part.draw([line[0] for line in part.table])
    part.told = dict(farads=farads, ohms=ohms, volts=number(volts), idle=[n for n, k, _ in pins if k == "no-connect"])
    return part


def bench(names):
    """A constant current: the step that its series resistance makes at once, and the slope that its capacitance makes."""
    device, harness, steps, short, last = [], [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            top = min(0.4 * t["volts"], 20.0)
            # A fifth of its charge in 10 ms, and no more than an electronic load bears.
            amps = float("%.3g" % min(max(0.2 * top * t["farads"] / 0.01, 1e-3), 20))
            low = 0.2 * top * t["farads"] / amps
            device += ["net V%s %s" % (n, si(top, "V")), "V%s -- c%s: %s -- GND" % (n, n, call(name, group, part))]
            harness += ["s%s: Source" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "a%s: BenchLoad" % n, "a%s.P -- V%s" % (n, n), "a%s.N -- GND" % n]
            fall = lambda after: top - amps * t["ohms"] - amps * after / t["farads"]
            span = lambda v: "%s..%s" % (si(v - 0.006 * top, "V", 4), si(v + 0.006 * top, "V", 4))
            begin, half, end = 0.05, 0.05 + low / 2, 0.05 + low
            ms = lambda s: plain(s * 1e3, 8) + "ms"
            steps += ["set s%s.volts %s" % (n, si(top, "V")), "at 50ms set s%s.plugged 0" % n, "at 50ms set a%s.amps %s" % (n, si(amps, "A")),
                      "expect volts V%s %s from 40ms to 50ms" % (n, span(top)), "expect volts V%s %s from %s to %s" % (n, span(fall(low / 2)), ms(half - 1e-5), ms(half)),
                      "expect volts V%s %s from %s to %s" % (n, span(fall(low)), ms(end - 1e-5), ms(end)), "at %s set a%s.amps 0A" % (ms(end), n),
                      "expect volts V%s %s from %s to %s" % (n, span(fall(low) + amps * t["ohms"]), ms(end + 1e-4), ms(end + 2e-4))]
            last = max(last, end + 1e-3)
            # A pulse so short that nearly all of it falls at the resistance.
            hard = float("%.3g" % min(0.05 * top / t["ohms"], 20))
            falls = lambda after: hard * t["ohms"] + hard * after / t["farads"]
            short += ["set s%s.volts %s" % (n, si(top, "V")), "at 50ms set s%s.plugged 0" % n, "at 50.1ms set a%s.amps %s" % (n, si(hard, "A")), "at 50.12ms set a%s.amps 0A" % n,
                      "expect volts V%s %s..%s from 50.11ms to 50.12ms" % (n, si(top - 1.05 * falls(20e-6) - 5e-4 * top, "V", 5), si(top - 0.95 * falls(10e-6) + 5e-4 * top, "V", 5))]
    text = "// Cut off from the supply it feeds a load: what falls at its resistance is there at once, the rest goes with the charge.\n" + frame(names, device, harness)
    text += "\nscenario discharges for %sms {\n" % plain(last * 1e3, 6) + "".join("    %s\n" % line for line in steps) + "}\n"
    text += "\nscenario resists for 51ms {\n" + "".join("    %s\n" % line for line in short) + "}\n"
    name, group = names[0]
    files = {"main.nhl": text}
    part = max(group, key=lambda one: -one.told["volts"])
    volts = part.told["volts"]
    high = si(1.1 * volts, "V", 4)
    made = call(name, group, part)
    if len({one.told["volts"] for one in group}) > 1:
        # Without it the language looks for one that bears the net.
        made = made[:-1] + ", volts: %s)" % si(volts, "V")
    files["wrong/too-much.nhl"] = "// C023\n// A tenth more voltage than it bears.\n" + frame(names, ["net TOP %s" % high, "TOP -- c: %s -- GND" % made], ["s: BenchSupply", "s.P -- TOP", "s.N -- GND"], "Wrong")
    files["wrong/turned.nhl"] = "// C018\n// The wrong way round.\n" + frame(names, ["net TOP %s" % si(0.5 * volts, "V"), "GND -- c: %s -- TOP" % made], ["s: BenchSupply", "s.P -- TOP", "s.N -- GND"], "Wrong")
    return files


def frame(names, device, harness, called="Test"):
    return "use world/bench-supply\nuse world/bench-load\nuse world/bench-touch\nuse %s\n\ndevice %s {\n    net GND ground\n" % (names[0][1][0].path, called) + "".join("    %s\n" % line for line in device) + (
        "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n")
