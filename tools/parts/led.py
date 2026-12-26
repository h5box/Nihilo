"""Lamps of one colour."""

from case import case_name, mm
from diode import NEAR, fit
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si

GROUP = "led"
TITLE = "Light-emitting diode"


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = [name for name, kind, _ in pins if kind != "no-connect"]
    if sorted(names) != ["A", "K"]:
        raise Missing("a model for a lamp with the pins %s: one colour, K and A" % " ".join(names))
    amps = p.limit("amps")[1]
    if not amps:
        raise Missing("limits amps")
    colour, volts = p.text("colour"), p.limit("volts")[1]
    if not colour:
        raise Missing("colour")
    part = Part(p, "led", "%s, %s, %s, %s" % (p.number, colour, words(amps), case_name(p)))
    part.uses = ["passive"]
    part.params = [("color", "text"), ("amps", "current at-least 1mA")]
    part.atom("color", colour)
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    part.through = "A K"
    start, n, rs = fit(p, part, number(amps))
    part.model = ["diode d A K is %s n %s rs %s" % (part.atom("is", "%.4gA" % start), part.atom("n", "%.4g" % n), part.atom("rs", si(rs, "ohm", 4)))]
    part.rate_as_read("amps", "volts", "peak-amps", "theta-ja", "junction", "ambient", "esd-hbm")
    if volts is None:
        part.notes.append("How much it bears the wrong way round its document does not say.")
    if "theta-ja" in part.ratings:
        derived_watts(part)
    else:
        part.rate_as_read("watts")
        if "watts" not in part.ratings:
            raise Missing("limits watts or theta-ja")
    duty = p.text("pulse_duty")
    if "peak-amps" in part.ratings and duty:
        part.notes.append("`peak-amps` holds for a duty cycle of %s." % duty)
    light = (p.lines("intensity") or [None])[0]
    if light and light.typical or light and light.least:
        part.notes.append("It gives %s at %s; how bright it looks is not computed." % (words(light.typical or light.least), words(light.condition.get("if", "its rated current"))))
    part.draw([line[0] for line in part.table])
    if not part.leads:
        across, along, high = part.body
        part.top = ["opening light %s x %s at 0mm 0mm %s" % (mm(max(across, along) + 0.4), mm(max(across, along) + 0.4), mm(high))]
    part.told = dict(ends=[("A", "K")], amps=number(amps), volts=number(volts) if volts else None, lines=p.lines("forward"), names=names)
    return part


def bench(names):
    """The currents of the table, each out of a source with so much resistance that the lamp decides little; and one that is turned around."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            n, now = "%d%d" % (g + 1, i + 1), 1.0
            device += ["net LIT%s" % n, "d%s: %s" % (n, call(name, group, part)), "d%s.A -- LIT%s" % (n, n), "d%s.K -- GND" % n]
            table = sorted((number(one.condition["if"]), one) for one in part.told["lines"] if one.condition.get("if", "-") != "-")
            if not table:
                raise Missing("forward, with its current")
            # A hundred volts at the highest of its currents.
            ohms = max(1, round(100 / table[-1][0]))
            harness += ["s%s: BenchSource(%dohm)" % (n, ohms), "s%s.P -- LIT%s" % (n, n), "s%s.N -- GND" % n]
            for flow, line in table[:4]:
                typical = number(line.typical) if line.typical else None
                top = number(line.most) * 1.005 if line.most else typical * (1 + NEAR)
                low = number(line.least) if line.least else typical * (1 - NEAR) if typical else 0.4 * top
                steps += ["at %sms set s%s.volts %s" % (plain(now), n, si(flow * ohms + (typical or (low + top) / 2), "V", 5)), "expect volts LIT%s %s..%s from %sms to %sms" % (n, si(low, "V", 4), si(top, "V", 4), plain(now + 0.5), plain(now + 1))]
                now += 1
            steps.append("at %sms set s%s.volts 0V" % (plain(now), n))
    text = "// The currents of the table, with the voltages that it allows.\nuse passive\nuse world/bench-source\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario shines for 100ms {\n" + "".join("    %s\n" % line for line in steps) + "}\n"
    name, group = names[0]
    turned = """// C026
// Turned around it stays dark.
use passive
use %s
use world/bench-supply

device Wrong {
    net VIN 5V
    net GND ground
    d: %s
    d.K -- VIN
    d.A -- r: Res(1k) -- GND
    harness {
        s: BenchSupply
        s.P -- VIN
        s.N -- GND
    }
    board { test-points none }
}
""" % (group[0].path, call(name, group, group[0]))
    return {"main.nhl": text, "wrong/turned.nhl": turned}
