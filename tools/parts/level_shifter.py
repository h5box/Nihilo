"""Signals between two supplies, on the models of logic/translator: with a pin for the direction and strong outputs, or with weak ones
that find it out by themselves."""

import re

import pass_gate
from case import case_name
from logic import at, level, line_through, points, reach as span_of
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si

GROUP = "logic"
TITLE = "Level shifter"
PUSH = 50.0  # ohm, of a weak buffer while a line changes
LATER = 1e-6  # s, until it is at work, or no more


class Side:
    """What the tables say of the pins of one side."""

    def __init__(self, p, names):
        self.p, self.names = p, names

    def lines(self, item):
        return [line for line in self.p.lines(item) if line.condition.get("pin", "-") in self.names + ["-"]]


def pairs(names):
    """[(A, B)]: A and B, or A1 B1 and so on, as the models have them."""
    ports = sorted(name for name in names if re.fullmatch("[AB][0-9]?", name))
    a = [name for name in ports if name[0] == "A"]
    if not a or ports != a + ["B" + name[1:] for name in a]:
        raise Missing("a model for these lines: " + " ".join(ports or names))
    return [(name, "B" + name[1:]) for name in a]


def timed(p):
    """Four supplies, the lowest first, with the time a signal takes at each: the lines of the table, and the last one again."""
    found = {}
    for line in p.lines("delay"):
        span = span_of(line.condition.get("vcc", "-"))
        if span and (line.typical or line.most):
            found[sum(span) / 2] = number(line.typical or line.most)
            wide = span
    if not found:
        raise Missing("delay with its vcc")
    if len(found) == 1:
        found = dict.fromkeys(wide if wide[0] < wide[1] else (0.9 * wide[0], wide[1]), *found.values())
    times = sorted(found.items())
    if len(times) > 4:
        times = times[:1] + times[-3:]
    return times + times[-1:] * (4 - len(times))


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins(("OE", "DIR"))
    # A transceiver is among the gates: one supply for both sides, and what a gate is asked.
    single = sheet.family == "logic"
    if single and (p.text("function"), p.text("output")) != ("buffer", "three-state"):
        raise Missing("a model for pins that are input and output in turn, of anything but a buffer that lets go")
    way, drives = ("pin", "strong") if single else (p.text("direction"), p.text("drives"))
    if (way, drives) == ("auto", "pass") and p.lines("threshold"):
        return pass_gate.build(p, pins)
    if (way, drives) not in (("pin", "strong"), ("auto", "weak")):
        raise Missing("a model for the direction `%s` with outputs that are `%s`: it knows pin with strong, and auto with weak" % (way, drives))
    strong = drives == "strong"
    names = {name: kind for name, kind, _ in pins if kind != "no-connect"}
    lines = pairs([name for name, kind in names.items() if kind in ("bidir", "analog")])
    controls = [name for name, kind in names.items() if kind == "input"]
    if set(controls) - {"DIR", "OE"} or ("DIR" in controls) != strong or len(lines) != p.need("gates" if single else "lines"):
        raise Missing("a model for these inputs: " + " ".join(controls))
    if len(lines) not in ((1, 2, 4, 7, 8) if strong else (1, 2, 4, 8)):
        raise Missing("a model for %d lines" % len(lines))
    supplies = {"A": "VCC", "B": "VCC"} if single else {"A": "VCCA", "B": "VCCB"}
    if any(name not in names for name in supplies.values()):
        raise Missing("a model for supplies that are not " + " and ".join(sorted(set(supplies.values()))))
    if strong and p.text("direction_high") != "a-to-b":
        raise Missing("direction_high: a model for `%s`, it knows a-to-b" % p.text("direction_high"))
    active = "low" if strong else "high"
    if "OE" in controls and p.text("enable_level" if single else "enable_active") != active:
        raise Missing("enable_active: a model for `%s`, here it knows %s" % (p.text("enable_level" if single else "enable_active"), active))

    reach, vih, vil, drive, cells = {}, {}, {}, {}, {}
    for side in "AB":
        vcc = supplies[side]
        least, top, page = p.limit("operating", vcc)
        if not least or not top:
            raise Missing("limits operating " + vcc)
        reach[side] = (least, top, page)
        supply = (number(least), number(top))
        own = Side(p, [p.raw[pair["AB".index(side)]] for pair in lines])
        high, low = points(own, ["input_high"], "least", supply), points(own, ["input_low"], "most", supply)
        if not high or not low:
            raise Missing("input_high and input_low of its side " + side)
        vih[side], vil[side] = line_through(high, True), line_through(low, False)
        if strong:
            sinks = [(number(one.condition["isink"]), number(one.most or one.typical)) for one in own.lines("output_low") if one.condition.get("isink", "-") != "-" and (one.most or one.typical)]
            if not sinks:
                raise Missing("output_low with its isink, of its side " + side)
            amps, volts = max(sinks)
            drive[side] = volts / amps
            cells[side] = " drive %s" % si(drive[side], "ohm")
        else:
            hold = p.need("hold_ohms")
            drive[side] = hold
            cells[side] = " drive %s pull %s" % (si(PUSH, "ohm"), si(hold, "ohm"))
    delay = p.need("delay", ("most", "typical"))
    draws = [p.value("supply_current" if single else "supply_current_" + side, ("most", "typical")) for side in "ab"]
    if None in draws:
        raise Missing("supply_current" if single else "supply_current_a and supply_current_b")
    more = (p.value("supply_current_step", ("typical", "most")) or 0.0) * (len(lines) + len(controls)) if single else 0.0
    many = len(lines)
    span = " and ".join("%s to %s" % tuple(words(one) for one in reach[side][:2]) for side in ("A" if single else "AB"))
    part = Part(p, "logic", "%s, %s, %s, %s, %s" % (p.number, "one line" if many == 1 else "%d lines" % many, "a pin says the direction" if strong else "between outputs, it finds the direction by itself", span, case_name(p)))
    part.uses = ["passive", "logic/translator"]
    if single:
        times = timed(p)
        part.extra = ["param volts_%d voltage %s" % (i + 1, si(v, "V")) for i, (v, _) in enumerate(times)] + ["param delay_%d time %s" % (i + 1, si(t, "s")) for i, (_, t) in enumerate(times)] + ["param input_slow time 0ns", "param on number 1", "param off number 1"]
        part.estimate("That it changes its direction in the time in which a signal comes through is an estimate.")
        if more:
            part.notes.append("Left out of the simulation: the current that an input takes which is high, but well below the supply. The supply is planned for %s with all of them so." % words(si(draws[0] + more, "A")))
    elif strong:
        # The model has four supplies with a time for each; the table has one time.
        low, high = min(number(reach[side][0]) for side in "AB"), max(number(reach[side][1]) for side in "AB")
        part.extra = ["param volts_%d voltage %s" % (i + 1, si(low + (high - low) * i / 3, "V")) for i in range(4)] + ["param delay_%d time %s" % (i + 1, si(delay, "s")) for i in range(4)] + ["param input_slow time 0ns", "param on number 1", "param off number 1"]
        part.notes.append("The delay is the longest of the document at the highest supplies; at lower ones it is slower, here it is not.")
        part.estimate("That it changes its direction in the time in which a signal comes through is an estimate.")
    else:
        part.extra += ["param delay time " + si(delay, "s"), "param on time " + si(LATER, "s"), "param off time " + si(LATER, "s")]
        part.estimate("The times from OE, %s, and the resistance of the push while a line changes, %s, are estimates: the tables do not ask for them." % (words(si(LATER, "s")), words(si(PUSH, "ohm"))))
        part.notes.append("Its outputs hold a line with %s and give way to whoever drives it: nothing for open drains, nor for pull-ups much below 50 kohm." % words(si(p.need("hold_ohms"), "ohm")))
    part.extra.append("param quiet current " + si(max(draws), "A"))
    farads = p.value("input_capacitance")
    leaks = [number(one.most or one.typical) for one in p.lines("input_current") if one.most or one.typical]
    tail = (" capacitance " + si(farads, "F") if farads else "") + (" leakage " + si(max(leaks), "A") if leaks and max(leaks) > 0 else "")
    sides = {name: side for pair in lines for name, side in zip(pair, "AB")}
    for name, kind, pads in pins:
        if kind == "no-connect" or kind == "ground":
            part.pin(name, kind, pads)
            continue
        text = part.absolute(name).strip()
        if kind == "power-in":
            side = "A" if single else name[-1]
            least, top, page = reach[side]
            text = "draws %s operating %s..%s %s" % (si(draws["AB".index(side)] + more, "A"), least, top, text)
            part.limits.append(("operating", name, least, top, page))
        elif name in sides:
            side = sides[name]
            text = "supply %s %s %s %s%s%s" % (supplies[side], level("vih", vih[side]), level("vil", vil[side]), text, cells[side], tail)
            carries, page = p.limit("max", name)[1:]
            if not carries:
                carries, page = p.limit("amps")[1:]
            if carries and not strong:
                # Whoever drives the line overcomes what holds it with more than that.
                part.notes.append("Its levels hold as long as no more than %s is taken from an output." % words(carries))
            elif carries:
                text += " max " + carries
                part.limits.append(("max", name, "", carries, page))
        else:
            own = Side(p, [p.raw[name]])
            supply = tuple(number(one) for one in reach["A"][:2])
            high, low = points(own, ["input_high"], "least", supply), points(own, ["input_low"], "most", supply)
            if not high or not low:
                raise Missing("input_high and input_low of " + p.raw[name])
            text = "supply %s %s %s %s%s required" % (supplies["A"], level("vih", line_through(high, True)), level("vil", line_through(low, False)), text, tail)
        part.pin(name, kind if name not in sides else "bidir", pads, text)
    part.needs += ["need decoupling %s 100nF within 5mm" % name for name in sorted(set(supplies.values()))]
    begins = number(reach["A"][0])
    part.behavior = ['behavior "logic/translator/%s" { symbol %s; supply %s on %s off %s }' % (
        *(("transceiver.c", "transceiver_model") if strong else ("weak_buffer.c", "weak_buffer")), supplies["A"], si(0.92 * begins, "V"), si(0.8 * begins, "V"))]
    part.notes.append("The levels of its inputs are straight lines over the supply that lie inside what the document guarantees.")
    part.estimate("The supply at which it begins to work is an estimate, 0.92 times the lowest%s." % ("" if single else " at VCCA and 1.5 V at VCCB"))
    if not strong and p.text("supply_order") == "a-below-b":
        part.notes.append("VCCA may not be above VCCB for longer than it takes to rise: the model says so.")
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    if "theta-ja" in part.ratings:
        derived_watts(part)
    part.draw([one[0] for one in part.table])
    volts = {"A": min(number(reach["A"][1]), max(5.0 if single else 3.3, 1.1 * number(reach["A"][0]))), "B": min(number(reach["B"][1]), 5.0)}
    if single:
        part.bench = bench
    part.told = dict(supplies=supplies, lines=lines, strong=strong, enable="OE" in controls, active=active, volts=volts, drive=drive, delay=delay, vih={s: at(vih[s], volts[s]) for s in "AB"}, vil={s: at(vil[s], volts[s]) for s in "AB"},
                     grounds=[name for name, kind, _ in pins if kind == "ground"], absolute=p.limit("absolute", supplies["A"])[1])
    return part


def bench(names):
    """One piece for each direction: inputs 10 mV beyond their levels, and a resistor that pulls each output the other way."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            strong, volts = t["strong"], t["volts"]
            load = 1000.0 if strong else 1e5
            nets = ["VA" + n, "VB" + n] + (["E" + n] if t["enable"] else [])
            device += ["net VA%s %s" % (n, si(volts["A"], "V")), "net VB%s %s" % (n, si(volts["B"], "V"))] + (["net E" + n] if t["enable"] else [])
            steps += ["set sVA%s.volts %s" % (n, si(volts["A"], "V")), "set sVB%s.volts %s" % (n, si(volts["B"], "V"))]
            if t["enable"]:
                work, rest = (volts["A"], 0.0) if t["active"] == "high" else (0.0, volts["A"])
                steps += ["set sE%s.volts %s" % (n, si(work, "V")), "at 5ms set sE%s.volts %s" % (n, si(rest, "V"))]
            for a in "AB":
                b = "BA"["AB".index(a)]
                u, i_net, l_net = "u%s%s" % (a.lower(), n), "I%s%s" % (a, n), "L%s%s" % (a, n)
                nets += [i_net, l_net]
                device += ["net " + i_net, "net " + l_net, "%s: %s" % (u, call(name, group, part)), *("%s.%s -- V%s%s" % (u, name, side, n) for name, side in {t["supplies"][s]: s for s in "AB"}.items())] + ["%s.%s -- GND" % (u, one) for one in t["grounds"]]
                if strong:
                    device.append("%s.DIR -- %s" % (u, "VA" + n if a == "A" else "GND"))
                if t["enable"]:
                    device.append("%s.OE -- E%s" % (u, n))
                outs = []
                for k, pair in enumerate(t["lines"]):
                    into, out = pair if a == "A" else pair[::-1]
                    net = "O%s%s_%d" % (a, n, k + 1)
                    outs.append(net)
                    device += ["net " + net, "%s.%s -- %s" % (u, into, i_net), "%s.%s -- %s -- r%s: Res(%s) -- %s" % (u, out, net, net, si(load, "ohm"), l_net)]
                top, ohms = volts[b], t["drive"][b]
                high, low = min(t["vih"][a] + 0.01, volts[a]), max(t["vil"][a] - 0.01, 0.0)
                # Some microamperes leak where a weak one holds with some kiloohms.
                room = 0.004 * top + (0.0 if strong else 0.03)
                up, down = top * load / (load + ohms), top * ohms / (load + ohms)
                high_seen, low_seen = "%s..%s" % (si(up - room, "V", 4), si(up + room, "V", 4)), "%s..%s" % (si(max(down - room, 0.0), "V", 4), si(down + room, "V", 4))
                steps += ["set s%s.volts %s" % (i_net, si(high, "V", 4)), "set s%s.volts 0V" % l_net]
                for begin, into, against in ((2, low, top), (3, high, 0.0), (4, low, top)):
                    steps += ["at %dms set s%s.volts %s" % (begin, i_net, si(into, "V", 4)), "at %d.1ms set s%s.volts %s" % (begin, l_net, si(against, "V", 4))]
                for net in outs:
                    steps += ["expect volts %s %s from %s to %s" % (net, seen, begin, end) for seen, begin, end in (
                        (high_seen, "1ms", "2ms"), (low_seen, "2.2ms", "3ms"), (high_seen, "3.2ms", "4ms"), (low_seen, "4.2ms", "5ms"))]
                    if t["enable"]:
                        steps.append("expect volts %s %s.. from 5.2ms" % (net, si(0.98 * top - (0.0 if strong else 0.3), "V", 4)))
            harness += [one for net in nets for one in ("s%s: BenchSupply" % net, "s%s.P -- %s" % (net, net), "s%s.N -- GND" % net)]
    text = "// One piece for each direction, with inputs 10 mV beyond their levels and outputs that something pulls the other way.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario shifts for 7ms {\n" + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    if names[0][1][0].told["absolute"]:
        files["wrong/too-high.nhl"] = too_high(names[0][0], names[0][1])
    return files


def too_high(name, group):
    part, t = group[0], group[0].told
    volts = 1.1 * number(t["absolute"])
    ties = t["grounds"] + [a for a, _ in t["lines"]] + (["DIR"] if t["strong"] else []) + (["OE"] if t["enable"] else [])
    if t["strong"]:
        ties += [b for _, b in t["lines"]]
        ties = [one for one in ties if not one.startswith("A")]
    return """// C004
// A tenth more than its supply pin bears.
use passive
use %s
use world/bench-supply

device Wrong {
    net MAIN %s
    net GND ground
    u: %s
%s%s    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
""" % (part.path, si(volts, "V", 4), call(name, group, part), "".join("    u.%s -- MAIN\n" % one for one in sorted(set(t["supplies"].values()))), "".join("    u.%s -- GND\n" % one for one in ties))
