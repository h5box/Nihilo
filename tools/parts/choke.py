"""Common-mode chokes. The circuit has no elements that work on each other, so what they are bought for stands in the catalog alone."""

from case import case_name
from package import Part, call, words
from sheet import Missing, Product, number, plain, si

GROUP = "inductor"
TITLE = "Common-mode choke"


def wires(pins):
    """[(one end, other end)]: the ends of a wire have its number in common."""
    names = sorted(name for name, kind, _ in pins if kind != "no-connect")
    if names != ["1A", "1B", "2A", "2B"]:
        raise Missing("a model for a choke with the pins " + " ".join(names))
    return [("1A", "1B"), ("2A", "2B")]


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    pairs = wires(pins)
    impedance, amps = p.need("impedance"), p.limit("amps")[1]
    ohms = (p.lines("resistance") or [None])[0]
    if not ohms:
        raise Missing("resistance")
    if not amps:
        raise Missing("limits amps")
    part = Part(p, "inductor", "%s, common-mode choke, %s at 100 MHz, %s, %s" % (p.number, words(si(impedance, "ohm")), words(amps), case_name(p)))
    part.params = [("impedance", "resistance"), ("amps", "current at-least 1mA")]
    part.color = "#404048"
    part.atom("impedance", si(impedance, "ohm"))
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    worst = part.atom("ohms", ohms.most or ohms.typical or ohms.least)
    for i, (one, other) in enumerate(pairs):
        part.model.append('resistor wire%d "%s" "%s" ohms %s' % (i + 1, one, other, worst))
    part.notes.append("One wire goes from 1A to 1B, the other from 2A to 2B. Only the resistance of each is here, the %s one: neither what it does against noise "
                      "on both wires at once nor the little that it does to the signal between them." % ("largest" if ohms.most else "typical"))
    part.rate_as_read("amps", "volts", "ambient")
    part.draw([line[0] for line in part.table])
    part.told = dict(worst=number(ohms.most or ohms.typical or ohms.least), amps=number(amps))
    return part


def loop(name, group, part, tag, share):
    """(lines of the device, lines of the harness, volts): there through one wire and back through the other, with so much of its rated current."""
    device = ["net IN%s" % tag, "net OUT%s" % tag, "net BACK%s" % tag, "l%s: %s" % (tag, call(name, group, part))]
    device += ['l%s."%s" -- %s%s' % (tag, end, net, tag if net != "GND" else "") for end, net in (("1A", "IN"), ("1B", "OUT"), ("2B", "BACK"), ("2A", "GND"))]
    amps = share * part.told["amps"]
    harness = ["s%s: BenchLoad" % tag, "s%s.P -- OUT%s" % (tag, tag), "s%s.N -- BACK%s" % (tag, tag), "v%s: BenchSupply" % tag, "v%s.P -- IN%s" % (tag, tag), "v%s.N -- GND" % tag]
    return device, harness, ["set v%s.volts 5V" % tag, "set s%s.amps %s" % (tag, si(amps, "A", 4))]


def bench(names):
    """Half of the rated current there and back: each wire takes its resistance times that."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            tag = "%d%d" % (g + 1, i + 1)
            one, two, three = loop(name, group, part, tag, 0.5)
            falls = 0.5 * part.told["amps"] * part.told["worst"]
            # The supply of the bench has 50 mohm.
            source = 5 - 0.5 * part.told["amps"] * 0.05
            device, harness = device + one, harness + two
            steps += three + ["expect volts BACK%s %s..%s from 1ms" % (tag, si(0.97 * falls, "V", 4), si(1.03 * falls, "V", 4)),
                              "expect volts OUT%s %s..%s from 1ms" % (tag, si(source - 1.03 * falls - 0.001, "V", 6), si(source - 0.97 * falls + 0.001, "V", 6))]

    def text(top, uses, title, device, harness, steps, doing, lasts):
        return "%s\nuse world/bench-load\nuse world/bench-supply\nuse %s\n\ndevice %s {\n    net GND ground\n%s    harness {\n%s    }\n    board { test-points none }\n}\n\nscenario %s for %s {\n%s}\n" % (
            top, uses, title, "".join("    %s\n" % line for line in device), "".join("        %s\n" % line for line in harness), doing, lasts, "".join("    %s\n" % line for line in steps))

    name, group = names[0]
    one, two, three = loop(name, group, group[0], "", 1.1)
    return {"main.nhl": text("// Half of the rated current goes there in one wire and comes back in the other.", group[0].path, "Test", device, harness, steps, "there-and-back", "10ms"),
            "wrong/too-much-current.nhl": text("// S003\n// A tenth more than it may carry.", group[0].path, "Wrong", one, two, three, "carries", "1100ms")}
