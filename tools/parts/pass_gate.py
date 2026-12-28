"""Two lines between two supplies through nothing but a transistor each, whose gates a third transistor holds just above the lower supply."""

from case import case_name
from package import Part, call, words
from sheet import Missing, number, plain, si

# V, by which the threshold of the element lies above the gate that the document names, for that one carries only microamperes there.
FAINT = 0.15
RISES = 2200  # ohm, the pull-ups of the bench


def fit(p):
    """(threshold, A/V2, ohms in series) through its resistance at the two highest voltages of the gate that the table has."""
    above = p.need("threshold") + FAINT
    found = sorted((number(one.condition["ven"]), number(one.typical)) for one in p.lines("pass_ohms") if one.typical and one.condition.get("ven", "-") != "-")
    if len(found) < 2:
        raise Missing("pass_ohms at two voltages of its gate, ven")
    (low, more), (high, less) = found[-2:]
    kp = (1 / (low - above) - 1 / (high - above)) / (more - less)
    series = less - 1 / kp / (high - above)
    if kp <= 0 or series <= 0:
        raise Missing("pass_ohms that falls as the voltage of its gate rises, and to something")
    return above, kp, series, found


def build(p, pins):
    names = {name: kind for name, kind, _ in pins}
    lines = [(name, name[:-1] + "2") for name, kind in names.items() if kind == "bidir" and name.endswith("1")]
    if set(names) - {"GND", "VREF1", "VREF2", "EN"} != {end for line in lines for end in line} or not {"GND", "VREF1", "VREF2", "EN"} <= set(names):
        raise Missing("a model for transistors between lines with other pins than GND VREF1 VREF2 EN and both ends of each line")
    above, kp, series, found = fit(p)
    top = p.limit("operating", "VREF2")[1]
    part = Part(p, "logic", "%s, %d lines, a transistor in each, between two supplies up to %s, for open drains, %s" % (p.number, len(lines), words(top or "-"), case_name(p)))
    part.uses = ["passive"]
    farads = p.value("input_capacitance")
    for name, kind, pads in pins:
        text = "" if kind == "ground" else part.absolute(name).strip()
        most = p.limit("max", name)[1:]
        if most[0]:
            text += " max " + most[0]
            part.limits.append(("max", name, "", most[0], most[1]))
        if kind == "bidir" and farads:
            text += " capacitance " + si(farads, "F")
        part.pin(name, kind if kind == "ground" else "passive", pads, text + ("" if kind in ("ground", "bidir") else " required"))
    # The element has a diode between its ends, which here lies to ground: so it begins above any voltage that the lines bear.
    numbers = "vto %s kp %s rds %s body_is 1e-30A body_n 5" % (part.atom("threshold", si(above, "V")), part.atom("kp", plain(kp, 3)), part.atom("series", si(series, "ohm")))
    part.model = ["nmos hold VREF2 EN VREF1 " + numbers] + ["nmos pass%d %s EN %s %s" % (i + 1, b, a, numbers) for i, (a, b) in enumerate(lines)]
    volts, ohms = found[0]
    part.notes += [
        "EN and VREF2 belong together, and through 200 kohm to the higher supply: then the third transistor holds them one threshold above VREF1, and no line "
        "of side 1 is pulled above that. Straight at a supply they let it feed VREF1.",
        "Its resistance goes through the typical ones with %s and %s at EN; with %s it has here %s and in the table %s." % (
            words(si(found[-2][0], "V")), words(si(found[-1][0], "V")), words(si(volts, "V")), words(si(series + 1 / kp / (volts - above), "ohm", 2)), words(si(ohms, "ohm"))),
        "What its diodes do below ground is left out; neither side is pulled up inside."]
    part.estimate("That the threshold lies %s above what EN has with some microamperes is an estimate." % words(si(FAINT, "V")))
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    part.draw([one[0] for one in part.table])
    part.bench = bench
    part.told = dict(lines=lines, ohms=series + 1 / kp / (p.need("threshold") + 1.8 - above), absolute=p.limit("absolute", lines[0][1])[1])
    return part


def wired(tag, line):
    """A piece with 1.8 V and 5 V on its sides, pulled up on both: the lines of the device."""
    out = ["net EN%s" % tag, "u%s.GND -- GND" % tag, "u%s.VREF1 -- VLOW" % tag, "u%s.VREF2 -- EN%s" % (tag, tag), "u%s.EN -- EN%s -- r%s: Res(200k) -- VHIGH" % (tag, tag, tag), "EN%s -- c%s: Cap(100pF) -- GND" % (tag, tag)]
    for i, (a, b) in enumerate(line):
        out += ["net A%s_%d" % (tag, i + 1), "net B%s_%d" % (tag, i + 1), "u%s.%s -- A%s_%d" % (tag, a, tag, i + 1), "u%s.%s -- B%s_%d -- rb%s_%d: Res(%d) -- VHIGH" % (tag, b, tag, i + 1, tag, i + 1, RISES)]
    return out


def bench(names):
    """Whoever pulls one side down pulls the other; released, each side has its own supply; and with EN at ground nothing passes."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            tag, line = "%d%d" % (g + 1, i + 1), part.told["lines"]
            device += ["u%s: %s" % (tag, call(name, group, part))] + wired(tag, line)
            harness += ["off%s: BenchLoad" % tag, "off%s.P -- EN%s" % (tag, tag), "off%s.N -- GND" % tag]
            steps.append("at 5ms set off%s.shorted 1" % tag)
            for k in range(len(line)):
                a, b = "A%s_%d" % (tag, k + 1), "B%s_%d" % (tag, k + 1)
                # Without a pull-up of its own the last line shows how far the other side lifts it.
                alone = k == len(line) - 1 and k > 0
                device.append("%s -- ra%s_%d: Res(%s) -- %s" % (a, tag, k + 1, "1M" if alone else RISES, "GND" if alone else "VLOW"))
                for side, net in (("a", a), ("b", b)):
                    harness += ["%s%s_%d: BenchLoad" % (side, tag, k + 1), "%s%s_%d.P -- %s" % (side, tag, k + 1, net), "%s%s_%d.N -- GND" % (side, tag, k + 1)]
                fall = 5 / RISES * (part.told["ohms"] + 0.1)
                rest = "1.4V..1.95V" if alone else "1.75V..1.85V"
                steps += ["at 1ms set a%s_%d.shorted 1" % (tag, k + 1), "at 2ms set a%s_%d.shorted 0" % (tag, k + 1), "at 3ms set b%s_%d.shorted 1" % (tag, k + 1), "at 4ms set b%s_%d.shorted 0" % (tag, k + 1),
                          "at 6ms set b%s_%d.shorted 1" % (tag, k + 1), "expect volts %s %s from 900us to 1ms" % (a, rest), "expect volts %s 4.95V..5.05V from 900us to 1ms" % b,
                          "expect volts %s ..%s from 1.1ms to 2ms" % (b, si(2 * fall, "V", 2)), "expect volts %s %s from 2.9ms to 3ms" % (a, rest), "expect volts %s 4.95V..5.05V from 2.9ms to 3ms" % b,
                          "expect volts %s ..%s from 3.1ms to 4ms" % (a, si(2 * fall, "V", 2))]
                if not alone:
                    steps.append("expect volts %s 1.75V..1.85V from 6.1ms to 7ms" % a)
    text = "// 1.8 V on one side, 5 V on the other. Each is pulled down in turn, then EN is at ground and side 2 low.\nuse passive\nuse world/bench-load\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net VLOW 1.8V\n    net VHIGH 5V\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % one for one in device) + "    harness {\n"
    for net in ("low", "high"):
        text += "        %s: BenchSupply\n        %s.P -- V%s\n        %s.N -- GND\n" % (net, net, net.upper(), net)
    text += "".join("        %s\n" % one for one in harness) + "    }\n    board { test-points none }\n}\n\nscenario shifts for 7ms {\n    set low.volts 1.8V\n    set high.volts 5V\n" + "".join("    %s\n" % one for one in steps) + "}\n"
    name, group = names[0]
    part = group[0]
    return {"main.nhl": text, "wrong/too-high.nhl": """// C004
// A tenth more than a line bears.
use passive
use world/bench-supply
use %s

device Wrong {
    net VLOW 1.8V
    net VHIGH %s
    net GND ground
    u: %s
    u.GND -- GND
    u.VREF1 -- VLOW
    net EN
    u.VREF2 -- EN
    u.EN -- EN -- r: Res(200k) -- VHIGH
%s    harness {
        low: BenchSupply
        low.P -- VLOW
        low.N -- GND
        high: BenchSupply
        high.P -- VHIGH
        high.N -- GND
    }
    board { test-points none }
}
""" % (part.path, si(1.1 * number(part.told["absolute"]), "V", 3), call(name, group, part), "".join("    u.%s -- GND\n    u.%s -- VHIGH\n" % line for line in part.told["lines"]))}
