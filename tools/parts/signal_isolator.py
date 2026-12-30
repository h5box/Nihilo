"""Isolators for signals that go one way each. An input is held against half of its supply there, and moves two transistors on the other
side after the delay of the table. The inputs stand at the ground of their side, the outputs at that of theirs."""

import math
from case import case_name
from logic_coupler import LATE, STEEP
from package import Part, call, words
from sheet import Missing, Product, number, plain, si

TURNS = 1.0  # V at the gate of an output transistor
OFFSET = "10mV"  # by which an input lies higher, so that one without a supply and a signal counts as high


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    of = {kind: [name for name, found, _ in pins if found == kind] for kind in ("power-in", "ground", "input", "output")}
    if len(of["power-in"]) != 2 or len(of["ground"]) != 2:
        raise Missing("two supplies and two grounds")
    stands = {one.condition.get("pin"): one.typical for one in p.lines("counts_from")}
    for name in of["input"] + of["output"]:
        if stands.get(name) not in of["power-in"]:
            raise Missing("counts_from of %s, one of its two supplies" % name)
    ground = dict(zip(of["power-in"], of["ground"]))
    pairs = [(name, name.replace("I", "O", 1)) for name in of["input"]]
    if sorted(out for _, out in pairs) != sorted(of["output"]) or any(stands[a] == stands[b] for a, b in pairs):
        raise Missing("an output on the other side for each input, with O in its name for I")
    ways = [sum(stands[name] == supply for name, _ in pairs) for supply in of["power-in"]]
    if [p.need("forward"), p.need("back"), p.need("both_ways")] != ways + [0]:
        raise Missing("forward, back and both_ways that go with pins.csv")
    if p.text("rest_level") != "high":
        raise Missing("a model for outputs that are not high while the other side has no supply")

    def loaded(item):
        line = next((one for one in p.lines(item) if one.typical), None)
        if not line:
            raise Missing(item + ", typical, with the current at which it was measured")
        return number(line.typical), number(line.condition.get("isink") or line.condition["isource"])

    (low, sinks), (high, gives) = loaded("output_low_loaded"), loaded("output_high_loaded")
    delay = next(iter(p.lines("delay")), None)
    if not delay or not (delay.typical or delay.least and delay.most):
        raise Missing("delay, typical or both ends")
    late = number(delay.typical) if delay.typical else (number(delay.least) + number(delay.most)) / 2
    rate = next((one.most or one.least for one in p.lines("data_rate")), None)
    if not rate:
        raise Missing("data_rate")
    part = Part(p, "other", "%s, isolator for %s, up to %s Mbit/s, %s to %s, %s" % (
        p.number, " and ".join("%d %s" % (n, way) for n, way in zip(ways, ("signals there" if ways[0] > 1 else "signal there", "back")) if n), plain(number(rate) / 1e6), words(p.limit("operating", of["power-in"][0])[0]), words(p.limit("operating", of["power-in"][0])[1]), case_name(p)))
    part.uses = ["passive"]
    part.color = "#202020"
    starts = {}
    for name, kind, pads in pins:
        text = "" if kind == "ground" else part.absolute(name).strip()
        if kind == "power-in":
            least, most, page = p.limit("operating", name)
            side = of["power-in"].index(name) + 1
            starts[name] = 0.95 * number(least)
            text = "draws %s operating %s..%s %s" % (si(p.need("current_%d" % side, ("most", "typical")), "A"), least, most, text)
            part.limits.append(("operating", name, least, most, page))
            part.needs.append("need decoupling %s 100nF within 5mm" % name)
        elif kind == "input":
            levels = []
            for end, item, which in (("vih", "input_high", "least"), ("vil", "input_low", "most")):
                line = next((one for one in p.lines(item) if one.condition.get("pin") == name and getattr(one, which)), None)
                if not line or "x" not in getattr(line, which):
                    raise Missing("%s of %s, as a share of its supply" % (item, name))
                levels.append("%s %s" % (end, plain(number(getattr(line, which).split("x")[0]))))
            text = "supply %s %s required %s" % (stands[name], " ".join(levels), text)
        elif kind == "output":
            text = "supply %s drive %s" % (stands[name], si(low / sinks, "ohm")) + (" max %s " % p.limit("max", name)[1] if p.limit("max", name)[1] else " ") + text
            if p.limit("max", name)[1]:
                part.limits.append(("max", name, "", p.limit("max", name)[1], p.limit("max", name)[2]))
        if kind != "ground" and ground[stands.get(name, name)] != of["ground"][0]:
            text = "against %s %s" % (ground[stands.get(name, name)], text)
        part.pin(name, kind, pads, text.strip())
    part.estimate("The document does not say from which supply on a side works: a twentieth below the lowest that it is made for is an estimate.")
    for i, supply in enumerate(of["power-in"]):
        far = ground[supply]
        part.model += [
            "ldo wakes%d %s on%d %s %s volts 10V dropout_ohms 1ohm limit 10mA en_volts %s" % (i + 1, supply, i + 1, far, supply, si(starts[supply], "V")),
            "resistor half_a%d on%d at%d ohms 50kohm" % (i + 1, i + 1, i + 1),
            "resistor half_b%d at%d %s ohms 50kohm" % (i + 1, i + 1, far),
            "load quiet%d %s %s amps %s volts_min 1V" % (i + 1, supply, far, si(p.need("current_%d" % (i + 1)), "A")),
        ]
    for name, out in pairs:
        w, here, there = name.lower(), of["power-in"].index(stands[name]) + 1, stands[out]
        far, on = ground[there], of["power-in"].index(there) + 1
        part.model += [
            "supply above_%s far_%s %s volts %s" % (w, w, name, OFFSET),
            "opamp sees_%s at%d far_%s says_%s on%d %s gain 10000 gbw 1e13 ohms 100ohm" % (w, here, w, w, on, far),
            "resistor late_%s says_%s gate_%s ohms %s" % (w, w, w, si(LATE, "ohm")),
            "capacitor waits_%s gate_%s %s farads %s" % (w, w, far, si(late / math.log(2) / LATE, "F")),
            "pmos up_%s %s gate_%s on%d vto %s kp %s rds %s" % (w, out, w, on, si(TURNS, "V"), plain(STEEP), si(max(high / gives - 1, 1), "ohm")),
            "nmos down_%s %s gate_%s %s vto %s kp %s rds %s" % (w, out, w, far, si(TURNS, "V"), plain(STEEP), si(low / sinks, "ohm")),
        ]
    part.notes.append("Both edges come over after %s%s. A side without its supply lets go of its outputs, and the outputs of the other side are high then." % (words(si(late, "s")), "" if delay.typical else ", the middle between the shortest and the longest delay of the document"))
    part.notes.append("Left out: that the two edges take unlike times, the current it draws more with every edge, that an output is right again only 1 us after a supply has come back, how all of it changes with the warmth, and what a steep edge between both sides does to it.")
    apart = p.value("isolation")
    if apart:
        part.notes.append("It was tested with %s between both sides for a minute. That is no voltage to work at, and nothing here checks the distance between them." % words(si(apart, "V", 4)))
    part.rate_as_read("watts", "theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jb", "theta_jc_bottom")
    part.draw([one[0] for one in part.table])
    part.told = dict(signals=True, pairs=pairs, stands=stands, supplies=of["power-in"], grounds=of["ground"], late=late, down=low / sinks, up=max(high / gives, 2), top=number(p.limit("absolute", of["power-in"][0])[1]), starts=starts)
    return part


def bench(names):
    """Each signal up and down, when it comes over, what an output keeps with a load, and high outputs while the other side is dead."""
    device, harness, steps, apart, last = [], ["lift: BenchSupply", "lift.P -- FAR", "lift.N -- GND"], ["set lift.volts 0V"], ["set lift.volts 30V"], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            rails = {t["supplies"][0]: ("A" + n, "FAR", 5.0), t["supplies"][1]: ("B" + n, "GND", 3.3)}
            device += ["net A%s 5V" % n, "net B%s 3.3V" % n, "u%s: %s" % (n, call(name, group, part))]
            for supply, near in zip(t["supplies"], t["grounds"]):
                net, foot, volts = rails[supply]
                device += ["u%s.%s -- %s" % (n, supply, net), "u%s.%s -- %s" % (n, near, foot)]
                harness += ["%s: BenchSupply" % net.lower(), "%s.P -- %s" % (net.lower(), net), "%s.N -- %s" % (net.lower(), foot)]
                steps.append("set %s.volts %s" % (net.lower(), si(volts, "V")))
                apart.append(steps[-1])
            now = 1
            for k, (here, out) in enumerate(t["pairs"]):
                _, foot, volts = rails[t["stands"][here]]
                net, far, there = rails[t["stands"][out]]
                push, pull, seen = "s%s%d" % (n, k), "l%s%d" % (n, k), "O%s%d" % (n, k)
                device += ["net I%s%d" % (n, k), "net %s" % seen, "net L%s%d" % (n, k), "u%s.%s -- I%s%d" % (n, here, n, k), "u%s.%s -- %s -- r%s%d: Res(1k) -- L%s%d" % (n, out, seen, n, k, n, k)]
                harness += ["%s: BenchSupply" % push, "%s.P -- I%s%d" % (push, n, k), "%s.N -- %s" % (push, foot), "%s: BenchSupply" % pull, "%s.P -- L%s%d" % (pull, n, k), "%s.N -- %s" % (pull, far)]
                fall, sag = there * t["down"] / (1e3 + t["down"]), there * t["up"] / (1e3 + t["up"])
                low = "%s..%s" % (si(0.95 * fall, "V", 4), si(1.05 * fall, "V", 4))
                full = "%s.." % si(0.998 * there, "V", 4)
                weak = "%s..%s" % (si(there - 1.05 * sag, "V", 4), si(there - 0.95 * sag, "V", 4))
                late = 1e6 * t["late"]
                see = lambda what, begin, end: steps.append("expect volts %s %s from %sus to %sus" % (seen, what, plain(begin, 9), plain(end, 9)))  # noqa: E731
                steps += ["set %s.volts 0V" % push, "set %s.volts %s" % (pull, si(there, "V"))]
                see(low, 500 if k == 0 else 1e3 * now - 500, 1e3 * now - 1)
                steps.append("at %dms set %s.volts %s" % (now, push, si(volts, "V")))
                see(low, 1e3 * now, 1e3 * now + 0.2 * late)
                see(full, 1e3 * now + 1 + 3 * late, 1e3 * now + 990)
                steps.append("at %dms set %s.volts 0V" % (now + 1, pull))
                see(weak, 1e3 * now + 1010, 1e3 * now + 1990)
                steps += ["at %dms set %s.volts %s" % (now + 2, pull, si(there, "V")), "at %sms set %s.volts 0V" % (plain(now + 2.5), push)]
                see(full, 1e3 * now + 2010, 1e3 * now + 2500)
                see(low, 1e3 * now + 2501 + 3 * late, 1e3 * now + 2990)
                # The side of the input loses its supply, and that of the output keeps it.
                dead = rails[t["stands"][here]][0].lower()
                # What pulls at the outputs of a dead side would feed it through them.
                beside = ["l%s%d" % (n, j) for j, (_, other) in enumerate(t["pairs"]) if t["stands"][other] == t["stands"][here]]
                steps += ["at %dms set %s.volts 0V" % (now + 3, one) for one in beside]
                steps.append("at %dms set %s.volts %s" % (now + 3, dead, si(0.5 * t["starts"][t["stands"][here]], "V")))
                see("%s.." % si(0.998 * there, "V", 4), 1e3 * now + 3100, 1e3 * now + 3990)
                steps.append("at %dms set %s.volts %s" % (now + 4, dead, si(volts, "V")))
                steps += ["at %dms set %s.volts %s" % (now + 4, one, si(volts, "V")) for one in beside]
                now += 5
                lifted = 30 if far == "FAR" else 0
                apart += ["set %s.volts %s" % (push, si(volts, "V")), "set %s.volts %s" % (pull, si(there, "V")), "at 2ms set %s.volts 0V" % push,
                          "expect volts %s %s.. from 1.5ms to 1.99ms" % (seen, si(lifted + 0.998 * there, "V", 5)),
                          "expect volts %s %s..%s from 2.1ms to 3ms" % (seen, si(lifted + 0.95 * fall, "V", 5), si(lifted + 1.05 * fall, "V", 5))]
            last = max(last, now)
    text = "// Each signal up and down: when it comes over, what its output keeps with 1 kohm, and that it is high while the other side has no supply.\n"
    text += "use passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n    net FAR\n" % names[0][1][0].path
    text += "".join("    %s\n" % one for one in device) + "    harness {\n" + "".join("        %s\n" % one for one in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario comes-over for %dms {\n" % last + "".join("    %s\n" % one for one in steps) + "}\n"
    text += "\n// The ground of side 1 lies 30 V above that of side 2, and neither side knows of it.\nscenario apart for 3ms {\n" + "".join("    %s\n" % one for one in apart) + "}\n"
    first, t = names[0][1][0], names[0][1][0].told
    lines = "".join("    u.%s -- %s\n" % one for one in list(zip(t["supplies"], ("MAIN", "V5"))) + [(foot, "GND") for foot in t["grounds"]] + [(here, "GND") for here, _ in t["pairs"]])
    lines += "".join("    u.%s -- r%d: Res(10k) -- GND\n" % (out, k) for k, (_, out) in enumerate(t["pairs"]))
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
""" % (first.path, si(1.1 * t["top"], "V", 4), call(names[0][0], names[0][1], first), lines)}
