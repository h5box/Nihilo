"""Analog switches and multiplexers: one to three that choose among up to eight pins, together or each with an address of its own."""

import re
from case import case_name
from logic import at, level, line_through, points
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si

GROUP = "analog"
TITLE = "Analog switch"
CONTROLS = (("A0", "A1", "A2"), ("S0", "S1", "S2"), ("SEL1", "SEL2"), ("IN1", "IN2"), ("A", "B", "C"), ("SEL",), ("IN",), ("S",), ("C",))
ENABLES = ("EN", "OE", "E", "INH")
APART = (("SEL1", "SEL2"), ("IN1", "IN2"), ("A", "B", "C"))  # one for each switch
TIMES = ("", "", "2 times ", "3 times ")
SPREAD = (1000, 680, 470, 330, 220, 1500, 2200, 3300)  # ohm, one before each pin that it chooses
LOAD = 330.0  # ohm, from the common pin to ground


def chosen(p, names, many, ways):
    """([common pins], [[pin or None at each address] for each switch]) in the names of the package."""
    def of(text, what):
        if text == "-":
            return None
        name = p.named(text)
        if name not in names:
            raise Missing("%s: there is no pin %s" % (what, text))
        return name

    if p.text("chooses"):
        common = [of(one, "common") for one in re.split(r"[/ ]", p.text("common") or "")]
        # `NC/NO` is short for `NC1 NC2/NO1 NO2` where the pins are numbered by their switch.
        places = [["%s%d" % (place, k + 1) for k in range(many)] if many > 1 and place + "1" in names and place not in names else place.split()
                  for place in p.text("chooses").split("/")]
        table = [[of(one, "chooses") for one in place] for place in places]
        table = [place * many if place == [None] else place for place in table]
        if len(common) != many or any(len(place) != many for place in table):
            raise Missing("chooses and common: one pin for each of its switches")
        return common, [[place[k] for place in table] for k in range(many)]
    # Normally closed and normally open: with its control low, and high.
    tails = [""] if many == 1 else [str(k + 1) for k in range(many)]
    if ways == 2 and all(one + tail in names for tail in tails for one in ("NC", "NO", "COM")):
        return ["COM" + tail for tail in tails], [["NC" + tail, "NO" + tail] for tail in tails]
    raise Missing("chooses: which pin it takes at which address")


def supplies(p):
    """[(V, ohm)], three lines of its resistance, the lowest supply first."""
    found = {}
    for line in p.lines("on_ohms"):
        span, text = line.condition.get("vcc", "-"), line.typical or line.most
        if span == "-" or not text:
            continue
        # Between supplies of +-15 V there are 30 V.
        wide = 2 if span.startswith("±") else 1
        ends = [number(end if re.search("[A-Z]$", end) else end + "V") for end in span.removeprefix("±").split("..")]
        found.setdefault(wide * sum(ends) / len(ends), number(text))
    if not found:
        raise Missing("on_ohms with its vcc")
    volts = sorted(found)
    middle = volts[len(volts) // 2] if len(volts) > 2 else volts[-1]
    return [(v, found[v]) for v in (volts[0], middle, volts[-1])]


def resistance(points, volts):
    """What model/analog-switch has at this supply: straight lines over 1 / V through the lines of the table."""
    (low, first), (high, second) = points[:2] if volts <= points[1][0] else points[1:]
    value = second + (1 / volts - 1 / high) / (1 / low - 1 / high) * (first - second) if low < high else second
    return max(value, points[2][1] / 2)


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins(ENABLES)
    many, ways = int(p.need("switches")), int(p.need("ways"))
    if many not in (1, 2, 3) or ways > (2 if many == 3 else 8):
        raise Missing("a model for %d switches of %d ways" % (many, ways))
    renamed = []
    if many == 3:
        # The model has a control of each of three switches as A, B and C.
        pins, renamed = p.called(pins, A=("S1",), B=("S2",), C=("S3",))
    inputs = [name for name, kind, _ in pins if kind == "input"]
    enable = next((name for name in inputs if name in ENABLES), None)
    wanted = [name for name in inputs if name != enable]
    control = next((group for group in CONTROLS if set(wanted) and set(wanted) == set(group[:len(wanted)])), None)
    if not control:
        raise Missing("a model for these inputs: " + " ".join(inputs))
    control = control[:len(wanted)]
    apart = control in APART
    if (many == 3) != (control == ("A", "B", "C")):
        raise Missing("a model for %d switches with the inputs %s" % (many, " ".join(control)))
    names = {name: kind for name, kind, _ in pins}
    common, table = chosen(p, names, many, ways)
    if len(table[0]) != (2 if apart else 1 << len(control)) or (apart and many != len(control)):
        raise Missing("chooses: a pin for each address")
    power = [name for name, kind, _ in pins if kind == "power-in"]
    lower = next((name for name in power if re.search(r"-|EE|SS", p.raw[name].upper())), None)
    upper = [name for name in power if name != lower]
    if len(upper) != 1:
        raise Missing("a model for these supplies: " + " ".join(power))
    vcc = upper[0]
    signals = common + [name for each in table for name in each if name]
    strange = [name for name, kind, _ in pins if name not in signals + inputs + power and kind not in ("ground", "no-connect")]
    if strange or len(set(signals)) != len(signals):
        raise Missing("a use for the pin " + " ".join(strange or signals))

    least, top, page = p.limit("operating", vcc)
    if not least or not top:
        raise Missing("limits operating " + vcc)
    supply = (number(least), number(top))
    high, low = points(p, ["input_high"], "least", supply), points(p, ["input_low"], "most", supply)
    if not high or not low:
        raise Missing("input_high and input_low")
    vih, vil = line_through(high, True), line_through(low, False)
    ohms = supplies(p)
    on, gap = p.need("on_time", ("most", "typical")), p.value("break_time", ("least", "typical"))
    # Some documents have one time for the change from one address to the next, and how long nothing conducts in between.
    together = not p.lines("off_time") and gap is not None and gap < on
    off = on - gap if together else p.need("off_time", ("most", "typical"))
    quiet = p.value("supply_current", ("most", "typical"))
    if quiet is None:
        raise Missing("supply_current")

    # Without a ground of its own the package calls the lower supply that.
    foot = lower if any(kind == "ground" and name == "GND" for name, kind, _ in pins) else "GND"
    part = Part(p, "logic", "%s, %s1 of %d, %s, %s to %s, %s" % (p.number, TIMES[many], ways, words(si(ohms[-1][1], "ohm")), words(least), words(top), case_name(p)) if ways > 1 else
                "%s, %s that close, %s, %s to %s, %s" % (p.number, ("one switch", "two switches", "three switches")[many - 1], words(si(ohms[-1][1], "ohm")), words(least), words(top), case_name(p)))
    part.uses = ["passive", "model/analog-switch"]
    for i, (volts, value) in enumerate(ohms):
        part.extra += ["param volts_%d voltage %s" % (i + 1, si(volts, "V")), "param ron_%d resistance %s" % (i + 1, si(value, "ohm"))]
    part.extra += ["param on time " + si(on, "s"), "param off time " + si(off, "s"), "param quiet current " + si(quiet, "A")]
    if enable:
        active = p.text("enable_active")
        if active not in ("high", "low"):
            raise Missing("enable_active")
        part.extra.append("param enable number %d" % (active == "high"))
    leak = p.value("off_leakage", ("most", "typical"))
    apart_f, joined = p.value("off_capacitance"), p.value("on_capacitance")
    currents = [number(one.most or one.typical) for one in p.lines("input_current") if one.most or one.typical]
    for name, kind, pads in pins:
        if kind == "no-connect":
            part.pin(name, kind, pads)
            continue
        if kind == "ground" or name == lower:
            part.pin(foot if name == lower else name, "ground", pads)
            continue
        shown = "VCC" if name == vcc else name
        text = part.absolute(name, shown).strip()
        if name == vcc:
            text = "draws %s operating %s..%s %s" % (si(quiet, "A"), least, top, text)
            part.limits.append(("operating", "VCC", least, top, page))
        elif kind == "input":
            text = "supply VCC %s %s %s" % (level("vih", vih), level("vil", vil), text)
            if currents and max(currents) > 0:
                text += " leakage " + si(max(currents), "A")
            text += " required"
        else:
            if "over-supply" in text:
                text = "supply VCC " + text
            farads = joined - apart_f if name in common and joined and apart_f and joined > apart_f else apart_f
            text += (" capacitance " + si(farads, "F") if farads else "") + (" leakage " + si(leak, "A") if leak else "")
            carries, at_page = p.limit("max", name)[1:]
            if not carries:
                carries, at_page = p.limit("amps")[1:]
            if carries:
                text += " max " + carries
                part.limits.append(("max", name, "", carries, at_page))
        part.pin(shown, "analog" if name in signals else kind, pads, text)
    part.needs.append("need decoupling VCC 100nF within 5mm")
    for k, letter in zip(range(many), "xyz"):
        part.model += ["switch %s%d %s %s ron %s roff 1Gohm" % (letter, i, way, common[k], si(ohms[1][1], "ohm")) for i, way in enumerate(table[k]) if way]
    part.behavior = ['behavior "model/analog-switch/switch.c" { symbol analog_switch_model; supply VCC on %s off %s }' % (si(0.95 * supply[0], "V"), si(0.9 * supply[0], "V"))]
    part.notes += renamed
    places = "; ".join("%s: %s" % (common[k], ", ".join(way or "nothing" for way in table[k])) for k in range(many))
    part.notes.append("What it chooses at address 0, 1 and so on, %s." % places)
    typical = all(one.typical for one in p.lines("on_ohms"))
    part.notes.append("Its resistance is the %s one of the document over the whole range of the signal; between the supplies of the table it goes with 1 / V. Left out: that it goes with the signal, and the charge that it injects." % (
        "typical" if typical else "typical or, where there is none, the highest"))
    part.notes.append("The levels of its inputs are straight lines over the supply that lie inside what the document guarantees. Its times are the longest at the highest supply; at a lower one it is slower, here it is not.")
    if lower:
        part.notes.append("Its lower supply is at ground here, where the document allows it to be below.")
    if together:
        part.notes.append("The document has one time from address to address, %s: the old way opens %s before the new one closes." % (words(si(on, "s")), words(si(gap, "s"))))
    if on < off:
        part.notes.append("The document has it close after %s and open after %s: here the old way opens when the new one closes." % (words(si(on, "s")), words(si(off, "s"))))
    part.estimate("The voltage from which on it works, a twentieth below the lowest supply, is an estimate.")
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    if "theta-ja" in part.ratings:
        derived_watts(part)
    part.draw([one[0] for one in part.table])
    # A supply of the bench ends at 30 V.
    volts = min(ohms[-1][0], supply[1], 30.0)
    part.told = dict(common=common, table=table, control=control, apart=apart, enable=enable, active=p.text("enable_active"), volts=volts, ohms=resistance(ohms, volts), on=on, off=off, quiet=quiet,
                     vih=at(vih, volts), vil=at(vil, volts), leak=leak or 0.0, grounds=[foot if name == lower else name for name, kind, _ in pins if kind == "ground" or name == lower],
                     absolute=p.limit("absolute", vcc)[1])
    return part


def bench(names):
    """Every address: another resistor before each pin says at the common one which way conducts, and with how much of its own."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            volts, high, low = t["volts"], min(t["vih"] + 0.01, t["volts"]), max(t["vil"] - 0.01, 0.0)
            inputs = list(t["control"]) + ([t["enable"]] if t["enable"] else [])
            device += ["net V%s %s" % (n, si(volts, "V")), "u%s: %s" % (n, call(name, group, part)), "u%s.VCC -- V%s" % (n, n)] + ["u%s.%s -- GND" % (n, one) for one in dict.fromkeys(t["grounds"])]
            harness += ["v%s: BenchSupply" % n, "v%s.P -- V%s" % (n, n), "v%s.N -- GND" % n]
            steps.append("set v%s.volts %s" % (n, si(volts, "V", 4)))
            for one in inputs:
                net = "%s_%s" % (one, n)
                device += ["net " + net, "u%s.%s -- %s" % (n, one, net)]
                harness += ["c%s: BenchSupply" % net, "c%s.P -- %s" % (net, net), "c%s.N -- GND" % net]
                # Nothing is above the supply before that has come up.
                if one != t["enable"]:
                    steps.append("set c%s.volts 0V" % net)
            if t["enable"]:
                on_level, off_level = (high, low) if t["active"] == "high" else (low, high)
                steps.append("set c%s_%s.volts %s" % (t["enable"], n, si(on_level, "V", 4)))
            # Above 12 V so small resistors would get too warm.
            times = 10 if volts > 12 else 1
            for k, common in enumerate(t["common"]):
                device += ["net O%s_%d" % (n, k + 1), "u%s.%s -- O%s_%d -- l%s_%d: Res(%s) -- GND" % (n, common, n, k + 1, n, k + 1, si(times * LOAD, "ohm"))]
                device += ["V%s -- r%s_%d%d: Res(%s) -- u%s.%s" % (n, n, k, j, si(times * SPREAD[j], "ohm"), n, way) for j, way in enumerate(t["table"][k]) if way]

            def seen(k, j):
                if j is None or not t["table"][k][j]:
                    # What leaks through all that are open.
                    return "..%s" % si(0.002 + 8 * times * LOAD * t["leak"], "V")
                want = volts * times * LOAD / (times * LOAD + times * SPREAD[j] + t["ohms"])
                room = 0.001 * volts + 8 * times * LOAD * t["leak"]
                return "%s..%s" % (si(want - room, "V", 5), si(want + room, "V", 5))

            places = len(t["table"][0])
            order = list(range(places)) + [0] * max(1, len(t["common"]) - 1 if t["apart"] else 1)
            for step, j in enumerate(order):
                begin = step + 1
                if t["apart"]:
                    # Each on its own: the second is one step behind, the third two.
                    of = [order[step - k] if step >= k else 0 for k in range(len(t["common"]))]
                    steps += ["at %dms set c%s_%s.volts %s" % (begin, one, n, si(high if place else low, "V", 4)) for one, place in zip(t["control"], of)]
                else:
                    of = [j] * len(t["common"])
                    steps += ["at %dms set c%s_%s.volts %s" % (begin, one, n, si(high if j >> bit & 1 else low, "V", 4)) for bit, one in enumerate(t["control"])]
                steps += ["expect volts O%s_%d %s from %d.1ms to %d.9ms" % (n, k + 1, seen(k, place), begin, begin) for k, place in enumerate(of)]
            end = len(order) + 1
            if t["enable"]:
                steps.append("at %dms set c%s_%s.volts %s" % (end, t["enable"], n, si(off_level, "V", 4)))
                steps += ["expect volts O%s_%d %s from %d.1ms to %d.9ms" % (n, k + 1, seen(k, None), end, end) for k in range(len(t["common"]))]
                end += 1
            last = max(last, end)
    text = "// Every address, with inputs 10 mV beyond their levels.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario chooses for %dms {\n" % last + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    if names[0][1][0].told["absolute"]:
        files["wrong/too-high.nhl"] = too_high(names[0][0], names[0][1])
    return files


def too_high(name, group):
    part, t = group[0], group[0].told
    volts = 1.1 * number(t["absolute"])
    ties = list(dict.fromkeys(t["grounds"])) + list(t["control"]) + ([t["enable"]] if t["enable"] else [])
    return """// C004
// A tenth more than its supply pin bears.
use passive
use %s
use world/bench-supply

device Wrong {
    net MAIN %s
    net GND ground
    u: %s
    u.VCC -- MAIN
%s    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
""" % (part.path, si(volts, "V", 4), call(name, group, part), "".join("    u.%s -- GND\n" % one for one in ties))
