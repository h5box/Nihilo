"""Voltage references: in series, which are small precise regulators, and in parallel, fixed or set by two resistors."""

import math
import linear_regulator
from case import case_name
from package import Part, call, derived_watts, stocked, words
from sheet import Missing, Product, number, plain, si

GROUP = "power"
TITLE = "Voltage reference"
WARM = 0.02585  # V, k T / q at 25 degrees
START = 1e-14  # A, of the transistor that carries the current
REFERENCE, CATHODE, ANODE = ("REF", "R", "ADJ"), ("CATHODE", "K", "C"), ("ANODE", "A")


class Series(Product):
    """The words of a reference as those of a regulator."""

    SAME = {"output_tolerance": "accuracy", "current_limit": "short_current"}

    def lines(self, item):
        return [] if item == "short_current" else super().lines(self.SAME.get(item, item))


def build(sheet, row):
    kind = Product(sheet, row).text("kind")
    if kind == "series":
        p = Series(sheet, row)
        part = linear_regulator.make(p, True)
        if p.value("sink_current"):
            part.notes.append("Left out: that it takes in up to %s; here it only delivers." % words(si(p.value("sink_current"), "A")))
        drift(p, part)
        part.told["kind"] = "series"
        return part
    if kind != "shunt":
        raise Missing("kind")
    return shunt(Product(sheet, row))


def drift(p, part):
    line = (p.lines("drift") or [None])[0]
    if line:
        part.notes.append("Left out: how it moves with the temperature, %s." % words(line.most or line.typical).replace("ppm/C", "ppm for a degree"))


def ends_of(p, volts):
    """What a piece may have at 25 degrees."""
    given, share = p.lines("output_voltage")[0], (p.lines("accuracy") or [None])[0]
    if given.least and given.most:
        return number(given.least), number(given.most)
    if not share or not share.most:
        raise Missing("accuracy")
    most = number(share.most)
    return volts * (1 + (number(share.least) if share.least else -most)), volts * (1 + most)


def shunt(p):
    pins = [(name, kind, pads) for name, kind, pads in p.pins()]
    named = {name: name for name, kind, _ in pins if kind != "no-connect"}
    ref, k, a = (next((name for name in names if name in named), None) for names in (REFERENCE, CATHODE, ANODE))
    if not k or not a or set(named) - {ref, k, a}:
        raise Missing("a model for a shunt reference with the pins " + " ".join(named))
    range_ = (p.lines("adjust_range") or [None])[0]
    if ref and not range_:
        raise Missing("adjust_range: a pin that only trims has no model here yet")
    volts = p.value("output_voltage")
    if volts is None:
        raise Missing("output_voltage")
    low, high = ends_of(p, volts)
    least = (p.lines("cathode_least") or [None])[0]
    if not least:
        raise Missing("cathode_least")
    ohms = p.value("dynamic_ohms")
    if not ohms:
        raise Missing("dynamic_ohms")
    amps, amps_text = p.high("amps"), p.limit("amps")[1]
    if amps is None:
        raise Missing("limits amps")
    knee = number(least.typical or least.most)
    surely = number(least.most or least.typical)
    # The current at which the document measures it; without one ten times the least, as far as it bears that.
    at = p.lines("output_voltage")[0].condition.get("ik", "-")
    nominal = number(at) if at != "-" else min(10 * surely, amps / 2)

    part = Part(p, "regulator", "%s, %s%s, %s, shunt, %s" % (
        p.number, words(si(volts, "V", 5)), " to " + words(range_.most) if ref else "", words(amps_text), case_name(p)))
    part.uses = ["passive"]
    for name, kind, pads in pins:
        part.pin(name, kind, pads, part.absolute(name).strip() + ("" if kind == "no-connect" else " required"))
    part.extra.append('stimulus volts %s %s..%s "at %s"' % (si(volts, "V", 5), si(low, "V", 5), si(high, "V", 5), ref or k))
    senses = ref or k
    # The resistor in front of the emitter leaves room for half as much again as it is made for.
    foot = 0.4 / (1.5 * amps)
    # `high` below is how far the amplifier stays under its supply, which is the cathode.
    base = lambda current: WARM * math.log(current / START) + current * foot
    gain = (foot + WARM / nominal) / ohms
    # A megahertz from its pin to its cathode, with a resistor at which 5 V fall in front: most of the gain is in the transistor.
    band = 1e6 / (5 / (nominal * foot + WARM))
    # From four fifths of its voltage on it draws current, and at its voltage as much as it needs at the least.
    begins = 0.8 * volts
    part.model += [
        "npn pass %s BASE FOOT is %sA bf 200" % (k, plain(START)),
        "supply reference IDEAL %s volts volts ohms 1ohm" % a,
        "supply shift IDEAL NEEDED volts %s ohms 1ohm" % part.atom("shift", si(base(nominal) / gain, "V", 4)),
        "sense error %s NEEDED BASE %s %s %s gain %s gbw %s ohms 100ohm low 0V high %s" % (
            senses, a, k, a, part.atom("gain", plain(gain, 4)), part.atom("band", si(band, "Hz")), part.atom("room", si(max(volts - base(1.5 * amps), 0.05), "V"))),
        "resistor foot FOOT %s ohms %s" % (a, part.atom("foot", si(foot, "ohm"))),
        "nmos knee %s %s %s vto %s kp %s body_is 1e-14" % (k, senses, a, part.atom("begins", si(begins, "V")), part.atom("kp", plain(2 * knee / (volts - begins) ** 2, 3))),
        "diode reverse %s %s is 1e-14A rs 1ohm" % (a, k)]
    takes = p.value("reference_current") if ref else None
    if takes:
        part.model.append("load bias %s %s amps %s volts_min 1V" % (ref, a, part.atom("takes", si(takes, "A"))))
    part.notes.append("The resistor in front must leave it %s at full load: with less it does not regulate." % words(si(surely, "A")))
    part.estimate("How it begins to draw current, from four fifths of its voltage on, and its bandwidth, 1 MHz, are estimates.")
    farads = (p.lines("output_capacitor") or [None])[0]
    part.notes.append("Left out: that some capacitors beside it make it oscillate%s." % (
        "; the document allows %s" % " to ".join(words(end) for end in (farads.least, farads.most) if end) if farads and (farads.least or farads.most) else ""))
    drift(p, part)
    part.rate_as_read("amps", "theta-ja", "junction", "ambient", "esd-hbm")
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja")
    derived_watts(part)
    part.to_board("theta_jc_bottom", "theta_jb")
    part.draw([line[0] for line in part.table])
    part.told = dict(kind="shunt", k=k, a=a, ref=ref, volts=volts, low=low, high=high, knee=knee, surely=surely, ohms=ohms, nominal=nominal, amps=amps, takes=takes or 0.0,
                     top=number(range_.most) if ref else volts)
    return part


def bench(names):
    kinds = {part.told["kind"] for _, group in names for part in group}
    if kinds == {"series"}:
        return linear_regulator.bench(names)
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            # A hundred volts in front of it at the current of the document: what it draws hardly hangs on its voltage.
            ohms = max(1, round(100 / t["nominal"]))
            device += ["net K%s" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.%s -- K%s" % (n, t["k"], n), "u%s.%s -- GND" % (n, t["a"])]
            if t["ref"]:
                device.append("u%s.%s -- K%s" % (n, t["ref"], n))
            harness += ["s%s: BenchSource(%dohm)" % (n, ohms), "s%s.P -- K%s" % (n, n), "s%s.N -- GND" % n]
            now = 1.0
            for amps, expected in ((t["nominal"], None), (1.02 * t["surely"], None), (min(9 * t["nominal"], 0.9 * t["amps"], 900 / ohms), None), (0.4 * t["knee"], "below")):
                off = t["ohms"] * (amps - t["nominal"])
                window = (0.7 * t["volts"], 0.999 * t["low"]) if expected else (t["low"] + min(1.2 * off, 0) - 0.001 * t["volts"], t["high"] + max(1.2 * off, 0) + 0.001 * t["volts"])
                steps += ["at %sms set s%s.volts %s" % (plain(now), n, si(amps * ohms + t["volts"], "V", 6)),
                          "expect volts K%s %s..%s from %sms to %sms" % (n, si(window[0], "V", 5), si(window[1], "V", 5), plain(now + 3), plain(now + 4))]
                now += 4
            if t["ref"]:
                # Two equal resistors: twice its voltage, and what its pin takes out of the upper one.
                each = stocked(t["volts"] / max(20 * t["takes"], 1e-5))
                device += ["net D%s" % n, "net R%s" % n, "v%s: %s" % (n, call(name, group, part)), "v%s.%s -- D%s -- a%s: Res(%s) -- R%s -- b%s: Res(%s) -- GND" % (n, t["k"], n, n, si(each, "ohm"), n, n, si(each, "ohm")),
                           "v%s.%s -- R%s" % (n, t["ref"], n), "v%s.%s -- GND" % (n, t["a"])]
                extra = t["takes"] * each
                # Five volts in front of it, as in a device: nothing beside it holds the voltage while it begins.
                front = max(1, round(5 / t["nominal"]))
                harness += ["t%s: BenchSource(%dohm)" % (n, front), "t%s.P -- D%s" % (n, n), "t%s.N -- GND" % n]
                steps += ["at 1ms set t%s.volts %s over 1ms" % (n, si((t["nominal"] + t["volts"] / each) * front + 2 * t["volts"], "V", 6)),
                          "expect volts D%s %s..%s from 6ms to 10ms" % (n, si(2 * t["low"] * 0.98 + 0.5 * extra, "V", 5), si(2 * t["high"] * 1.02 + 1.5 * extra, "V", 5))]
    head = "// At the current of the document, at the least, near the highest, and with less than it needs."
    text = head + "\nuse passive\nuse world/bench-source\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario holds for 18ms {\n" + "".join("    %s\n" % line for line in steps) + "}\n"
    name, group = names[0]
    t = group[0].told
    wrong = """// S003 "average current"
// A fifth more than it bears, for as long as it takes to get hot.
use passive
use %s
use world/bench-source

device Wrong {
    net K
    net GND ground
    u: %s
    u.%s -- K
%s    u.%s -- GND
    harness {
        s: BenchSource(100ohm)
        s.P -- K
        s.N -- GND
    }
    board { test-points none }
}

scenario carries for 1200ms {
    at 1ms set s.volts %s
}
""" % (group[0].path, call(name, group, group[0]), t["k"], "    u.%s -- K\n" % t["ref"] if t["ref"] else "", t["a"], si(120 * t["amps"] + t["volts"], "V", 4))
    return {"main.nhl": text, "wrong/too-much-current.nhl": wrong}
