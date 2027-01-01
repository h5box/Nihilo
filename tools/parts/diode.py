"""Rectifiers, Schottky and switching diodes, one or two in a case."""

import math
from case import case_name
from package import Part, call, derived_watts, words, stacked
from sheet import Missing, Product, number, plain, si, split

GROUP = "diode"
TITLE = "Diode"
WARM = 0.02585  # V, k T / q at 25 degrees
NEAR = 0.08


def points(p, item, by, end="typical"):
    """[(what `by` says, number)] of the lines that have both, the smallest first."""
    out = []
    for line in p.lines(item):
        at, text = line.condition.get(by, "-"), getattr(line, end)
        if at != "-" and text and split(text):
            out.append((number(at), number(text)))
    return sorted(out)


def fit(p, part, amps):
    """`is`, `n` and `rs`, through the points of the curve or of the table."""
    curve = points(p, "forward_curve", "if")
    if len(curve) < 3:
        curve = points(p, "forward", "if")
        if len(curve) < 2:
            curve = points(p, "forward", "if", "most")
            if curve:
                part.notes.append("Through the highest forward voltages, which are all that the document has: a typical piece loses less.")
    if not curve:
        raise Missing("forward, with its current")
    picked = [curve[0], curve[len(curve) // 2], curve[-1]] if len(curve) > 2 else curve
    if len(picked) == 3:
        (a, u), (b, v), (c, w) = picked
        # u = n WARM ln(i / is) + i rs at three currents.
        p1, q1, p2, q2 = WARM * math.log(b / a), b - a, WARM * math.log(c / b), c - b
        det = p1 * q2 - p2 * q1
        n, rs = ((v - u) * q2 - (w - v) * q1) / det, (p1 * (w - v) - p2 * (v - u)) / det
    else:
        n, rs = 0, -1
    if not (0.9 <= n <= 4 and rs >= 0):
        # Two points, or a curve that is none of a diode with a resistor.
        (a, u), (c, w) = picked[0], picked[-1]
        if a == c:
            n = 1.05 if w < 0.65 else 1.8
            rs = 0.1 * w / c
            part.estimate("One forward voltage says nothing of the curve: `n` and `rs` are estimates.")
        else:
            rs = 0.3 * (w - u) / (c - a)
            n = (w - u - rs * (c - a)) / (WARM * math.log(c / a))
            if n < 0.9:
                n, rs = 1.0, max(0.0, (w - u - WARM * math.log(c / a)) / (c - a))
            # A junction is no less steep than that: what is left of the rise is resistance.
            top = 1.15 if u < 0.6 else 2.0
            if n > top:
                n, rs = top, (w - u - top * WARM * math.log(c / a)) / (c - a)
                part.estimate("Two points leave a choice: that its junction has `n` %s, and the rest of the rise is resistance, is an estimate." % plain(top))
            else:
                part.estimate("Two points leave a choice: that 30 % of the rise is resistance is an estimate.")
    # What it leaks at 25 degrees is known better than it follows from a curve that ends far above.
    leak = next((amps_ for warm, amps_ in points(p, "reverse_curve", "tj") if warm < 40), None)
    if leak and len(picked) > 1:
        (a, u), (c, w) = picked[0], picked[-1]
        first, last = WARM * math.log(a / leak), WARM * math.log(c / leak)
        steep = (w * a - u * c) / (last * a - first * c)
        rest = (w - steep * last) / c
        if 0.7 <= steep <= 2.5 and rest >= 0:
            part.notes.append("Backwards it leaks what the curve has at 25 C, whatever its voltage; `n` and `rs` follow from that and from two points forwards.")
            return leak, steep, rest
    at, volts = picked[-1]
    start = at * math.exp(-(volts - at * rs) / (n * WARM))
    # Backwards the same `is` flows. Where the table allows less, its number counts, and two points forwards make the rest.
    usual, most = cold_leak(p)
    if most and start > 1.1 * most and len(picked) > 1:
        (a, u), (c, w) = picked[0], picked[-1]
        for bears in (usual, most):
            first, last = (WARM * math.log(amps_ / bears) for amps_ in (a, c))
            steep = (w * a - u * c) / (last * a - first * c)
            rest = (w - steep * last) / c
            if 0.7 <= steep <= 2.5 and rest >= 0:
                break
        if rest < 0:
            steep, rest = w / last, 0.0
        part.notes.append("Backwards it leaks %s, as the table has it at 25 C, whatever its voltage; `n` and `rs` follow from that and from two points forwards." % si(bears, "A"))
        return bears, steep, rest
    return start, n, rs


def cold_leak(p):
    """What flows backwards at 25 degrees as a rule and at most, of the line with the smallest limit: that is the one of the lowest voltage."""
    out = []
    for line in p.lines("reverse"):
        most, usual = (number(text) if text and split(text) else None for text in (line.most, line.typical))
        if (most or usual) and abs(number(line.condition.get("tj", "25C")) - 25) < 1:
            out.append((most or usual, usual or most))
    return min(out)[::-1] if out else (None, None)


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = [name.replace("/", "_") for name, kind, _ in pins if kind != "no-connect"]
    volts_text, amps_text = p.limit("volts")[1], p.limit("amps")[1]
    if not (volts_text and amps_text):
        raise Missing("limits volts and amps")
    volts, amps, many = number(volts_text), number(amps_text), int(p.need("diodes"))
    ends = []
    for at in ("", "1", "2")[:1] if many == 1 else ("1", "2"):
        a, k = (next((n for n in names if n in (end + at, end) or end + at in n.split("_") or (len(end + at) > 1 and end + at in n)), None) for end in "AK")
        if a is None or k is None or a == k:
            raise Missing("pins.csv: anode and cathode of diode %s" % (at or "1"))
        ends.append((a, k))
    if many > 2:
        raise Missing("a model for %d diodes" % many)
    part = Part(p, "diode", "%s, %s, %s, %s" % (p.number, words(volts_text), words(amps_text), case_name(p)))
    part.uses = ["passive"]
    part.params = [("amps", "current at-least"), ("volts", "voltage at-least")]
    for name, kind, pads in pins:
        part.pin(name.replace("/", "_"), kind, pads)
    if many == 1:
        part.through = "A K"
    start, n, rs = fit(p, part, amps)
    cj = p.value("capacitance") or 0.0
    # `bv` right at the rating would hide that a diode gets too much.
    part.estimate("It breaks down at 1.2 times the rated voltage, an estimate.")
    if not cj:
        part.notes.append("Left out: its capacitance, which the document does not tell.")
    if p.value("recovery"):
        part.notes.append("Left out: that it conducts backwards for up to %s after it has carried current." % words(si(p.value("recovery"), "s")))
    values = [("is", plain(start, 3) + "A"), ("n", plain(n, 4)), ("rs", si(rs, "ohm")), ("cj", si(cj, "F")), ("bv", si(1.2 * volts, "V", 4)), ("rbv", "1ohm")]
    text = " ".join("%s %s" % (name, part.atom(name, value)) for name, value in values if value != "0F")
    part.model = ["diode d%s %s %s %s" % (i + 1 if many > 1 else "", a, k, text) for i, (a, k) in enumerate(ends)]
    if many > 1:
        part.notes.append("Heat is judged of both together, current and voltage of the first alone.")

    part.rate_as_read("volts", "amps", "theta-ja", "esd-hbm")
    junction = p.limit("junction")
    if not junction[1]:
        raise Missing("limits junction")
    part.rate_as_read("junction")
    part.rate("ambient", part.atoms["junction"], None)
    peak, time = p.limit("peak-amps"), p.text("surge_time")
    if peak[1]:
        part.rate("peak-amps", peak[1], peak[2])
        if time and 1e-3 <= number(time) <= 0.02:
            part.ratings["surge"] = part.atom("surge", time)
    jl = p.text("theta_jl") or p.text("theta_jl", "most")
    if "theta-ja" in part.ratings:
        derived_watts(part)
    else:
        part.rate_as_read("watts")
        if "watts" not in part.ratings:
            if not jl:
                raise Missing("limits theta-ja or watts, or theta_jl")
            part.notes.append("The document has its thermal resistance to the leads alone: how hot it gets is judged with the copper of the board, and not before there is one.")
    if jl and ("theta-ja" in part.ratings or "watts" not in part.ratings):
        part.ratings["theta-jb"] = part.atom("theta_jb", jl)
    leaks = points(p, "reverse_curve", "tj")
    if len(leaks) > 1 and leaks[0][0] < 40 and 85 <= leaks[-1][0] <= 125:
        part.ratings["leaks"] = part.atom("leaks", "%s..%s" % (si(leaks[0][1], "A"), si(leaks[-1][1], "A")))
    if p.text("amps_temperature"):
        line = p.lines("amps_temperature")[0]
        part.notes.append("The rated current holds up to %s C at its %s." % (plain(number(line.typical or line.most)), line.condition.get("where", "case")))
    part.draw([line[0] for line in part.table])
    part.told = dict(ends=ends, amps=amps, volts=volts, lines=p.lines("forward"), names=names, spare=[n for n in names if n not in sum(ends, ())])
    return part


def bench(names):
    """Each current of the table goes through every diode, which hangs between a supply of its own and a load."""
    device, harness, steps, expects, now = [], [], [], [], 1.0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            t = part.told
            table = sorted([(number(line.condition["if"]), line) for line in t["lines"] if line.condition.get("if", "-") != "-"], key=lambda one: one[0])
            for j, (a, k) in enumerate(t["ends"]):
                d = "%d%d%d" % (g + 1, i + 1, j + 1)
                device += ["net IN%s 12V" % d, "net OUT%s 12V" % d, "d%s: %s" % (d, call(name, group, part)), "d%s.%s -- IN%s" % (d, a, d), "d%s.%s -- OUT%s" % (d, k, d)]
                # The other diode of the case has both ends on one net.
                rest = [one for one in dict.fromkeys([n for pair in t["ends"] for n in pair] + t["spare"]) if one not in (a, k)]
                device += ["d%s.%s -- %s%s" % (d, one, "OUT" if k in sum([list(p) for p in t["ends"] if one in p], []) else "IN", d) for one in rest]
                harness += ["s%s: BenchSupply" % d, "s%s.P -- IN%s" % (d, d), "s%s.N -- GND" % d, "l%s: BenchLoad" % d, "l%s.P -- OUT%s" % (d, d), "l%s.N -- GND" % d]
                steps.append("set s%s.volts 12V" % d)
                now = 1.0
                for flow, line in table[:4]:
                    if flow > 100:
                        continue
                    steps.append("at %sms set l%s.amps %s" % (plain(now), d, si(flow, "A", 4)))
                    typical = number(line.typical) if line.typical else None
                    top = number(line.most) * 1.005 if line.most else typical * (1 + NEAR)
                    low = number(line.least) if line.least else typical * (1 - NEAR) if typical else 0.4 * top
                    # The supply has 50 mohm.
                    given = 12 - 0.05 * flow
                    expects.append("expect volts OUT%s %s..%s from %sms to %sms" % (d, si(given - top, "V", 5), si(given - low, "V", 5), plain(now + 0.5), plain(now + 1)))
                    now += 1
                steps.append("at %sms set l%s.amps 0A" % (plain(now), d))
    text = "// The currents of the table, with the voltages that it allows. A second is long enough for none of them to count as lasting.\n"
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\n" % names[0][1][0].path
    text += "device Test {\n    net GND ground\n" + "".join("    %s\n" % line for line in device)
    text += "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario drops for 1000ms {\n"
    text += "".join("    %s\n" % line for line in steps + expects) + "}\n"
    files = {"main.nhl": text}
    if names[0][1][0].told["volts"]:
        files["wrong/too-much-voltage.nhl"] = too_much(names[0][0], names[0][1])
    return files


def too_much(name, group):
    part, t = group[0], group[0].told
    a, k = t["ends"][0]
    volts = 1.1 * t["volts"]
    nets, device, harness, sets = stacked(volts)
    rest = "".join("    d.%s -- LOW\n" % n for n in t["names"] if n not in (a, k))
    return """// S003
// A tenth more than it blocks.
use passive
use %s
use world/bench-supply

device Wrong {
%s    net LOW
    net GND ground
    d: %s
    d.%s -- %s
    d.%s -- LOW -- r: Res(1k) -- GND
%s    harness {
%s    }
    board { test-points none }
}

scenario blocks for 10ms {
%s}
""" % (part.path, device, call(name, group, part), k, nets[-1], a, rest, harness, sets)
