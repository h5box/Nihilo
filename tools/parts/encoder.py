"""Knobs to turn and to press whose contacts go through a whole pulse from one detent to the next, on model/encoder."""

from case import RING, case_name
from package import Part, call, words
from sheet import Missing, number, plain, si
from changeover import contacts, lying, rated

BOUNCE = "10ms"  # Panasonic's EVQ5PN05K, of the button
# Of the finished slot beyond twice its width, in millimetres.
SLOT = 0.2
PULL, VOLTS = 1e4, 5.0


def build(p):
    pulses, detents = p.need("pulses"), p.value("detents")
    if not detents or pulses != detents:
        raise Missing("a model for %s pulses and %s detents in a turn: it knows as many of one as of the other" % (plain(pulses), plain(detents or 0)))
    pads = [row["pad"] for row in p.of("pins")]
    if [pad for pad in pads if pad[0] != "M"] != ["A", "C", "B", "1", "2"] or p.text("closes") != "A-C/B-C":
        raise Missing("a model for these pins: it knows A, B and C, and 1 and 2 of its button")
    part = Part(p, "switch", "%s, knob to turn and to press, %s detents and pulses, %s" % (p.number, plain(detents), case_name(p)))
    part.uses = ["passive", "model/contact", "model/encoder", "switch/ec11e", "switch/ts1187a"]
    part.color = "#b8bcc0"
    for name, pad in (("A", "A"), ("B", "B"), ("C", "C"), ("D", "1"), ("E", "2")):
        part.pin(name, "passive", [pad])
    lugs = [pad for pad in pads if pad[0] == "M"]
    if lugs:
        part.pin("FRAME", "passive", lugs)
    part.notes.append("D and E are the terminals 1 and 2 of its button, FRAME the lugs of its case.")
    chatter = p.need("bounce", ("most", "typical"))
    part.estimate("The document gives the bouncing of A and B only: for the button %s are the limit of Panasonic's EVQ5PN05K." % words(BOUNCE))
    # `most` of the document is measured at a quarter of a turn in a second.
    part.extra += ['stimulus turned 0 -1000..1000 "detents clockwise from where it was at first"', 'stimulus pressed 0 0..1 "a finger on the knob"',
                   'stimulus chatter %s 0ms..%s bench 0ms..%s "longest time A or B chatter after a change"' % ((si(chatter, "s"),) * 3),
                   'stimulus bounce %s 0ms..20ms bench 0ms..20ms "longest time the contact of the button bounces"' % BOUNCE, "param detents number %s" % plain(detents)]
    on, off = contacts(p, part)
    part.model += ["switch %s %s %s ron %s roff %s" % (name, one, two, on, off) for name, one, two in (("a", "A", "C"), ("b", "B", "C"), ("button", "D", "E"))]
    part.behavior = ['behavior "model/encoder/encoder.c" { symbol encoder_model }', 'driver "switch/ec11e/encoder_drv.c" "switch/ec11e/encoder_drv.h" "switch/ts1187a/button.c" "switch/ts1187a/button.h"']
    part.notes.append("In a detent A and B are both open. The driver counts the changes of A, of which there are two from one detent to the next: `encoder_turned` gives 2 for each.")
    amps = rated(p, part)
    if p.size("leads_down"):
        part.leads = p.size("leads_down")
    if not p.of("lands"):
        raise Missing("lands.csv")
    slots = [row for row in p.of("lands") if "x" in row["drill"]]
    for row in slots:
        wide, _, long = row["drill"].partition("x")
        wide, long = float(wide), max(float(long), 2 * float(wide) + SLOT)
        row.update(drill="%sx%s" % (plain(wide), plain(long)), width=plain(wide + 2 * RING), height=plain(long + 2 * RING))
    if slots:
        part.estimate("The slots of its lugs are as long as factories want them, twice as long as wide, which may be longer than in the document; the copper around them is an estimate.")
    part.draw([pad for pad, _, _ in part.table])
    lying(part)
    bush = p.size("bush")
    if not bush:
        raise Missing("case bush, the width of what stands out of a panel")
    # Counted from the face of the case that the bush stands on: how far what the lid leaves open goes up above the board.
    shaft = p.need("shaft")
    part.notes.append("Its body is told without the bush and the shaft above it: where the shaft ends stands with the opening for it.")
    part.estimate("That a quarter of a millimetre of air is around its bush is an estimate.")
    # The lugs stand beside its shaft.
    beside = sorted({line.split(" at ")[1].split()[1] for line in part.lands if line.split()[1] in lugs}) or ["0mm"]
    if len(beside) != 1:
        raise Missing("lands: its lugs on one line through the shaft")
    part.at = " at 0mm %s 0mm" % beside[0]
    part.top = ["opening shaft %smm x %smm at 0mm %s %smm" % (plain(bush + 0.5), plain(bush + 0.5), beside[0], plain(part.body[2] + shaft))]
    part.shape = "%s-%smm" % (case_name(p), plain(shaft))
    part.told = dict(kind="encoder", ohms=number(on), chatter=chatter, detents=detents, amps=amps)
    return part


def bench(names):
    """One detent clockwise, where A leads, one back, where B does, and a finger on it."""
    device, steps, last = ["net V5 5V", "net GND ground"], [], 0.0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, u = part.told, "k%d%d" % (g + 1, i + 1)
            device += ["%s: %s" % (u, call(name, group, part)), "%s.C -- GND" % u, "%s.E -- GND" % u] + (["%s.FRAME -- GND" % u] if any(one[1] == "FRAME" for one in part.table) else [])
            device += ["net %s%s\n    V5 -- r%s%s: Res(%s) -- %s%s -- %s.%s" % (pin, u, pin.lower(), u, si(PULL, "ohm"), pin, u, u, pin) for pin in "ABD"]
            late, whole = 1e3 * t["chatter"], 1e3 / t["detents"]
            shut, open_ = "..%s" % si(1.1 * VOLTS * t["ohms"] / PULL + 1e-5, "V"), "%s.." % si(0.99 * VOLTS, "V", 4)
            begin, back = 10.0, 10.0 + whole + 20
            steps += ["at %sms set %s.turned %d" % (plain(at), u, to) for at, to in ((begin, 1), (back, 0))]
            for at, order in ((begin, "AB"), (back, "BA")):
                for pin, closes in zip(order, (0.125, 0.375)):
                    a, b = at + closes * whole, at + (closes + 0.5) * whole
                    steps += ["expect volts %s%s %s from %sms to %sms" % (pin, u, *one) for one in (
                        (open_, plain(at - 5), plain(a - 0.1)), (shut, plain(a + late + 0.1), plain(b - 0.1)), (open_, plain(b + late + 0.1), plain(b + late + 5)))]
            press = back + whole + 20
            rest = 1e3 * number(BOUNCE)
            steps += ["expect volts D%s %s from 1ms to %sms" % (u, open_, plain(press)), "at %sms set %s.pressed 1" % (plain(press), u), "expect volts D%s %s from %sms to %sms" % (u, shut, plain(press + rest + 0.1), plain(press + 40)),
                      "at %sms set %s.pressed 0" % (plain(press + 40), u), "expect volts D%s %s from %sms" % (u, open_, plain(press + 40 + rest + 0.1))]
            last = max(last, press + 80)
    frame = "use passive\nuse world/bench-supply\n%suse %s\n\ndevice %s {\n%s    harness {\n        s: BenchSupply\n        s.P -- V5\n        s.N -- GND\n%s    }\n    board { test-points none }\n}\n"
    path = names[0][1][0].path
    text = "// Clockwise A leads, back it is B, and in a detent both are open; then its button.\n" + frame % ("", path, "Test", "".join("    %s\n" % line for line in device), "")
    text += "\nscenario turned for %sms {\n    set s.volts 5V\n%s}\n" % (plain(last), "".join("    %s\n" % line for line in steps))
    first = names[0][1][0]
    pins = [one[1] for one in first.table]
    much = "// S003\n// Its button carries a tenth more than it may.\n" + frame % (
        "use world/bench-load\n", path, "Wrong", "    net V5 5V\n    net GND ground\n    net OUT 5V\n    b: %s\n    b.D -- V5\n    b.E -- OUT\n    b.C -- GND\n    b.A -- ta: TestPoint\n    b.B -- tb: TestPoint\n%s" % (
            call(names[0][0], names[0][1], first), "    b.FRAME -- GND\n" if "FRAME" in pins else ""), "        l: BenchLoad\n        l.P -- OUT\n        l.N -- GND\n")
    much += "\nscenario carries for 2s {\n    set s.volts 5V\n    set b.pressed 1\n    at 100ms set l.amps %s\n}\n" % si(1.1 * first.told["amps"], "A", 4)
    return {"main.nhl": text, "wrong/too-much-current.nhl": much}
