"""Lamps of several colours in one case, with one end in common or with both ends of each at a pin."""

from case import case_name, mm
from diode import fit
import led
from package import Part, call, words
from sheet import Missing, Product, number, plain, si

GROUP = "led"
TITLE = "Light-emitting diodes of several colours"
COLOURS = {"R": "red", "G": "green", "B": "blue", "Y": "yellow", "O": "orange", "W": "white"}


def lamps(names):
    """[(colour, its anode, its cathode)], from pins such as A R G B, K G R, or RA RK GA GK."""
    single = [name for name in names if name in COLOURS]
    if len(single) > 1 and sorted(names) == sorted(single + ["A"]):
        return [(COLOURS[name], "A", name) for name in single]
    if len(single) > 1 and sorted(names) == sorted(single + ["K"]):
        return [(COLOURS[name], name, "K") for name in single]
    pairs = [name[0] for name in names if len(name) == 2 and name[0] in COLOURS and name[1] == "A"]
    if len(pairs) > 1 and sorted(names) == sorted([one + end for one in pairs for end in "AK"]):
        return [(COLOURS[one], one + "A", one + "K") for one in pairs]
    if len(single) > 1 and sorted(names) == sorted(single + ["K" + name for name in single]):
        return [(COLOURS[name], name, "K" + name) for name in single]
    raise Missing("a model for a lamp with the pins %s" % " ".join(names))


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    each = [(colour, a, k, Product(sheet, row, colour)) for colour, a, k in lamps([name for name, kind, _ in pins if kind != "no-connect"])]
    for colour, _, _, one in each:
        if one.text("colour") != colour:
            raise Missing("colour: the document has `%s` where its pin says %s" % (one.text("colour"), colour))
    amps = [one.limit("amps")[1] for _, _, _, one in each]
    watts = [one.limit("watts")[1] for _, _, _, one in each]
    if None in amps or None in watts:
        raise Missing("limits amps and watts of each colour")
    part = Part(p, "led", "%s, %s, %s each, %s" % (p.number, " and ".join(colour for colour, _, _, _ in each) if len(each) == 2 else "%s and %s" % (", ".join(colour for colour, _, _, _ in each[:-1]), each[-1][0]), words(min(amps, key=number)), case_name(p)))
    part.uses = ["passive"]
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    for colour, a, k, one in each:
        start, n, rs = fit(one, part, number(one.limit("amps")[1]))
        part.model.append("diode %s %s %s is %.4gA n %.4g rs %s" % (colour, a, k, start, n, si(rs, "ohm", 4)))
        light = next((line for line in one.lines("intensity") if "?" not in line.cells), None)
        if light and (light.typical or light.least):
            part.notes.append("The %s one gives %s at %s; how bright it looks is not computed." % (colour, words(light.typical or light.least), words(light.condition.get("if", "its rated current"))))
    for what in ("amps", "volts", "peak-amps"):
        ends = [(number(text), text, page) for _, text, page in (one.limit(what) for _, _, _, one in each) if text]
        if len(ends) == len(each):
            least = min(ends)
            part.rate(what, least[1], least[2])
            if max(ends)[0] > least[0]:
                part.notes.append("`%s` is that of the one which bears least; another bears %s." % (what, words(max(ends)[1])))
    part.rate("watts", si(sum(number(text) for text in watts), "W", 4), None)
    part.notes.append("The document has a power for each colour, %s: `watts` is what they make together, and one alone is held by its current." % ", ".join(
        "%s %s" % (words(text), colour) for text, (colour, _, _, _) in zip(watts, each)))
    part.rate_as_read("junction", "ambient")
    worst = [one.limit("esd-hbm") for _, _, _, one in each]
    if all(text for _, text, _ in worst):
        _, least, page = min(worst, key=lambda limit: number(limit[1]))
        part.rate("esd-hbm", least, page)
    duty = p.text("pulse_duty")
    if "peak-amps" in part.ratings and duty:
        part.notes.append("`peak-amps` holds for a duty cycle of %s." % duty)
    part.draw([line[0] for line in part.table])
    across, along, high = part.body
    part.top = ["opening light %s x %s at 0mm 0mm %s" % (mm(max(across, along) + 0.4), mm(max(across, along) + 0.4), mm(high))]
    part.bench = bench
    part.told = dict(each=[(colour, a, k, one.lines("forward")) for colour, a, k, one in each], volts=part.ratings.get("volts"))
    return part


def bench(names):
    """The currents of the table through each colour in turn, while the others are dark."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            n, now = "%d%d" % (g + 1, i + 1), 1
            device.append("d%s: %s" % (n, call(name, group, part)))
            ends = sorted({end for _, a, k, _ in part.told["each"] for end in (a, k)})
            for end in ends:
                device += ["net %s%s" % (end, n), "d%s.%s -- %s%s" % (n, end, end, n)]
            for colour, a, k, lines in part.told["each"]:
                table = sorted((number(one.condition["if"]), one) for one in lines if one.condition.get("if", "-") != "-")
                if not table:
                    raise Missing("forward, with its current")
                flow, line = table[-1]
                # A hundred volts through so many ohms, so that the lamp decides little.
                ohms = max(1, round(100 / flow))
                typical = number(line.typical) if line.typical else None
                top = number(line.most) * 1.005 if line.most else typical * (1 + led.NEAR)
                low = number(line.least) if line.least else typical * (1 - led.NEAR) if typical else 0.4 * top
                s = "%s%s" % (colour, n)
                # Whichever end they share lies at ground; the source pushes or pulls at the other.
                shared = k if sum(1 for _, _, other, _ in part.told["each"] if other == k) > 1 else a
                other, sign = (a, 1) if shared == k else (k, -1)
                harness += ["%s: BenchSource(%dohm)" % (s, ohms), "%s.P -- %s%s" % (s, other, n), "%s.N -- GND" % s]
                volts = flow * ohms + (typical or (low + top) / 2)
                seen = (low, top) if sign > 0 else (-top, -low)
                steps += ["set %s.volts 0V" % s, "at %dms set %s.volts %s" % (now, s, si(sign * volts, "V", 5) if sign > 0 else "-" + si(volts, "V", 5)),
                          "expect volts %s%s %s..%s from %d.5ms to %dms" % (other, n, *(("-" if v < 0 else "") + si(abs(v), "V", 4) for v in seen), now, now + 1), "at %dms set %s.volts 0V" % (now + 1, s)]
                now += 1
            device += ["%s%s -- g%s%s: Res(1ohm) -- GND" % (end, n, end.lower(), n) for end in sorted({a if sum(1 for _, _, other, _ in part.told["each"] if other == k) < 2 else k for _, a, k, _ in part.told["each"]})]
            last = max(last, now)
    text = "// The largest current of the table through each colour in turn.\nuse passive\nuse world/bench-source\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario shines for %dms {\n" % (last + 1) + "".join("    %s\n" % line for line in steps) + "}\n"
    name, group = names[0]
    part = group[0]
    ends = sorted({end for _, one, two, _ in part.told["each"] for end in (one, two)})
    # Each pin straight at the supply or at ground: nothing holds the current.
    ties = "".join("    d.%s -- %s\n" % (end, "VIN" if end in {one for _, one, _, _ in part.told["each"]} else "GND") for end in ends)
    return {"main.nhl": text, "wrong/straight.nhl": """// C020
// Straight at 5 V, with nothing that holds the current.
use passive
use %s
use world/bench-supply

device Wrong {
    net VIN 5V
    net GND ground
    d: %s
%s    harness {
        s: BenchSupply
        s.P -- VIN
        s.N -- GND
    }
    board { test-points none }
}
""" % (part.path, call(name, group, part), ties)}
