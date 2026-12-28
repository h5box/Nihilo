"""Slide switches and limit switches: one or two contacts that change over, on model/changeover."""

from case import case_name
from package import Part, call, words
from sheet import Missing, Open, number, plain, si

BOUNCE = "10ms"  # Panasonic's EVQ5PN05K, a button for as little current
TRAVEL = "5ms"
PULL, VOLTS = 1e4, 5.0
# Around a lever, on both sides together.
ROOM = 1.0


def poles(p):
    """(common, first, second) of every pole, from the pairs that are joined in the first and in the second position."""
    text = p.text("closes")
    if not text or "?" in text:
        raise Open("closes")
    pairs = [pair.split("-") for pair in text.split("/")]
    flat = [pad for pair in pairs for pad in pair]
    out = []
    for pad in sorted({pad for pad in flat if flat.count(pad) == 2}):
        out.append((pad, *(next(other for other in pair if other != pad) for pair in pairs if pad in pair)))
    if len(out) != p.value("poles") or sorted(pad for pole in out for pad in pole) != sorted(set(flat)) or p.value("positions") != 2:
        raise Missing("closes: for every pole a pair in each of two positions")
    return out


def lying(part):
    """Its case is drawn with its length along the row of its legs, and the pads lie along x."""
    across, along, height = part.body
    part.body = (along, across, height)


def contacts(p, part):
    """Resistance of a contact, closed and open."""
    ohms, apart = p.need("contact_ohms", ("most", "typical")), p.need("open_ohms", ("least", "typical"))
    return si(ohms, "ohm"), si(min(apart, 1e9), "ohm")


def rated(p, part):
    amps, volts = p.limit("amps"), p.limit("volts")
    if not amps[1] or not volts[1]:
        raise Missing("limits amps and volts")
    part.rate("volts", volts[1], volts[2])
    part.rate("amps", amps[1], amps[2])
    part.rate_as_read("ambient")
    life = p.value("cycles", ("least", "typical", "most"))
    if life:
        # What one chooses among them by; nothing here counts the turns.
        part.params.append(("presses", "number"))
        part.always.append("presses")
        part.atom("presses", plain(life))
    return number(amps[1])


def build(p):
    kind = p.text("kind")
    slides = kind == "slide"
    if p.text("momentary") != ("no" if slides else "yes"):
        raise Missing("a model for a slide that goes back by itself, or a limit switch that stays")
    found = poles(p)
    if len(found) > (2 if slides else 1):
        raise Missing("a model for more poles")
    force = p.value("force")
    part = Part(p, "switch", "%s, %s, %s%s" % (p.number, "slide switch" if slides else "limit switch", "two contacts that change over, " if len(found) == 2 else "changes over, ", case_name(p)))
    part.uses = ["passive", "model/contact", "model/changeover"]
    part.color = "#b8bcc0" if slides else "#2a2a2c"
    names = {}
    if slides:
        for i, (common, first, second) in enumerate(found):
            tail = "_" + "AB"[i] if len(found) == 2 else ""
            names.update({first: "ONE" + tail, common: "COM" + tail, second: "THREE" + tail})
    else:
        table = {row["pad"]: row["name"] for row in p.of("pins")}
        (common, first, second), = found
        names = {common: "COM", second: "NO", first: "NC"}
        if any(table[pad] != name for pad, name in names.items()):
            raise Missing("closes: its pads are called otherwise in the table of pins")
    for pad in sorted(names):
        part.pin(names[pad], "passive", [pad])
    if [row["pad"] for row in p.of("pins") if row["pad"] not in names]:
        raise Missing("a place for its other pads")
    given = p.value("bounce", ("most", "typical"))
    if not given:
        part.estimate("The document says nothing of bouncing: %s are the limit of Panasonic's EVQ5PN05K, a button for as little current." % words(BOUNCE))
    part.estimate("The document gives no time in which it moves: %s are an estimate, and so is that it opens one contact before it closes the other." % words(TRAVEL))
    bounce = given or number(BOUNCE)
    reach = si(2 * bounce, "s")
    if slides:
        part.extra.append('stimulus position 0 0..1 bench 0..0 "0: the lever joins COM with THREE, 1: with ONE" hand "Slide the lever of the switch until COM is joined with THREE if this is 0, with ONE if it is 1: {}." "把拨动开关拨到这一边（0 是 COM 接 THREE，1 是 COM 接 ONE）：{}。"')
    else:
        part.extra.append('stimulus pressed 0 0..1 "1: its lever is pressed, and COM is joined with NO instead of NC"')
    part.extra += ['stimulus travel %s 0ms..100ms bench %s..%s "time in which neither contact is closed"' % (TRAVEL, TRAVEL, TRAVEL), 'stimulus bounce %s 0ms..%s bench 0ms..%s "longest time a contact bounces"' % (si(bounce, "s"), reach, reach)]
    on, off = contacts(p, part)
    for i, (common, first, second) in enumerate(found):
        # The element `one` is closed at 1, `three` at 0.
        one, three = (first, second) if slides else (second, first)
        tail = "_b" if i else ""
        part.model += ["switch one%s %s %s ron %s roff %s" % (tail, names[common], names[one], on, off), "switch three%s %s %s ron %s roff %s closed 1" % (tail, names[common], names[three], on, off)]
    part.behavior = ['behavior "model/changeover/changeover.c" { symbol changeover_model }']
    amps = rated(p, part)
    if force:
        part.params.append(("newtons", "number"))
        part.always.append("newtons")
        part.atom("newtons", plain(force, 3))
    if not p.of("lands"):
        raise Missing("lands.csv")
    if any(row["drill"] != "-" and row["pad"] in names for row in p.of("lands")):
        part.leads = p.size("leads_down")
    part.draw(list(names))
    lying(part)
    if slides:
        wide, deep, travel = p.size("lever_along"), p.size("lever_across"), p.need("travel")
        if not wide or not deep:
            raise Missing("case lever_along and lever_across")
        part.top = ["opening plug %smm x %smm at 0mm 0mm %smm" % (plain(wide + travel + ROOM), plain(deep + ROOM), plain(part.body[2]))]
        part.estimate("That half a millimetre of air is around the way of its lever is an estimate.")
    else:
        part.land_notes.append("No opening: something inside the case moves its lever.")
        part.notes.append("Its height is that of the lever at rest. Where the lever ends and how far it goes, the drawing of its maker tells.")
    part.told = dict(kind=kind, ohms=number(on), bounce=bounce, amps=amps, poles=[tuple(names[pad] for pad in pole) for pole in found], slides=slides)
    return part


def bench(names):
    """Each pole joins 5 V or ground with its middle contact, first at rest, then moved, then at rest again."""
    device, steps = ["net V5 5V", "net GND ground"], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, u = part.told, "s%d%d" % (g + 1, i + 1)
            device.append("%s: %s" % (u, call(name, group, part)))
            late, travel = 1e3 * t["bounce"], 1e3 * number(TRAVEL)
            drop = VOLTS * t["ohms"] / PULL
            high, low = "%s.." % si(VOLTS - 2 * drop - 0.005, "V", 4), "..%s" % si(2 * drop + 0.005, "V", 4)
            stimulus = "position" if t["slides"] else "pressed"
            steps += ["at 20ms set %s.%s 1" % (u, stimulus), "at 100ms set %s.%s 0" % (u, stimulus)]
            for k, (common, first, second) in enumerate(t["poles"]):
                rest, moved = (second, first) if t["slides"] else (first, second)
                n = "%s%s" % (u, "ab"[k])
                device += ["%s.%s -- V5" % (u, rest), "%s.%s -- GND" % (u, moved), "net M%s" % n, "%s.%s -- M%s" % (u, common, n), "V5 -- u%s: Res(20k) -- M%s -- d%s: Res(20k) -- GND" % (n, n, n)]
                steps += ["expect volts M%s %s from 1ms to 20ms" % (n, high), "expect volts M%s 2.4V..2.6V from 21ms to %sms" % (n, plain(19.9 + travel)),
                          "expect volts M%s %s from %sms to 100ms" % (n, low, plain(20.1 + travel + late)), "expect volts M%s %s from %sms" % (n, high, plain(100.1 + travel + late))]
    frame = "use passive\nuse world/bench-supply\n%suse %s\n\ndevice %s {\n%s    harness {\n        s: BenchSupply\n        s.P -- V5\n        s.N -- GND\n%s    }\n    board { test-points none }\n}\n"
    path = names[0][1][0].path
    text = "// At rest, on its way, moved and at rest again, each time after it has bounced.\n" + frame % ("", path, "Test", "".join("    %s\n" % line for line in device), "")
    text += "\nscenario moved for 150ms {\n    set s.volts 5V\n%s}\n" % "".join("    %s\n" % line for line in steps)
    first = names[0][1][0]
    t = first.told
    common, a, b = t["poles"][0]
    unused = [pin for pole in t["poles"] for pin in pole if pin not in (common, a)]
    much = "// S003\n// The contact carries a tenth more than it may.\n" + frame % (
        "use world/bench-load\n", path, "Wrong", "    net V5 5V\n    net GND ground\n    net OUT 5V\n    b: %s\n    b.%s -- V5\n    b.%s -- OUT\n%s" % (
            call(names[0][0], names[0][1], first), common, a, "".join("    b.%s -- t%d: TestPoint\n" % (pin, i) for i, pin in enumerate(unused))), "        l: BenchLoad\n        l.P -- OUT\n        l.N -- GND\n")
    much += "\nscenario carries for 2s {\n    set s.volts 5V\n%s    at 100ms set l.amps %s\n}\n" % ("    set b.position 1\n" if t["slides"] else "", si(1.1 * t["amps"], "A", 4))
    return {"main.nhl": text, "wrong/too-much-current.nhl": much}
