"""Optocouplers with a logic gate behind the light: the output is low while there is light, a transistor to ground or a stage that
goes both ways. All of it is made of circuit elements, for an edge has to come over within some ten nanoseconds."""

import math
from case import case_name
from optocoupler import between_rows, lamp
from package import Part, call, stocked, words
from sheet import Missing, Product, number, plain, si

# V above ground, where the light is held against its threshold: any voltage that the lowest supply leaves room for.
HALF = 1.3
# ohm: what stands for the current in the light and for its threshold.
SHOWN = 10.0
# The delay is that of a resistor and a capacitor up to the middle of the supply, where the output turns.
LATE = 1e6
TURNS = 1.0  # V at the gate of a transistor, far from both ends of the supply
STEEP = 5.0  # A/V2, so that what stays at the output is its resistance


def kept(p, item):
    """(V, A, V at most) at the output."""
    line = next((one for one in p.lines(item) if (one.typical or one.most) and one.condition.get("ic", "-") != "-"), None)
    if not line:
        raise Missing(item + " with its ic")
    return number(line.typical or line.most), number(line.condition["ic"]), number(line.most or line.typical)


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = sorted(name for name, kind, _ in pins if kind != "no-connect")
    enabled = "VE" in names
    if names not in (["A", "GND", "K", "VCC", "VO"], ["A", "GND", "K", "VCC", "VE", "VO"]):
        raise Missing("a model for these names of pins: it knows A, K, VCC, GND, VO and VE")
    style = p.text("output")
    if style not in ("open-collector", "push-pull"):
        raise Missing("a model for the output `%s`" % style)
    if p.text("lit") != "low":
        raise Missing("lit: whether the output is low or high while there is light; the model knows low")
    least, most = p.value("supply_voltage", ("least",)), p.value("supply_voltage", ("most",))
    top = p.limit("volts")[1]
    if not least or not most or not top:
        raise Missing("supply_voltage, least and most, and limits volts")
    if HALF + 0.5 > least:
        raise Missing("a model for so low a supply")
    line = next((one for one in p.lines("light_threshold") if one.typical and one.most), None)
    if not line:
        raise Missing("light_threshold, typical and most")
    usual, sure = number(line.typical), number(line.most)
    delay = {item: p.need(item) for item in ("delay_on", "delay_off")}
    late = sum(delay.values()) / 2
    quiet, draws = p.need("supply_current"), p.need("supply_current", ("most", "typical"))
    low, sink, low_most = kept(p, "saturation")
    start, n, ohms, curve = lamp(p)

    part = Part(p, "other", "%s, optocoupler with a logic output, %s, %s to %s, %s" % (
        p.number, "open collector" if style == "open-collector" else "push-pull", words(si(least, "V")), words(si(most, "V")), case_name(p)))
    part.uses = ["passive"]
    part.color = "#202020"
    for name, kind, pads in pins:
        text = ""
        if name in ("A", "VO"):
            high = p.limit("max", name)
            if high[1]:
                text = "max " + high[1]
                part.limits.append(("max", name, "", high[1], high[2]))
        if name in ("A", "K"):
            text += " required"
        elif name == "VCC":
            text = "draws %s operating %s..%s absolute ..%s" % (si(draws, "A"), si(least, "V"), si(most, "V"), top)
            part.limits.append(("absolute", "VCC", "", top, p.limit("volts")[2]))
            page = next(one.page for one in p.lines("supply_voltage"))
            part.limits.append(("operating", "VCC", si(least, "V"), si(most, "V"), page))
        elif name == "VO":
            if style == "open-collector":
                text = "absolute ..%s %s" % (top, text)
                part.limits.append(("absolute", "VO", "", top, p.limit("volts")[2]))
            else:
                text = "supply VCC " + text
            text = "drive %s %s" % (si(low / sink, "ohm"), text)
            kind = "open-drain" if style == "open-collector" else "output"
        elif name == "VE":
            over = p.limit("over-supply", "VE")
            pull = (most - 0.5) / p.need("enable_current")
            text = "supply VCC vih %s vil %s pull %s" % (si(p.need("enable_high", ("least",)), "V"), si(p.need("enable_low", ("most",)), "V"), si(pull, "ohm", 2))
            bears = p.limit("absolute", "VE")
            if over[1] and bears[1]:
                text += " absolute ..%s over-supply %s" % (bears[1], over[1])
                part.limits.append(("absolute", "VE", "", bears[1], bears[2]))
                part.limits.append(("over-supply", "VE", "", over[1], over[2]))
        part.pin(name, kind, pads, text.strip())
    part.needs.append("need decoupling VCC 100nF within 5mm")
    part.extra.append('stimulus threshold %s %s..%s "current in the light of this very piece from which on its output goes low"' % (si(usual, "A"), si(usual, "A"), si(sure, "A")))
    waits = late / math.log(2) / LATE
    ron = low / sink
    part.model += [
        "resistor light A lamp ohms " + part.atom("lamp_ohms", si(max(ohms, 1.0), "ohm")),
        "diode glows lamp K is %s n %s cj 20pF" % (part.atom("start", "%.3gA" % start), part.atom("n", plain(n, 4))),
        "supply half above GND volts " + si(HALF, "V"),
        "supply room above under volts 200mV",
        "resistor asks above least ohms " + si(SHOWN, "ohm"),
        "load needs least under amps threshold volts_min 10mV",
        "sense sees A lamp seen least VCC GND gain %s gbw 1e11 ohms 1ohm" % part.atom("gain", plain(SHOWN / max(ohms, 1.0), 4)),
        "opamp lit seen above says VCC GND gain 10000 gbw 1e13 ohms 100ohm",
        "resistor late says gate ohms " + si(LATE, "ohm"),
        "capacitor waits gate GND farads " + part.atom("waits", si(waits, "F")),
    ]
    source = None
    if style == "push-pull":
        up, source, _ = kept(p, "saturation_high")
        part.model.append("pmos up VO gate VCC vto %s kp %s rds %s" % (si(TURNS, "V"), plain(STEEP), si(up / source, "ohm")))
        part.model.append("nmos down VO gate GND vto %s kp %s rds %s" % (si(TURNS, "V"), plain(STEEP), si(ron, "ohm")))
    else:
        # Beside no other transistor it turns where its own threshold is: in the middle of the supply.
        part.model.append("nmos down VO gate %s vto %s kp %s rds %s" % ("both" if enabled else "GND", si(0.45 * most, "V"), plain(STEEP), si(ron - (1.0 if enabled else 0.0), "ohm")))
    if enabled:
        part.model.append("nmos lets both VE GND vto %s kp %s rds 900mohm" % (si((p.need("enable_high", ("least",)) + p.need("enable_low", ("most",))) / 2, "V"), plain(STEEP)))
        part.model.append("resistor open VCC VE ohms " + si(pull, "ohm", 2))
    part.model.append("load quiet VCC GND amps %s volts_min 1V" % si(quiet, "A"))
    part.notes.append("VO is low while there is light%s, and high in the dark%s." % (" and VE is high or open" if enabled else "", ", where a resistor pulls it" if style == "open-collector" else ""))
    part.notes.append("With less than %s in the light it may do either: `threshold` says from where on this very piece does." % words(si(sure, "A")))
    part.notes.append("Both edges come over after the mean of the two typical delays, %s." % words(si(late, "s")))
    part.estimate("The document does not say how little light a piece may take: `threshold` begins with its typical one.")
    part.estimate("The 20 pF of its light%s are estimates." % (", and 1 V at which its transistors begin to conduct," if style == "push-pull" else " and 1 ohm of the part that VE switches" if enabled else ""))
    part.notes.append("Left out: how the threshold, the delays and the output change with the warmth, and what a steep edge between both sides does to it. The supply draws the same with light and without.")
    apart = p.value("isolation")
    if apart:
        part.notes.append("It was tested with %s between both sides for a minute. That is no voltage to work at, and nothing here checks the distance between them." % words(si(apart, "V", 4)))
    part.rate_as_read("watts", "junction", "ambient", "esd-hbm")
    part.draw([line[0] for line in part.table])
    part.lands.append("keepout " + between_rows(part))
    part.land_notes.append("Nothing of either side belongs between the rows of pads.")
    part.told = dict(volts=min(max(5.0, least), most), usual=usual, sure=sure, low=low, sink=sink, ron=ron, up=up / source if source else None, late=late, curve=curve, quiet=quiet, pull=pull if enabled else None,
                     high=number(p.limit("max", "A")[1] or "10mA"), top=number(top), ohms=max(ohms, 1.0), start=start, n=n)
    part.bench = bench
    return part


def bench(names):
    """A tenth below its threshold and a tenth above it, for a usual piece and for the worst; both edges; what stays at the output."""
    device, harness, steps, last = [], [], [], 1.0
    volts = names[0][1][0].told["volts"]
    top = si(volts, "V")
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            load = stocked((volts - t["low"]) / t["sink"])
            device += ["net I%s" % n, "net O%s" % n, "net L%s %s" % (n, top), "u%s: %s" % (n, call(name, group, part)), "u%s.VCC -- V5" % n, "u%s.GND -- GND" % n, "V5 -- u%s.A" % n, "u%s.K -- I%s" % (n, n),
                       "u%s.VO -- O%s -- r%s: Res(%s) -- L%s" % (n, n, n, si(load, "ohm"), n)]
            harness += ["i%s: BenchLoad" % n, "i%s.P -- I%s" % (n, n), "i%s.N -- GND" % n, "l%s: BenchSupply" % n, "l%s.P -- L%s" % (n, n), "l%s.N -- GND" % n]
            fall = volts * t["ron"] / (load + t["ron"])
            low = "%s..%s" % (si(0.95 * fall, "V", 4), si(1.05 * fall, "V", 4))
            high = "%s.." % si(0.99 * volts, "V", 4)
            steps += ["set l%s.volts %s" % (n, top), "set i%s.amps %s" % (n, si(0.9 * t["usual"], "A"))]
            steps.append("expect volts O%s %s from 0.5ms to 0.99ms" % (n, high))
            steps += ["at 1ms set i%s.amps %s" % (n, si(1.1 * t["usual"], "A")), "expect volts O%s %s from 1.1ms to 1.99ms" % (n, low)]
            steps += ["at 2ms set u%s.threshold %s" % (n, si(t["sure"], "A")), "expect volts O%s %s from 2.1ms to 2.99ms" % (n, high)]
            steps += ["at 3ms set i%s.amps %s" % (n, si(1.1 * t["sure"], "A")), "expect volts O%s %s from 3.1ms to 3.99ms" % (n, low)]
            steps += ["at 4ms set i%s.amps 0A" % n, "at 4.2ms set u%s.threshold %s" % (n, si(t["usual"], "A"))]
            now = 5.0
            # The two edges with twice the light that surely does: not before a quarter of the delay, and there after four of it.
            much = min(2 * t["sure"], 0.9 * t["high"])
            steps += ["at 5ms set i%s.amps %s" % (n, si(much, "A")), "at 6ms set i%s.amps 0A" % n]
            for at, before, after in ((5, high, low), (6, low, high)):
                steps += ["expect volts O%s %s from %sms to %sus" % (n, before, plain(at - 0.5), plain(1e3 * at + 0.25e6 * t["late"], 9)), "expect volts O%s %s from %sus to %sms" % (n, after, plain(1e3 * at + 4e6 * t["late"], 9), plain(at + 0.49))]
            now = 7.0
            if t["up"]:
                fall = volts * t["up"] / (load + t["up"])
                steps += ["at 7ms set l%s.volts 0V" % n, "expect volts O%s %s..%s from 7.1ms to 7.9ms" % (n, si(volts - 1.05 * fall, "V", 5), si(volts - 0.95 * fall, "V", 5))]
                now = 8.0
            if t["pull"]:
                device += ["net E%s" % n, "u%s.VE -- E%s" % (n, n)]
                harness += ["e%s: BenchSupply" % n, "e%s.P -- E%s" % (n, n), "e%s.N -- GND" % n]
                steps += ["set e%s.volts %s" % (n, top), "at 7ms set i%s.amps %s" % (n, si(much, "A")), "expect volts O%s %s from 7.1ms to 7.9ms" % (n, low), "at 8ms set e%s.volts 500mV" % n, "expect volts O%s %s from 8.1ms to 8.9ms" % (n, high)]
                now = 9.0
            last = max(last, now)
    text = "// A tenth less light than it needs and a tenth more, for a usual piece and for the worst; both edges; what stays at its output.\n"
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\ndevice Test {\n    net V5 %s\n    net GND ground\n" % (names[0][1][0].path, top)
    text += "".join("    %s\n" % line for line in device) + "    harness {\n        supply: BenchSupply\n        supply.P -- V5\n        supply.N -- GND\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario comes-over for %sms {\n    set supply.volts %s\n" % (plain(last), top) + "".join("    %s\n" % line for line in steps) + "}\n"
    first, t = names[0][1][0], names[0][1][0].told
    much = 1.1 * t["top"]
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
    u.VO -- OUT -- r: Res(10k) -- GND
    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
""" % (first.path, si(much, "V", 4), call(names[0][0], names[0][1], first))}
