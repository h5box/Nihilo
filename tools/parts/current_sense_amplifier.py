"""Amplifiers for the voltage across a shunt, whose output is a voltage."""

import re
from case import case_name
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si, split
from shunt import spread

GROUP = "monitor"
TITLE = "Current sense amplifier"
CARRIES = 5e-3  # A, of the output, an estimate
HALVES = 50e3  # ohm, of the two resistors behind two references, an estimate
SHUNT = 0.01


def role(raw):
    """(`plus`, `minus`, `out` or `ref`, channel) of a name of a document: `IN+`, `RS-`, `IN1+`, `VREF2`."""
    name = raw.upper().replace("INPUT", "IN").replace("OUTPUT", "OUT")
    if "REF" in name:
        rest = re.sub(r"[^A-Z0-9]", "", name.replace("VREF", "").replace("REF", ""))
        return "ref", {"": 0, "1": 0, "A": 0, "2": 1, "B": 1}.get(rest)
    kind = "out" if name.lstrip("V").startswith("OUT") or name.endswith("OUT") else None
    if not kind and re.search("IN|RS|SENSE", name):
        kind = "plus" if "+" in name or re.fullmatch(r"(V?IN|RS|V?SENSE)\d?P\d?", name) else "minus" if "-" in name or re.fullmatch(r"(V?IN|RS|V?SENSE)\d?[NM]\d?", name) else None
    digits = re.findall(r"\d", name)
    return (kind, int(digits[0]) - 1 if digits else 0) if kind else (None, None)


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    many = int(p.need("amplifiers"))
    if p.text("output_kind") != "voltage":
        raise Missing("a model for one that gives a current")
    if p.value("shunt_ohms"):
        raise Missing("a model for a shunt inside")
    supplies = [name for name, kind, _ in pins if kind == "power-in"]
    grounds = [name for name, kind, _ in pins if kind == "ground"]
    ground = [name for name in grounds if p.raw[name] != "EP"]
    if len(supplies) != 1 or not ground:
        raise Missing("a model for these supplies: " + " ".join(supplies + grounds))
    vs, gnd, at = supplies[0], ground[0], {}
    for name, kind, _ in pins:
        if kind in ("power-in", "ground", "no-connect"):
            continue
        what, where = role(p.raw[name])
        if what is None or where is None or (what, where) in at or (what != "ref" and where >= many):
            raise Missing("a model for the pin " + p.raw[name])
        at[what, where] = name
    refs = [at["ref", i] for i in (0, 1) if ("ref", i) in at]
    if any((what, i) not in at for what in ("plus", "minus", "out") for i in range(many)):
        raise Missing("pins.csv: two inputs and an output for each amplifier")
    if many > 1 and len(refs) > 1:
        raise Missing("a model for several amplifiers with references of their own")
    both = p.text("both_ways") == "yes"
    if both and not refs:
        raise Missing("a pin for the reference of one that measures both ways")
    least, top, page = p.limit("operating", vs)
    if not least or not top:
        raise Missing("limits operating " + vs)
    gain, wide = p.need("gain"), p.need("bandwidth", ("typical", "least", "most"))
    offset = spread(p, "offset")
    if offset is None:
        raise Missing("offset")
    low, high = p.value("common_low", ("least", "typical", "most")), p.value("common_high", ("most", "typical", "least"))
    if low is None or high is None:
        raise Missing("common_low and common_high")
    down, up = (p.value(item, ("typical", "most")) for item in ("swing_low", "swing_high"))
    if up is None:
        raise Missing("swing_high")
    takes = (p.lines("supply_current") or [None])[0]
    if not takes:
        raise Missing("supply_current")
    part = Part(p, "sensor", "%s, %s%s V/V, %s, %s, common mode %s to %s, %s" % (
        p.number, "%d amplifiers, " % many if many > 1 else "", plain(gain), words(si(wide, "Hz")), "both ways" if both else "one way", words(si(low, "V")), words(si(high, "V")), case_name(p)))
    part.uses = ["passive"]
    part.params = [("gain", "number"), ("bandwidth", "frequency")]
    part.always = ["gain"]
    part.atom("gain", plain(gain))
    part.atom("bandwidth", si(wide, "Hz"))
    if down is None:
        down = 0.0
        part.notes.append("The document does not say how near to ground its output comes: here it reaches it.")
    slew = p.value("slew")
    if not slew:
        slew = 6.28 * wide * number(top)
        part.estimate("The document has no slew rate: as much as its bandwidth needs for its whole supply is an estimate.")
    bias = p.value("bias_current", ("typical", "most")) or 0.0
    draws = number(takes.typical or takes.most)
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if "over-supply" in text:
            text = "supply %s %s" % (vs, text)
        if name == vs:
            text = "draws %s operating %s..%s %s" % (takes.most or takes.typical, least, top, text)
            part.limits.append(("operating", vs, least, top, page))
        elif name in [at["plus", i] for i in range(many)] + [at["minus", i] for i in range(many)]:
            text = "operating %s..%s %s required" % (part.atom("common_low", si(low, "V")), part.atom("common_high", si(high, "V")), text)
            part.limits.append(("operating", name, si(low, "V"), si(high, "V"), p.lines("common_high")[0].page))
        elif kind not in ("ground", "no-connect"):
            text += " required"
        part.pin(name, kind, pads, text)
    part.needs = ["need decoupling %s 100nF within 4mm" % vs]
    farads = p.value("load_capacitance", ("most", "typical", "least"))
    if farads:
        part.notes.append("At its output it bears no more than %s." % words(si(farads, "F")))
    base = refs[0] if refs else gnd
    if len(refs) == 2:
        base = "middle"
        part.model += ["resistor half1 %s middle ohms %s" % (refs[0], si(HALVES, "ohm")), "resistor half2 %s middle ohms %s" % (refs[1], si(HALVES, "ohm"))]
        part.estimate("The two resistors between its references, 50 kohm each, are an estimate: that they are alike is what counts.")
    # A pin that measures takes the least of its supply; what several share is told once.
    share = draws / many
    part.extra.append('stimulus error 0V -%s..%s "offset at the input; above 0 it reads too much current from IN+ to IN-"' % ((si(offset, "V"),) * 2))
    for i in range(many):
        tail = str(i + 1) if many > 1 else ""
        plus, minus, out = (at[what, i] for what in ("plus", "minus", "out"))
        part.model.append("sense amplifier%s %s %s %s %s %s %s gain %s gbw %s slew %s vos error low %s high %s amps %s iq %s" % (
            tail, plus, minus, out, base, vs, gnd, part.atom("gain", plain(gain)), part.atom("product", si(gain * wide, "Hz")), part.atom("slew", plain(slew, 3)), si(max(down, 0.0), "V"), si(up, "V"), si(CARRIES, "A"), si(share, "A")))
        if bias > 0:
            part.model += ["load bias_p%s %s %s amps %s volts_min 1V" % (tail, plus, gnd, si(bias, "A")), "load bias_n%s %s %s amps %s volts_min 1V" % (tail, minus, gnd, si(bias, "A"))]
    part.estimate("That its output carries up to 5 mA is an estimate.")
    if bias > 0:
        part.estimate("That its inputs take their current from 1 V on is an estimate.")
    wrong, rejects = spread(p, "gain_error"), split(p.text("common_rejection") or p.text("common_rejection", "least") or "")
    left = ["noise"] + (["that its gain is off by up to %s %%" % plain(100 * wrong)] if wrong else []) + (["what an edge at both inputs leaves at the output, %s dB less" % rejects[0]] if rejects else [])
    part.notes.append("Left out: %s." % "; ".join(left))
    part.notes.append("Where a short circuit of the load draws a large current, some ohms in series with each input save it from the edge.")
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    part.land_notes.append("No opening: it measures voltages at its pins.")
    part.told = dict(at=at, refs=refs, grounds=grounds, vs=vs, many=many, gain=gain, wide=wide, slew=slew, both=both, volts=5.0 if number(least) <= 5.0 <= number(top) else 3.3 if number(least) <= 3.3 <= number(top) else number(least),
                     low=low, high=high, down=max(down, 0.0), up=up, offset=offset, absolute={what: p.limit("absolute", at[what, 0])[1] for what in ("plus", "minus")})
    return part


def bus(t):
    """The voltage of the bench on which the shunt lies: what a robot has, if the part bears it."""
    return next((v for v in (24.0, 12.0, 5.0) if max(t["low"], 0) + 1 <= v <= min(t["high"] - 1, 28)), None) or max(min(t["high"] - 1, 28.0), 1.0)


def bench(names):
    """A current through 10 mohm: the voltage that gain and reference make of it, its step, its error, more than it can show, and none."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            volts, main, u = t["volts"], bus(t), "u" + n
            rest = volts / 2 if t["both"] else 0.0
            # Two fifths of what its output can still go up.
            amps = float("%.3g" % (0.4 * (volts - rest) / t["gain"] / SHUNT))
            if amps > 60:
                raise Missing("a bench for a gain of %s" % plain(t["gain"]))
            shown = amps * SHUNT * t["gain"]
            device += ["net V%s %s" % (n, si(volts, "V")), "net BUS%s %s" % (n, si(main, "V")), "net LOAD%s %s" % (n, si(main, "V")), "%s: %s" % (u, call(name, group, part)), "%s.%s -- V%s" % (u, t["vs"], n)]
            device += ["%s.%s -- GND" % (u, one) for one in t["grounds"]]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "m%s: BenchSupply" % n, "m%s.P -- BUS%s" % (n, n), "m%s.N -- GND" % n,
                        "h%s: BenchOhms(%s)" % (n, si(SHUNT, "ohm")), "h%s.A -- BUS%s" % (n, n), "h%s.B -- LOAD%s" % (n, n), "a%s: BenchLoad" % n, "a%s.P -- LOAD%s" % (n, n), "a%s.N -- GND" % n]
            if t["refs"]:
                device += ["net REF%s" % n] + ["%s.%s -- REF%s" % (u, one, n) for one in t["refs"]]
                harness += ["r%s: BenchSupply" % n, "r%s.P -- REF%s" % (n, n), "r%s.N -- GND" % n]
                steps.append("set r%s.volts %s" % (n, si(rest, "V")))
            for k in range(t["many"]):
                device += ["net O%s_%d" % (n, k + 1), "%s.%s -- BUS%s" % (u, t["at"]["plus", k], n), "%s.%s -- LOAD%s" % (u, t["at"]["minus", k], n),
                           "%s.%s -- O%s_%d -- o%s_%d: Res(100k) -- GND" % (u, t["at"]["out", k], n, k + 1, n, k + 1)]
            if t["both"]:
                # Half as much the other way: out of a supply that is higher.
                device.append("net BACK%s %s" % (n, si(main + 2, "V")))
                harness += ["b%s: BenchSupply" % n, "b%s.P -- BACK%s" % (n, n), "b%s.N -- GND" % n, "c%s: BenchLoad" % n, "c%s.P -- BACK%s" % (n, n), "c%s.N -- LOAD%s" % (n, n)]
                steps.append("set b%s.volts %s" % (n, si(main + 2 + 0.05 * amps, "V")))

            def expect(v, a, b, room=0.0):
                room = room or 0.004 * volts
                steps.extend("expect volts O%s_%d %s..%s from %s to %s" % (n, k + 1, si(v - room, "V", 5), si(v + room, "V", 5), a, b) for k in range(t["many"]))

            # The bus falls by 50 mohm of its supply; what counts is that the inputs still see what they are made for.
            steps += ["set s%s.volts %s" % (n, si(volts, "V")), "set m%s.volts %s" % (n, si(min(main + 0.05 * amps, 30), "V"))]
            expect(max(rest, t["down"]) if not t["both"] else rest, "0.5ms", "1ms")
            steps.append("at 1ms set a%s.amps %s" % (n, si(amps, "A")))
            slow = 1 / (6.283 * t["wide"])
            settled = 6 * slow + shown / t["slew"]
            us = lambda s: plain(1e6 * (1e-3 + s), 8) + "us"
            if settled < 0.8e-3:
                steps.append("expect volts O%s_1 %s..%s from %s to %s" % (n, si(max(rest, t["down"]) - 0.01, "V", 4), si(rest + 0.6 * shown, "V", 4), us(0.05 * slow), us(0.4 * slow)))
            expect(rest + shown, us(min(settled + 5e-6, 0.8e-3)), "2ms")
            steps.append("at 2ms set %s.error %s" % (u, si(t["offset"], "V")))
            expect(rest + shown + t["gain"] * t["offset"], "2.9ms", "3ms", 0.006 * volts)
            steps += ["at 3ms set %s.error 0V" % u, "at 3ms set a%s.amps %s" % (n, si(min(4 * amps, 95), "A"))]
            if 4 * amps * SHUNT * t["gain"] > volts - rest:
                expect(volts - t["up"], "3.9ms", "4ms", 0.01 * volts)
            steps.append("at 4ms set a%s.amps 0A" % n)
            if t["both"]:
                steps.append("at 4ms set c%s.amps %s" % (n, si(0.5 * amps, "A")))
                expect(rest - 0.5 * shown, "4.9ms", "5ms")
            last = max(last, 5)
    text = "// Gain times the voltage across 10 mohm above its reference; a step, its offset, and more than it can show.\n"
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\nuse world/bench-parts\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario measures for %dms {\n" % last + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    part = names[0][1][0]
    if part.told["absolute"]["plus"]:
        files["wrong/too-high.nhl"] = too_high(names[0][0], names[0][1])
    return files


def too_high(name, group):
    part, t = group[0], group[0].told
    high = 1.1 * number(t["absolute"]["plus"])
    lines = ["u.%s -- MAIN" % t["vs"]] + ["u.%s -- GND" % one for one in t["grounds"] + t["refs"]]
    lines += ["u.%s -- HIGH" % t["at"][what, k] for what in ("plus", "minus") for k in range(t["many"])]
    lines += ["net O%d" % k for k in range(t["many"])] + ["u.%s -- O%d -- r%d: Res(100k) -- GND" % (t["at"]["out", k], k, k) for k in range(t["many"])]
    return """// C004
// A tenth more at its inputs than they bear.
use passive
use %s
use world/bench-supply
use world/bench-touch

device Wrong {
    net MAIN %s
    net HIGH %s
    net GND ground
    u: %s
%s    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
        high: Source
        high.P -- HIGH
        high.N -- GND
    }
    board { test-points none }
}
""" % (part.path, si(t["volts"], "V"), si(high, "V", 4), call(name, group, part), "".join("    %s\n" % line for line in lines))
