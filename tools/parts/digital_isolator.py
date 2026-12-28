"""Isolators: of the two wires of an I2C bus here, both ways or one way for the clock. All of it is made of circuit elements, for each side has
its own ground: an input is held against its threshold there, and pulls down the output on the other side. Side 1 stops above the voltage
from which on it is taken as low itself, so that no side holds the other."""

import math
import signal_isolator
from case import case_name
from logic_coupler import LATE, STEEP
from optocoupler import WARM
from package import Part, call, stocked, words
from sheet import Missing, Product, number, plain, si

GROUP = "isolator"
TITLE = "Isolator"
WIRES = ("SDA", "SCL")
SWING = 0.8  # of the lowest supply of a side: what the gates of its outputs go up to; they turn at half of it, so both edges take as long


def there(p, side):
    """The mean of the two typical delays into the pin of a side."""
    way = {"2": "12", "1": "21"}[side]
    return (p.need("delay_rise_" + way) + p.need("delay_fall_" + way)) / 2


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    kinds = {name: kind for name, kind, _ in pins}
    if "open-drain" not in kinds.values():
        return signal_isolator.build(sheet, row)
    if sorted(kinds) != ["GND1", "GND2", "SCL1", "SCL2", "SDA1", "SDA2", "VCC1", "VCC2"]:
        raise Missing("a model for these names of pins: it knows SDA1, SCL1, SDA2, SCL2 and both supplies")
    both = {"SDA": True, "SCL": kinds["SCL1"] == "open-drain"}
    if p.need("both_ways") != sum(both.values()) or p.need("forward") != 2 - sum(both.values()) or p.need("back"):
        raise Missing("forward, back and both_ways that go with pins.csv")
    low1 = next((one for one in p.lines("output_low") if one.least and one.most), None)
    low2 = next((one for one in p.lines("output_low_2") if one.most), None)
    if not low1 or not low2:
        raise Missing("output_low of side 1, least and most, and output_low_2, the highest of side 2, each with its isink")
    little, much = (number(end) for end in low1.condition["isink"].split(".."))
    middle = math.sqrt(little * much)
    typical = number(low1.typical) if low1.typical else (number(low1.least) + number(low1.most)) / 2
    sink2 = number(low2.condition["isink"].split("..")[-1])
    ohms2 = number(low2.most) / sink2

    def threshold(pin):
        line = next((one for one in p.lines("input_fall") if one.condition.get("pin") == pin), None)
        if not line:
            raise Missing("input_fall of " + pin)
        text = [end for end in (line.typical, line.least, line.most) if end]
        share = "x" in text[0]
        values = [number(end.split("x")[0]) if share else number(end) for end in text]
        return (values[0] if line.typical else sum(values) / len(values)), share

    (at1, share1), (at2, share2) = threshold("SDA1"), threshold("SDA2")
    if share1 or not share2:
        raise Missing("input_fall in volts on side 1 and as a share of the supply on side 2")
    # What a diode leaves with the least current that is allowed.
    if typical - WARM * math.log(middle / little) <= at1:
        raise Missing("an output on side 1 that is not taken as low there")
    part = Part(p, "other", "%s, isolator for I2C, %s, %s to %s, %s" % (
        p.number, "both wires both ways" if all(both.values()) else "the clock one way", words(p.limit("operating", "VCC1")[0]), words(p.limit("operating", "VCC1")[1]), case_name(p)))
    part.uses = ["passive"]
    part.color = "#202020"
    begins, turns = {}, {}
    for name, kind, pads in pins:
        side = name[-1]
        text = "" if kind == "ground" else part.absolute(name).strip()
        if kind == "power-in":
            least, most, page = p.limit("operating", name)
            draws = p.need("current_" + side, ("most", "typical"))
            text = "draws %s operating %s..%s %s" % (si(draws, "A"), least, most, text)
            part.limits.append(("operating", name, least, most, page))
            turns[side] = SWING * number(least) / 2
            begins[side] = p.value("lockout_rise_" + side)
            if begins[side] is None:
                begins[side] = 0.95 * number(least)
                part.estimate("That side %s works from %s on, a twentieth below its lowest supply, is an estimate." % (side, words(si(begins[side], "V"))))
            part.needs.append("need decoupling %s 100nF within 5mm" % name)
        elif kind != "ground":
            levels = {}
            for end, item, which in (("vih", "input_high", "least"), ("vil", "input_low", "most")):
                line = next((one for one in p.lines(item) if one.condition.get("pin") == name and getattr(one, which)), None)
                if not line and kind == "open-drain" and (side == "1" or both[name[:3]]):
                    raise Missing("%s of %s" % (item, name))
                if line:
                    value = getattr(line, which)
                    levels[end] = plain(number(value.split("x")[0])) if "x" in value else value
            words_ = "supply VCC%s" % side + "".join(" %s %s" % pair for pair in levels.items())
            top = p.limit("max", name)
            if kind == "open-drain":
                words_ += " drive %s" % si(number(low1.most) / much if side == "1" else ohms2, "ohm")
                if top[1]:
                    words_ += " max " + top[1]
                    part.limits.append(("max", name, "", top[1], top[2]))
            text = words_ + " " + text
        if side == "2" and kind != "ground":
            text = "against GND2 " + text
        part.pin(name, kind, pads, text.strip())

    # A diode through the middle of what side 1 leaves, and a transistor behind it that adds next to nothing.
    start = middle * math.exp(-typical / WARM)
    for side in "12":
        part.model += [
            "ldo wakes%s VCC%s on%s GND%s VCC%s volts 10V dropout_ohms 1ohm limit 10mA en_volts %s" % (side, side, side, side, side, si(begins[side], "V")),
            "resistor rests%s on%s GND%s ohms 100kohm" % (side, side, side),
            "ldo swings%s on%s gates%s GND%s on%s volts %s dropout_ohms 1ohm limit 10mA" % (side, side, side, side, side, si(2 * turns[side], "V")),
            "resistor empties%s gates%s GND%s ohms 100kohm" % (side, side, side),
            "load quiet%s VCC%s GND%s amps %s volts_min 1V" % (side, side, side, si(p.need("current_" + side), "A")),
        ]
    part.model += ["resistor half_a on2 at2 ohms " + si((1 - at2) * 1e5, "ohm"), "resistor half_b at2 GND2 ohms " + si(at2 * 1e5, "ohm"),
                   "ldo level on1 at1 GND1 on1 volts %s dropout_ohms 1ohm limit 1mA" % si(at1, "V"), "resistor holds at1 GND1 ohms 100kohm"]
    for wire in WIRES:
        for here, far in (("1", "2"), ("2", "1")):
            if far == "1" and not both[wire]:
                continue
            w = wire.lower() + far
            waits = si(there(p, far) / math.log(2) / LATE, "F")
            part.model += [
                "supply above_%s far_%s %s%s volts 10mV" % (w, w, wire, here),
                "opamp sees_%s at%s far_%s says_%s gates%s GND%s gain 10000 gbw 1e13 ohms 100ohm" % (w, here, w, w, far, far),
                "resistor late_%s says_%s gate_%s ohms %s" % (w, w, w, si(LATE, "ohm")),
                "capacitor waits_%s gate_%s GND%s farads %s" % (w, w, far, waits),
            ]
            if far == "1":
                part.model += ["diode keeps_%s %s1 x_%s is %s" % (w, wire, w, "%.3gA" % start), "resistor leaks_%s %s1 x_%s ohms 10Mohm" % (w, wire, w),
                               "nmos down_%s x_%s gate_%s GND1 vto %s kp %s rds 100mohm" % (w, w, w, si(turns[far], "V"), plain(STEEP))]
            else:
                part.model.append("nmos down_%s %s2 gate_%s GND2 vto %s kp %s rds %s" % (w, wire, w, si(turns[far], "V"), plain(STEEP), si(ohms2, "ohm")))
    part.notes.append("What side 2 pulls down stops on side 1 at some %s, above the %s below which side 1 is low itself: no side holds the other. An input that wants less than that for a low level does not see it, and two of side 1 at one bus do not hear each other." % (words(si(typical, "V")), words(si(at1, "V"))))
    part.notes.append("Side 2 leaves at %s the most that the document allows, %s." % (words(si(sink2, "A")), words(low2.most)))
    part.notes.append("Both edges come over after the mean of the two typical delays: %s to side 2 and %s to side 1. Without a supply on one side both let go." % (words(si(there(p, "2"), "s")), words(si(there(p, "1"), "s"))))
    if not low1.typical:
        part.estimate("The document has no typical voltage at side 1 while it is low: the middle of its ends is an estimate.")
    part.notes.append("Left out: the hysteresis of the inputs, the time that a side needs after its supply has come, the current it draws more while the bus runs, how all of it changes with the warmth, and what a steep edge between both sides does to it.")
    apart = p.value("isolation")
    if apart:
        part.notes.append("It was tested with %s between both sides for a minute. That is no voltage to work at, and nothing here checks the distance between them." % words(si(apart, "V", 4)))
    part.rate_as_read("watts", "theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jb")
    part.draw([one[0] for one in part.table])
    part.told = dict(both=both, typical=typical, least=number(low1.least), most=number(low1.most), little=little, much=much, at1=at1, at2=at2, ohms2=ohms2, late1=there(p, "1"), late2=there(p, "2"), top=number(p.limit("absolute", "VCC1")[1]), begins=begins)
    return part


def bench(names):
    """Each wire pulled down on each side, what comes over and that it goes away again; an edge; and one side without its supply."""
    if "signals" in names[0][1][0].told:
        return signal_isolator.bench(names)
    device, harness, steps, last = [], ["lift: BenchSupply", "lift.P -- FAR", "lift.N -- GND"], ["set lift.volts 0V"], 0
    apart = ["set lift.volts 30V"]
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            device += ["net A%s 5V" % n, "net B%s 3.3V" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.VCC1 -- A%s" % (n, n), "u%s.GND1 -- FAR" % n, "u%s.VCC2 -- B%s" % (n, n), "u%s.GND2 -- GND" % n]
            harness += [one for net, _ in (("A", 5), ("B", 3.3)) for one in ("%s%s: BenchSupply" % (net.lower(), n), "%s%s.P -- %s%s" % (net.lower(), n, net, n), "%s%s.N -- %s" % (net.lower(), n, {"A": "FAR", "B": "GND"}[net]))]
            apart += ["set a%s.volts 5V" % n, "set b%s.volts 3.3V" % n]
            steps += ["set a%s.volts 5V" % n, "set b%s.volts 3.3V" % n]
            now, pull = 1, {"1": 2.2e3, "2": 1e3}
            for wire in WIRES:
                for side, rail in (("1", "A"), ("2", "B")):
                    device += ["net %s%s_%s" % (wire, side, n), "u%s.%s%s -- %s%s_%s -- r%s%s%s: Res(%s) -- %s%s" % (n, wire, side, wire, side, n, wire.lower(), side, n, si(pull[side], "ohm"), rail, n)]
                    if side == "1" or t["both"][wire]:
                        harness += ["t%s%s%s: BenchLoad" % (wire.lower(), side, n), "t%s%s%s.P -- %s%s_%s" % (wire.lower(), side, n, wire, side, n), "t%s%s%s.N -- %s" % (wire.lower(), side, n, {"1": "FAR", "2": "GND"}[side])]
            see = lambda net, what, begin, end: steps.append("expect volts %s_%s %s from %sus to %sus" % (net, n, what, plain(begin, 9), plain(end, 9)))  # noqa: E731
            for wire in WIRES:
                see(wire + "1", "4.95V..", 500, 990)
                see(wire + "2", "3.26V..", 500, 990)
            fall = 3.3 * t["ohms2"] / (pull["2"] + t["ohms2"])
            low = {"1": "%s..%s" % (si(t["least"], "V"), si(t["most"], "V")), "2": "%s..%s" % (si(0.9 * fall, "V"), si(1.1 * fall, "V"))}
            high = {"1": "4.95V..", "2": "3.26V.."}
            for wire in WIRES:
                for side, far in (("1", "2"), ("2", "1")):
                    if side == "2" and not t["both"][wire]:
                        # What pulls the end that only gives does not come back.
                        continue
                    late, press = 1e6 * t["late" + far], "t%s%s%s" % (wire.lower(), side, n)
                    steps.append("at %dms set %s.shorted 1" % (now, press))
                    see(wire + far, high[far], 1e3 * now - 400, 1e3 * now + 0.4 * late)
                    see(wire + far, low[far], 1e3 * now + 2.5 * late, 1e3 * now + 990)
                    steps.append("at %dms set %s.shorted 0" % (now + 1, press))
                    # The pull-ups and what is at the wires take their time as well.
                    see(wire + far, high[far], 1e3 * now + 1003, 1e3 * now + 1590)
                    see(wire + side, high[side], 1e3 * now + 1003, 1e3 * now + 1590)
                    now += 2
            # Side 1 is held, and side 2 loses its supply, and then the other way round.
            steps += ["at %dms set tsda1%s.shorted 1" % (now, n), "at %dms set a%s.volts %s" % (now + 1, n, si(0.8 * t["begins"]["1"], "V"))]
            see("SDA2", low["2"], 1e3 * now + 100, 1e3 * now + 990)
            see("SDA2", high["2"], 1e3 * now + 1100, 1e3 * now + 1990)
            last = max(last, now + 2)
            # All of the first side stands 30 V above the second.
            aside = lambda net, what, begin, end: apart.append("expect volts %s_%s %s from %sus to %sus" % (net, n, what, begin, end))  # noqa: E731
            above = "%s..%s" % (si(30 + t["least"], "V", 5), si(30 + t["most"], "V", 5))
            for one, what, begin, end in (("SDA1", "34.95V..", 1500, 1990), ("SDA2", "3.26V..", 1500, 1990), ("SDA2", low["2"], 2100, 2990), ("SDA2", "3.26V..", 3010, 3990), ("SDA1", above, 4100, 4990), ("SDA1", "34.95V..", 5010, 6000)):
                aside(one, what, begin, end)
            apart += ["at 2ms set tsda1%s.shorted 1" % n, "at 3ms set tsda1%s.shorted 0" % n, "at 4ms set tsda2%s.shorted 1" % n, "at 5ms set tsda2%s.shorted 0" % n]
    text = "// Each wire pulled down on each side, and let go: what comes over, when, and that nothing stays; and side 1 without its supply.\n"
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\ndevice Test {\n    net GND ground\n    net FAR\n" % names[0][1][0].path
    text += "".join("    %s\n" % one for one in device) + "    harness {\n" + "".join("        %s\n" % one for one in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario comes-over for %dms {\n" % last + "".join("    %s\n" % one for one in steps) + "}\n"
    text += "\n// The ground of side 1 lies 30 V above that of side 2, and neither side knows of it.\nscenario apart for 6ms {\n" + "".join("    %s\n" % one for one in apart) + "}\n"
    first, t = names[0][1][0], names[0][1][0].told
    return {"main.nhl": text, "wrong/too-high.nhl": """// C004
// A tenth more than the supply of its side 1 bears.
use passive
use %s
use world/bench-supply

device Wrong {
    net MAIN %s
    net V5 5V
    net GND ground
    u: %s
    u.VCC1 -- MAIN
    u.GND1 -- GND
    u.VCC2 -- V5
    u.GND2 -- GND
%s    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
        five: BenchSupply
        five.P -- V5
        five.N -- GND
    }
    board { test-points none }
}
""" % (first.path, si(1.1 * t["top"], "V", 4), call(names[0][0], names[0][1], first), "".join("    V5 -- r%s%s: Res(4.7k) -- u.%s%s\n" % (w.lower(), s, w, s) for w in WIRES for s in "12"))}
