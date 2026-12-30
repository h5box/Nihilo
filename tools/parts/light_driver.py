"""Optocouplers that drive a gate: the output is high while there is light and the supply is above its lockout. All but the lockout
is made of circuit elements, as in logic_coupler.py."""

import math
from case import case_name
from logic_coupler import LATE, SHOWN, STEEP, kept
from optocoupler import WARM, between_rows, lamp
from package import Part, call, stocked, words
from sheet import Missing, Product, number, si, plain

RAIL = 5.0  # V: how far the gates of its two output transistors go; each turns in the middle
OPEN = 1 / (STEEP * RAIL / 2)  # ohm, of an output transistor by itself
START = 1e-12  # A, of the diode that stands for what the upper transistors keep


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    if sorted({name for name, kind, _ in pins if kind != "no-connect"}) != ["A", "K", "VCC", "VEE", "VO"]:
        raise Missing("a model for these names of pins: it knows A, K, VCC, VEE and VO")
    if p.text("lit") != "high":
        raise Missing("lit: whether the output is low or high while there is light; the model of a gate driver knows high")
    least, most, top = p.value("supply_voltage", ("least",)), p.value("supply_voltage", ("most",)), p.limit("volts")[1]
    if not least or not most or not top:
        raise Missing("supply_voltage, least and most, and limits volts")
    line = next((one for one in p.lines("light_threshold") if one.typical and one.most), None)
    if not line:
        raise Missing("light_threshold, typical and most")
    usual, sure = number(line.typical), number(line.most)
    rise, fall = p.need("lockout_rise"), p.need("lockout_fall")
    late = (p.need("delay_on") + p.need("delay_off")) / 2
    quiet, draws = p.need("supply_current"), p.need("supply_current", ("most", "typical"))
    low, sink, _ = kept(p, "saturation")
    high = sorted((number(one.condition["ic"]), number(one.typical)) for one in p.lines("saturation_high") if one.typical and one.condition.get("ic", "-") != "-")
    if len(high) != 2:
        raise Missing("saturation_high with a small and with a large ic: what the output stays below its supply")
    (little, small), (much, large) = high
    # A diode with so many times the usual slope and a resistance, through both points; without a current nothing stays.
    a, b = WARM * math.log(little / START), WARM * math.log(much / START)
    n = (small * much - large * little) / (a * much - b * little)
    ohms_up = (large - n * b) / much
    if n <= 0 or ohms_up <= OPEN:
        raise Missing("saturation_high that a diode with a resistance can have")
    start, slope, ohms, curve = lamp(p)
    peak = p.lines("peak_current")

    part = Part(p, "other", "%s, optocoupler that drives a gate%s, %s to %s, %s" % (
        p.number, ", " + words(peak[0].least or peak[0].typical) if peak else "", words(si(least, "V")), words(si(most, "V")), case_name(p)))
    part.uses = ["passive", "model/optocoupler"]
    part.color = "#202020"
    for name, kind, pads in pins:
        text = ""
        if name in ("A", "K"):
            text = "required"
            if p.limit("max", name)[1]:
                text = "max %s required" % p.limit("max", name)[1]
                part.limits.append(("max", name, "", p.limit("max", name)[1], p.limit("max", name)[2]))
        elif name == "VCC":
            text = "draws %s operating %s..%s absolute ..%s" % (si(draws, "A"), si(least, "V"), si(most, "V"), top)
            page = next(one.page for one in p.lines("supply_voltage"))
            part.limits += [("absolute", "VCC", "", top, p.limit("volts")[2]), ("operating", "VCC", si(least, "V"), si(most, "V"), page)]
        elif name == "VO":
            kind, text = "passive", "supply VCC"
        part.pin("GND" if name == "VEE" else name, kind, pads, text)
    part.needs.append("need decoupling VCC 100nF within 10mm")
    part.extra.append('stimulus threshold %s %s..%s "current in the light of this very piece from which on its output goes high"' % (si(usual, "A"), si(usual, "A"), si(sure, "A")))
    waits = si(late / math.log(2) / LATE, "F")
    glass = max(ohms, 1.0)
    part.model += [
        "resistor light A lamp ohms " + part.atom("lamp_ohms", si(glass, "ohm")),
        "diode glows lamp K is %s n %s cj 60pF" % (part.atom("start", "%.3gA" % start), part.atom("n", plain(slope, 4))),
        "supply half above GND volts 2.5V",
        "supply room above under volts 1V",
        "resistor asks above least ohms " + si(SHOWN, "ohm"),
        "load needs least under amps threshold volts_min 10mV",
        "load blocks least under amps 90mA volts_min 10mV",
        "supply inside rail GND volts " + si(RAIL, "V"),
        "supply aloft VCC under_top volts " + si(RAIL, "V"),
        "sense sees A lamp seen least rail GND gain %s gbw 1e11 ohms 1ohm" % part.atom("gain", plain(SHOWN / glass, 4)),
        "opamp dark above seen says_low rail GND gain 10000 gbw 1e13 ohms 100ohm",
        "opamp lit above seen says_high VCC under_top gain 10000 gbw 1e13 ohms 100ohm",
        "resistor late_low says_low gate_low ohms " + si(LATE, "ohm"),
        "capacitor waits_low gate_low GND farads " + part.atom("waits", waits),
        "resistor late_high says_high gate_high ohms " + si(LATE, "ohm"),
        "capacitor waits_high VCC gate_high farads " + part.atom("waits", waits),
        "pmos up tall gate_high VCC vto %s kp %s rds %s" % (si(RAIL / 2, "V"), plain(STEEP), si(ohms_up - OPEN, "ohm")),
        "diode keeps tall VO is %s n %s" % ("%.3gA" % START, plain(n, 4)),
        "resistor leaks tall VO ohms 1Mohm",
        "nmos down VO gate_low GND vto %s kp %s rds %s" % (si(RAIL / 2, "V"), plain(STEEP), si(low / sink - OPEN, "ohm")),
        "load quiet VCC GND amps %s volts_min 1V" % si(quiet, "A"),
    ]
    part.behavior = ['behavior "model/optocoupler/lockout.c" { symbol lockout_model; supply VCC on %s off %s }' % (si(rise, "V"), si(fall, "V"))]
    part.notes.append("GND is the pin that the document calls VEE. VO is high while there is light and VCC is above its lockout, %s rising and %s falling, and low otherwise." % (words(si(rise, "V")), words(si(fall, "V"))))
    part.notes.append("With less than %s in the light it may do either: `threshold` says from where on this very piece does." % words(si(sure, "A")))
    part.notes.append("Both edges come over after the mean of the two typical delays, %s." % words(si(late, "s")))
    part.estimate("The document does not say how little light a piece may take: `threshold` begins with its typical one.")
    part.estimate("How what stays between VCC and VO grows with the current is a curve through its two typical numbers, %s with %s and %s with %s; without a current nothing stays." % (words(si(small, "V")), words(si(little, "A")), words(si(large, "V")), words(si(much, "A"))))
    part.notes.append("Left out: the highest current that its output can give, and for how long, how all of it changes with the warmth, and what a steep edge between both sides does to it. Its output pulls down without a supply too.")
    apart = p.value("isolation")
    if apart:
        part.notes.append("It was tested with %s between both sides for a minute. That is no voltage to work at, and nothing here checks the distance between them." % words(si(apart, "V", 4)))
    part.rate_as_read("watts", "junction", "ambient", "esd-hbm")
    part.draw([one[0] for one in part.table])
    part.lands.append("keepout " + between_rows(part))
    part.land_notes.append("Nothing of either side belongs between the rows of pads.")
    part.told = dict(volts=(least + most) / 2, usual=usual, sure=sure, rise=rise, fall=fall, late=late, low=low, sink=sink, little=little, small=small, high=number(p.limit("max", "A")[1] or "20mA"), top=number(top))
    part.bench = bench
    return part


def bench(names):
    """A tenth below its threshold and above it, for a usual piece and the worst; what stays at both ends; both edges; its lockout."""
    device, harness, steps = [], [], []
    volts = names[0][1][0].told["volts"]
    top = si(volts, "V", 4)
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            device += ["net I%s" % n, "net O%s" % n, "net S%s %s" % (n, top), "u%s: %s" % (n, call(name, group, part)), "u%s.VCC -- S%s" % (n, n), "u%s.GND -- GND" % n, "V5 -- u%s.A" % n, "u%s.K -- I%s" % (n, n), "u%s.VO -- O%s -- r%s: Res(100k) -- GND" % (n, n, n)]
            harness += ["i%s: BenchLoad" % n, "i%s.P -- I%s" % (n, n), "i%s.N -- GND" % n, "s%s: BenchSupply" % n, "s%s.P -- S%s" % (n, n), "s%s.N -- GND" % n,
                        "d%s: BenchLoad" % n, "d%s.P -- O%s" % (n, n), "d%s.N -- GND" % n, "f%s: BenchLoad" % n, "f%s.P -- S%s" % (n, n), "f%s.N -- O%s" % (n, n)]
            low, high = "-50mV..50mV", "%s..%s" % (si(volts - 1.1 * t["small"], "V", 4), si(1.01 * volts, "V", 4))
            glows = min(2 * t["sure"], 0.8 * t["high"])
            see = lambda what, begin, end: steps.append("expect volts O%s %s from %sus to %sus" % (n, what, plain(begin, 9), plain(end, 9)))  # noqa: E731
            put = lambda ms, what: steps.append(("at %sms " % plain(ms) if ms else "") + "set " + what)  # noqa: E731
            put(0, "s%s.volts %s" % (n, top))
            put(0, "i%s.amps %s" % (n, si(0.9 * t["usual"], "A")))
            see(low, 500, 990)
            put(1, "i%s.amps %s" % (n, si(1.1 * t["usual"], "A")))
            see(high, 1100, 1990)
            put(2, "u%s.threshold %s" % (n, si(t["sure"], "A")))
            see(low, 2100, 2990)
            put(3, "i%s.amps %s" % (n, si(1.1 * t["sure"], "A")))
            see(high, 3100, 3990)
            # What stays at both ends with the smaller current of the table.
            put(4, "d%s.amps %s" % (n, si(t["little"], "A")))
            see("%s..%s" % (si(volts - 1.03 * t["small"], "V", 5), si(volts - 0.97 * t["small"], "V", 5)), 4100, 4990)
            put(5, "d%s.amps 0A" % n)
            put(5, "i%s.amps 0A" % n)
            put(5.1, "f%s.amps %s" % (n, si(t["sink"], "A")))
            see("%s..%s" % (si(0.95 * t["low"], "V", 4), si(1.05 * t["low"], "V", 4)), 5200, 5900)
            put(5.95, "f%s.amps 0A" % n)
            # Both edges: not before half of the delay, and there after twice of it.
            for at, amps, before, after in ((7, glows, low, high), (8, 0.0, high, low)):
                put(at, "i%s.amps %s" % (n, si(amps, "A")))
                see(before, 1e3 * at - 500, 1e3 * at + 0.5e6 * t["late"])
                see(after, 1e3 * at + 2e6 * t["late"], 1e3 * at + 490)
            # Its lockout on the way down and up.
            put(9, "i%s.amps %s" % (n, si(glows, "A")))
            for at, supply, works in ((10, t["fall"] + 0.3, True), (11, t["fall"] - 0.3, False), (12, t["rise"] - 0.3, False), (13, t["rise"] + 0.3, True)):
                put(at, "s%s.volts %s" % (n, si(supply, "V", 4)))
                see("%s.." % si(supply - 1.1 * t["small"], "V", 4) if works else low, 1e3 * at + 200, 1e3 * at + 990)
    text = "// A tenth less light than it needs and a tenth more, for a usual piece and for the worst; what stays at its output; both edges; its lockout.\n"
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\ndevice Test {\n    net V5 5V\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % one for one in device) + "    harness {\n        supply: BenchSupply\n        supply.P -- V5\n        supply.N -- GND\n" + "".join("        %s\n" % one for one in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario drives for 14ms {\n    set supply.volts 5V\n" + "".join("    %s\n" % one for one in steps) + "}\n"
    first, t = names[0][1][0], names[0][1][0].told
    return {"main.nhl": text, "wrong/too-high.nhl": """// C004
// A tenth more than its supply bears.
use passive
use %s
use world/bench-supply

device Wrong {
    net MAIN %s
    net GND ground
    net OUT
    u: %s
    u.VCC -- MAIN
    u.GND -- GND
    u.A -- GND
    u.K -- GND
    u.VO -- OUT -- r: Res(100k) -- GND
    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
""" % (first.path, si(1.1 * t["top"], "V", 4), call(names[0][0], names[0][1], first))}
