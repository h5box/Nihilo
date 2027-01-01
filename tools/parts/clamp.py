"""Zener diodes, surge clamps and the arrays that keep sparks from lines."""

import math
from case import case_name
from package import Part, call, derived_watts, floor, stacked, words
from sheet import Missing, Product, number, plain, si

GROUP = "diode"
TITLE = "Clamp"
WARM = 0.02585  # V, k T / q at 25 degrees
RAILS = ("VCC", "VBUS", "VDD", "REF", "VP", "V+")


def forward(p, part):
    """is and rs of the way in which it conducts like any diode: through the voltage of the table, the highest if there is no typical one."""
    line = (p.lines("forward") or [None])[0]
    if not line or line.condition.get("if", "-") == "-":
        part.estimate("The document has no forward voltage: 0.8 V at 10 mA are an estimate.")
        volts, amps = 0.8, 0.01
    else:
        volts, amps = number(line.typical or line.most), number(line.condition["if"])
    n = 1.2 if volts < 1.2 else 1.6
    # A quarter of a high forward voltage falls at the resistance.
    rs = max((volts - 0.8) / amps, 0.05 * volts / amps) if amps > 0.5 else min(1.0, 0.05 * volts / amps)
    part.estimate("How steep it is forwards is an estimate; it goes through the voltage of the table.")
    return amps * math.exp(-(volts - amps * rs) / (n * WARM)), n, rs, (volts, amps, bool(line and line.typical))


def common(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    return p, pins, [name for name, kind, _ in pins if kind != "no-connect"]


def capacitance(p, part):
    line = (p.lines("capacitance") or p.lines("capacitance_curve") or [None])[0]
    if line:
        return number(line.typical or line.most or line.least)
    part.notes.append("The document has no capacitance: here it has none.")
    return None


def build_zener(sheet, row):
    p, pins, ends = common(sheet, row)
    if sorted(ends) != ["A", "K"]:
        raise Missing("a model for a Zener diode with the pins " + " ".join(ends))
    line = (p.lines("zener") or [None])[0]
    if not line or line.condition.get("iz", "-") == "-":
        raise Missing("zener with its iz")
    volts = number(line.typical) if line.typical else (number(line.least) + number(line.most)) / 2 if line.least and line.most else None
    if volts is None:
        raise Missing("zener")
    amps = number(line.condition["iz"])
    slope = (p.lines("slope") or [None])[0]
    if not slope:
        raise Missing("slope")
    ohms = number(slope.typical or slope.most)
    part = Part(p, "diode", "%s, Zener diode, %s, %s" % (p.number, words(si(volts, "V", 4)), case_name(p)))
    part.params = [("clamps", "voltage")]
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    part.through = "K A"
    start, n, rs, front = forward(p, part)
    cj = capacitance(p, part)
    part.model.append("diode d A K is %s n %s rs %s%s bv %s rbv %s" % (
        part.atom("start", plain(start, 3) + "A"), plain(n), part.atom("rs", si(rs, "ohm")), " cj " + part.atom("cj", si(cj, "F")) if cj else "",
        part.atom("bv", si(volts - amps * ohms, "V", 5)), part.atom("rbv", si(ohms, "ohm"))))
    # What a designer asks for.
    part.atom("clamps", si(volts, "V", 4))
    part.notes.append("A straight line through %s at %s, with the %s resistance of the table: below that current a real one gives way earlier. That its voltage moves with the "
                      "temperature is left out." % (words(si(volts, "V", 4)), words(si(amps, "A")), "typical" if slope.typical else "highest"))
    if not p.limit("theta-ja")[1] and not p.limit("watts")[1]:
        raise Missing("limits theta-ja or watts")
    part.rate_as_read("theta-ja", "junction", "esd-hbm")
    derived_watts(part)
    if p.limit("amps")[1]:
        part.rate_as_read("amps")
    else:
        most = number(line.most) if line.most else volts
        part.rate("amps", floor(number(part.atoms["watts"]) / most) + "A", None)
        part.notes.append("The document names no highest current: `amps` is its dissipation divided by its voltage.")
    if "junction" in part.ratings:
        part.rate("ambient", part.atoms["junction"], None)
    part.draw([one[0] for one in part.table])
    part.told = dict(volts=volts, amps=amps, line=line, front=front, burns=1.2 * volts + 3 * number(part.atoms["amps"]) * ohms)
    return part


def build_tvs(sheet, row):
    p, pins, ends = common(sheet, row)
    way = p.text("direction")
    if way == "both" and len(ends) == 1 and len(pins[0][2]) == 2:
        # Both ends have one name in the document, for it is all the same which is which.
        pins = [line for i, pad in enumerate(pins[0][2]) for line in [("%s%d" % (ends[0], i + 1), pins[0][1], [pad])]] + pins[1:]
        ends = [name for name, kind, _ in pins if kind != "no-connect"]
    if way not in ("one", "both"):
        raise Missing("direction")
    standoff = p.limit("standoff")
    if not standoff[1]:
        raise Missing("limits standoff")
    down = (p.lines("breakdown") or [None])[0]
    if not down:
        raise Missing("breakdown")
    clamps = [(number(one.condition["ipp"]), number(one.most or one.typical), one) for one in p.lines("clamp") if one.condition.get("ipp", "-") != "-"]
    peak = p.limit("peak-amps")
    if not clamps or not peak[1]:
        raise Missing("clamp with its ipp, and limits peak-amps")
    # The clamping voltage at the current of the rating, or at the highest that the table has below it.
    at, top, _ = max([one for one in clamps if one[0] <= 1.05 * number(peak[1])] or clamps[:1], key=lambda one: one[0])
    begins = number(down.most) if down.most else number(down.typical) if down.typical else 1.05 * number(down.least)
    begins = min(begins, 0.98 * top)
    if not down.most:
        part_note = "The document has no highest breakdown voltage: %s, where the clamp begins here, is %s." % (
            words(si(begins, "V")), "the typical one" if down.typical else "a twentieth above the lowest, an estimate")
    else:
        part_note = "It begins at the highest breakdown voltage of the table, and goes through %s at %s." % (words(si(top, "V")), words(si(at, "A")))
    ground = [name for name, kind, _ in pins if kind == "ground"]
    rail = next((name for name in ends if name in RAILS), None)
    single = len(ends) == 2 and not ground
    many = int(p.value("lines", default=1))
    if single:
        if set(ends) not in ({"A", "K"}, {"P", "N"}) and way != "both":
            raise Missing("a model for a clamp with the pins " + " ".join(ends))
        plus, minus = ("K", "A") if set(ends) == {"A", "K"} else ("P", "N") if set(ends) == {"P", "N"} else ends
        lines = [plus]
    else:
        if not ground and way == "both" and sorted(ends) == ["K", "K1", "K2"]:
            # What the clamps of both lines have in common.
            ground = ["K"]
        if not ground and way == "one" and sorted(ends) == ["A", "K1", "K2"]:
            ground = ["A"]
        # The pad below is on the same ground.
        ground = [name for name in ground if p.raw[name] != "EP"] or ground
        if len(ground) != 1:
            raise Missing("a model for an array without one ground")
        minus = ground[0]
        lines = [name for name in ends if name not in (minus, rail) and p.raw[name] != "EP"]
    if not single and rail and way == "both":
        raise Missing("a model for an array that clamps both ways and has a supply")
    part = Part(p, "diode", "%s, %s%s stand-off, clamps %s at %s, %s" % (
        p.number, "" if many == 1 else "%d lines, " % many, words(standoff[1]), words(si(at, "A")), words(si(top, "V")), case_name(p)))
    part.uses = []
    for name, kind, pads in pins:
        part.pin(name, kind, pads, "optional" if name == rail else "")
    if single:
        part.through = "%s %s" % (plus, minus)
    start, n, rs, front = forward(p, part)
    if not p.lines("forward"):
        # Of what it rises above its breakdown no more than a third falls where it conducts forwards.
        rs = min(rs, (top - begins) / at / 3)
    cj = capacitance(p, part)
    part.notes.append(part_note)
    first = part.atom("start", plain(start, 3) + "A")
    if rail:
        # From ground to each line, from each line to the supply pin, and the clamp between ground and that.
        drop = n * WARM * math.log(at / start) + at * rs
        drop = min(drop, 0.4 * top)
        rbv = max((top - begins - max(drop - 0.7, 0)) / at, 1e-3)
        part.model.append("diode clamp %s %s is %s n %s rs %s bv %s rbv %s" % (
            minus, rail, first, plain(n), part.atom("rs", si(rs, "ohm")), part.atom("bv", si(begins - 0.7, "V", 4)), part.atom("rbv", si(rbv, "ohm"))))
        each = part.atom("cj", si(cj / 2, "F")) if cj else None
        for i, name in enumerate(lines):
            for tag, a, k in (("low", minus, name), ("high", name, rail)):
                part.model.append("diode %s%d %s %s is %s n %s rs %s%s" % (tag, i + 1, a, k, first, plain(n), part.atom("rs", si(rs, "ohm")), " cj " + each if each else ""))
    elif way == "one":
        rbv = (top - begins) / at
        for i, name in enumerate(lines):
            part.model.append("diode d%s %s %s is %s n %s rs %s%s bv %s rbv %s" % (
                i + 1 if len(lines) > 1 else "", minus, name, first, plain(n), part.atom("rs", si(rs, "ohm")), " cj " + part.atom("cj", si(cj, "F")) if cj else "",
                part.atom("bv", si(begins, "V", 4)), part.atom("rbv", si(rbv, "ohm"))))
    else:
        # Two against each other: one breaks down, the other conducts, 0.7 V at first and more at the peak.
        drop = n * WARM * math.log(at / start) + at * rs
        rbv = max((top - begins - (drop - 0.7)) / at, 1e-3)
        for i, name in enumerate(lines):
            for tag, end in (("up", name), ("down", minus)):
                part.model.append("diode %s%s m%d %s is %s n %s rs %s%s bv %s rbv %s" % (
                    tag, i + 1 if len(lines) > 1 else "", i + 1, end, first, plain(n), part.atom("rs", si(rs, "ohm")), " cj " + part.atom("cj", si(2 * cj, "F")) if cj else "",
                    part.atom("bv", si(begins - 0.7, "V", 4)), part.atom("rbv", si(rbv, "ohm"))))
    part.rate_as_read("standoff", "peak-amps", "theta-ja", "junction", "esd-contact", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    if "theta-ja" in part.ratings or p.limit("watts")[1]:
        derived_watts(part)
    if "junction" in part.ratings:
        part.rate("ambient", part.atoms["junction"], None)
    part.draw([one[0] for one in part.table])
    part.told = dict(line=lines[0], minus=minus, both=way == "both", begins=begins, least=number(down.least) if down.least else 0.85 * begins, at=at, top=top,
                     standoff=number(standoff[1]), rest=[name for name in ends if name not in (lines[0], minus)], rail=rail,
                     below=[name for name, kind, _ in pins if kind == "ground" and name != minus])
    return part


def source(n, ohms):
    return "s%s: BenchSource(%s)" % (n, si(ohms, "ohm"))


def bench_zener(names):
    """The test current of the table through each, then as much forwards as the table has there."""
    device, harness, steps, rests, lasts = [], [], [], [], 4
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            ohms = float("%.3g" % (5 / t["amps"]))
            device += ["net K%s %s" % (n, si(t["volts"], "V", 4)), "K%s -- z%s: %s -- GND" % (n, n, call(name, group, part))]
            harness += [source(n, ohms), "s%s.P -- K%s" % (n, n), "s%s.N -- GND" % n]
            line = t["line"]
            low, high = number(line.least) if line.least else 0.97 * t["volts"], number(line.most) if line.most else 1.03 * t["volts"]
            volts, amps, typical = t["front"]
            steps += ["set s%s.volts %s" % (n, si(t["volts"] + ohms * t["amps"], "V", 5)), "expect volts K%s %s..%s from 1ms to 2ms" % (n, si(low, "V", 4), si(high, "V", 4))]
            back = min(ohms * amps + volts, 1000)
            steps += ["at 2ms set s%s.volts -%s over 100us" % (n, si(back, "V", 5)), "expect volts K%s -%s..-%s from 3ms@" % (n, si(1.02 * volts, "V", 4), si((0.95 if typical else 0.5) * volts, "V", 4))]
            # What flows forwards for 2 ms and what it bears on average.
            rests.append("at 4ms set s%s.volts 0V over 100us" % n)
            lasts = max(lasts, math.ceil(2.5 * (amps + t["amps"]) / number(part.atoms["amps"])) if "amps" in part.atoms else 4)
    text = "// The test current of the table through each of them, and then the other way.\n"
    text += "use world/bench-source\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario clamps for %dms {\n" % lasts
    text += "".join("    %s\n" % line.replace("@", " to 4ms" if lasts > 4 else "") for line in steps + (rests if lasts > 4 else [])) + "}\n"
    part = names[0][1][0]
    return {"main.nhl": text, "wrong/no-resistor.nhl": no_resistor(part, "d: %s" % call(names[0][0], names[0][1], part), "K", "A", part.told["burns"])}


def bench_tvs(names):
    """It lets its working voltage stand and clamps the current of the table for 20 us."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            t = part.told
            for way in ("", "back") if t["both"] else ("",):
                n = "%d%d%s" % (g + 1, i + 1, way)
                ohms = float("%.3g" % (2 * t["top"] / t["at"]))
                device += ["net L%s" % n, "d%s: %s" % (n, call(name, group, part)), "d%s.%s -- L%s" % (n, t["line"] if not way else t["minus"], n), "d%s.%s -- GND" % (n, t["minus"] if not way else t["line"])]
                device += ["d%s.%s -- GND" % (n, pad) for pad in t.get("below", [])]
                harness += [source(n, ohms), "s%s.P -- L%s" % (n, n), "s%s.N -- GND" % n]
                stand, high = t["standoff"], t["at"] * ohms + t["top"]
                steps += ["set s%s.volts %s" % (n, si(stand, "V", 4)), "expect volts L%s %s..%s from 1ms to 2ms" % (n, si(0.995 * stand, "V", 4), si(1.001 * stand, "V", 4)),
                          "at 2ms pulse s%s.volts %s for 20us" % (n, si(high, "V", 5)), "expect volts L%s %s..%s from 2.01ms to 2.019ms" % (n, si(t["least"], "V", 4), si(1.03 * t["top"], "V", 4)),
                          "expect volts L%s %s..%s from 3ms" % (n, si(0.99 * stand, "V", 4), si(1.001 * stand, "V", 4))]
    text = "// Its working voltage stands; the current of the table makes no more than the voltage beside it, for 20 us.\n"
    text += "use world/bench-source\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\n// Heat is an average: a pulse alone in a second warms nothing.\nscenario clamps for 1000ms {\n" + "".join("    %s\n" % line for line in steps) + "}\n"
    part = names[0][1][0]
    t = part.told
    return {"main.nhl": text, "wrong/no-resistor.nhl": no_resistor(part, "d: %s" % call(names[0][0], names[0][1], part), t["line"], t["minus"], 1.3 * t["top"])}


def no_resistor(part, line, plus, minus, volts):
    nets, device, harness, _ = stacked(volts)
    minus = " -- GND\n    d.".join([minus] + part.told.get("below", []))
    return """// C020
// Nothing limits the current out of the supply, which stands above its voltage.
use %s
use world/bench-supply

device Wrong {
%s    net GND ground
    %s
    d.%s -- %s
    d.%s -- GND
    harness {
%s    }
    board { test-points none }
}
""" % (part.path, device, line, plus, nets[-1], minus, harness)
