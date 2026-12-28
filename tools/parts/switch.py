"""Switches that a hand moves: slides and limit switches (changeover.py), encoders (encoder.py), and here push buttons with two or four legs whose contact closes while a finger is on them, on the model and the driver of switch/ts1187a."""

import changeover
import encoder
from case import case_name
from package import Part, call, words
from sheet import Missing, Open, Product, number, plain, si

GROUP = "switch"
TITLE = "Push button"
BOUNCE = "10ms"  # Panasonic's EVQ5PN05K, of the same ratings
# At the button in its test, so that a contact shows nothing of its own resistance.
PULL, VOLTS = 1e4, 5.0
OTHERS = {"slide": changeover, "limit": changeover, "encoder": encoder}


def sides(p):
    """The pads of both ends, from what is joined inside and what it connects."""
    pads = [row["pad"] for row in p.of("pins") if row["kind"] != "no-connect"]
    joined = [group.split("-") for group in (p.text("joined") or "").split("/") if group]
    closes = p.text("closes")
    if closes == "?" or any("?" in pad for group in joined for pad in group):
        raise Open("closes and joined")
    ends = (closes or "").split("-")
    if len(ends) != 2 or "/" in (closes or ""):
        raise Missing("closes, one pair of pads")
    ends = [next((group for group in joined if pad in group), [pad]) for pad in ends]
    if sorted(ends[0] + ends[1]) != sorted(pads):
        raise Missing("joined: of %d pads the table tells about %d" % (len(pads), len(set(ends[0] + ends[1]))))
    return ends


def build(sheet, row):
    p = Product(sheet, row)
    kind = p.text("kind")
    if kind in OTHERS:
        return OTHERS[kind].build(p)
    if kind != "button":
        raise Missing("a model for the kind `%s`: it knows a button, a slide, a limit switch and an encoder" % kind)
    if p.text("momentary") != "yes" or p.value("poles") != 1:
        raise Missing("a model for a button that stays, or has several contacts")
    a, b = sides(p)
    ohms, apart = p.need("contact_ohms", ("most", "typical")), p.need("open_ohms", ("least", "typical"))
    force = p.value("force")
    amps, volts = p.limit("amps"), p.limit("volts")
    if not amps[1] or not volts[1]:
        raise Missing("limits amps and volts")
    part = Part(p, "switch", "%s, push button%s, %s" % (p.number, ", " + words(si(force, "N")) if force else "", case_name(p)))
    part.uses = ["passive", "switch/ts1187a"]
    part.color = "#b8bcc0"
    if len(a + b) > 2:
        part.notes.append("Joined inside: %s." % " and ".join(" with ".join(group) for group in (a, b) if len(group) > 1))
    part.pin("A", "passive", a)
    part.pin("B", "passive", b)
    part.through = "A B"
    bounce = p.value("bounce", ("most", "typical"))
    if not bounce:
        bounce = number(BOUNCE)
        part.estimate("The document says nothing of bouncing: %s are the limit of Panasonic's EVQ5PN05K, a button of the same ratings." % words(BOUNCE))
    reach = si(2 * bounce, "s")
    part.extra += ['stimulus pressed 0 0..1 "a finger on the button"', 'stimulus bounce %s 0ms..%s bench 0ms..%s "longest time the contact bounces"' % (si(bounce, "s"), reach, reach)]
    part.model.append("switch contact A B ron %s roff %s" % (si(ohms, "ohm"), si(min(apart, 1e9), "ohm")))
    if apart > 1e9:
        part.notes.append("The document has %s for an open contact; here it is a gigaohm, less than what dirt on a board lets through." % words(si(apart, "ohm")))
    part.behavior = ['behavior "switch/ts1187a/contact.c" { symbol button }', 'driver "switch/ts1187a/button.c" "switch/ts1187a/button.h"']
    part.rate("volts", volts[1], volts[2])
    part.rate("amps", amps[1], amps[2])
    part.rate_as_read("ambient")
    # What one chooses among them by; nothing here counts the presses.
    for name, value in (("newtons", force), ("presses", p.value("cycles", ("least", "typical", "most")))):
        if value:
            part.params.append((name, "number"))
            part.always.append(name)
            part.atom(name, plain(value, 3) if name == "newtons" else plain(value))
    if p.size("leads_down"):
        part.leads = p.size("leads_down")
    if not p.of("lands"):
        raise Missing("lands.csv")
    part.draw(a + b)
    pads = [(float(row["x"]), float(row["y"])) for row in p.of("lands") if row["pad"].lower() != "hole"]
    wide, deep = (max(q[i] for q in pads) - min(q[i] for q in pads) for i in (0, 1))
    across, along, height = part.body
    if deep > wide:
        # Its legs reach out along y in the drawing of the pads, and `across` is the way in which they do.
        part.body = (along, across, height)
    part.top = ["opening button %smm x %smm at 0mm 0mm %smm" % tuple(plain(one) for one in part.body)]
    part.estimate("How large the opening for its key is, is an estimate: as large as its case, for the tables do not have its key.")
    part.told = dict(ohms=ohms, bounce=bounce, amps=number(amps[1]))
    return part


def bench(names):
    """It connects while it is pressed, and has come to rest when the document says so."""
    kind = names[0][1][0].told.get("kind")
    if kind:
        return OTHERS[kind].bench(names)
    device, steps = [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            n, late = "%d%d" % (g + 1, i + 1), 1e3 * part.told["bounce"]
            device += ["net K%s" % n, "V5 -- r%s: Res(%s) -- K%s -- b%s: %s -- GND" % (n, si(PULL, "ohm"), n, n, call(name, group, part))]
            down = VOLTS * part.told["ohms"] / PULL
            open_, shut = "%s.." % si(0.99 * VOLTS, "V", 4), "..%s" % si(1.1 * down + 1e-5, "V")
            steps += ["expect volts K%s %s from 1ms to 20ms" % (n, open_), "at 20ms set b%s.pressed 1" % n, "expect volts K%s %s from %sms to 100ms" % (n, shut, plain(20.1 + late)),
                      "at 100ms set b%s.pressed 0" % n, "expect volts K%s %s from %sms" % (n, open_, plain(100.1 + late))]
    frame = "use passive\nuse world/bench-supply\n%suse %s\n\ndevice %s {\n    net GND ground\n%s    harness {\n        s: BenchSupply\n        s.P -- %s\n        s.N -- GND\n%s    }\n    board { test-points none }\n}\n"
    path = names[0][1][0].path
    text = "// Open, pressed and open again, each time after it has bounced.\n" + frame % ("", path, "Test", "    net V5 5V\n" + "".join("    %s\n" % line for line in device), "V5", "")
    text += "\nscenario pressed for 150ms {\n    set s.volts 5V\n%s}\n" % "".join("    %s\n" % line for line in steps)
    first = names[0][1][0]
    much = "// S003\n// The contact carries a tenth more than it may.\n" + frame % (
        "use world/bench-load\n", path, "Wrong", "    net V5 5V\n    net OUT 5V\n    V5 -- b: %s -- OUT\n" % call(names[0][0], names[0][1], first), "V5", "        l: BenchLoad\n        l.P -- OUT\n        l.N -- GND\n")
    much += "\nscenario carries for 2s {\n    set s.volts 5V\n    set b.pressed 1\n    at 100ms set l.amps %s\n}\n" % si(1.1 * first.told["amps"], "A", 4)
    return {"main.nhl": text, "wrong/too-much-current.nhl": much}
