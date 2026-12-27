"""Relays without anything that moves: a light and a switch of transistors, on model/photorelay."""

import math
from case import case_name
from optocoupler import between_rows
from package import Part, call, stacked, stocked, words
from sheet import Missing, Product, number, plain, si

GROUP = "relay"
TITLE = "Photorelay"
WARM = 0.02585  # V, k T / q at 25 degrees
STEEP = 1.8  # n of an infrared light, an estimate
RELEASES = 0.5  # V, at which no infrared light shines


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    if sorted(name for name, kind, _ in pins if kind != "no-connect") != ["A", "K", "S1", "S2"]:
        raise Missing("a model for these names of pins: it knows A, K, S1 and S2")
    rests = p.text("contact")
    if rests not in ("open", "closed"):
        raise Missing("contact, open or closed without light")
    volts, amps, once = p.limit("volts")[1], p.limit("amps")[1], p.limit("peak-amps")[1]
    if not volts or not amps:
        raise Missing("limits volts and amps")
    shown = next((line for line in p.lines("light_voltage") if (line.typical or line.most) and line.condition.get("if", "-") != "-"), None)
    if not shown:
        raise Missing("light_voltage with its if")
    lit, drop = number(shown.condition["if"]), number(shown.typical or shown.most)
    on, off = p.need("light_on", ("most", "typical")), p.value("light_off", ("least", "typical"))
    part = Part(p, "switch", "%s, photorelay, %s without light, %s, %s, %s" % (p.number, rests, words(volts), words(amps), case_name(p)))
    if off is None:
        off = on / 20
        part.estimate("The document does not say at which current it has surely gone back: a twentieth of the one that surely moves it is an estimate.")
    if not off < on:
        raise Missing("light_off below light_on")
    if not once:
        once = amps
        part.notes.append("The document has no current for a moment: here it bears no more than for good.")
    held = next((line for line in p.lines("on_ohms") if line.most or line.typical), None)
    if not held:
        raise Missing("on_ohms")
    ohms = number(held.most or held.typical)
    part.uses = ["model/photorelay"]
    part.color = "#202020"
    less = p.value("derating")
    if less is None:
        less = 0.0
        part.notes.append("The document has no number for how much less it carries in the warmth: here it carries as much as at 25 C.")
    numbers = [("light_on", "current", si(on, "A")), ("light_off", "current", si(off, "A")), ("light_reverse", "voltage", si(p.need("light_reverse", ("most", "typical", "least")), "V")),
               ("on_time", "time", si(p.need("on_time", ("most", "typical")), "s")), ("off_time", "time", si(p.need("off_time", ("most", "typical")), "s")),
               ("rests_closed", "number", "1" if rests == "closed" else "0"), ("bears", "voltage", volts), ("carries", "current", amps), ("carries_less", "number", plain(less)), ("carries_once", "current", once)]
    for name, kind, text in numbers:
        part.params.append((name, kind))
        part.always.append(name)
        part.atom(name, text)
    if rests == "open":
        part.extra += ['param contacts text "S1 S2: A K"', "param releases voltage " + si(RELEASES, "V")]
        part.estimate("That no light shines at %s is an estimate." % words(si(RELEASES, "V")))
    for name, kind, pads in pins:
        top = p.limit("max", name)[1] if name == "A" else None
        part.pin(name, kind, pads, "max " + part.atom("max_a", top) if top else "")
        if top:
            part.limits.append(("max", name, "", top, p.limit("max", name)[2]))
    leak = p.value("leakage", ("most", "typical"))
    if not leak:
        leak = 1e-6
        part.estimate("The document has no leakage: 1 uA at the highest voltage is an estimate.")
    rs = min(5.0, 0.1 * drop / lit)
    start = lit * math.exp(-(drop - lit * rs) / (STEEP * WARM))
    part.model += ["resistor light A lamp ohms " + part.atom("lamp_ohms", si(rs, "ohm")), "diode glows lamp K is %s n %s cj 30pF" % (part.atom("start", "%.3gA" % start), plain(STEEP)),
                   "resistor lead mid S2 ohms " + part.atom("half", si(ohms / 2, "ohm")), "switch contact S1 mid ron %s roff %s%s" % (part.atom("half", si(ohms / 2, "ohm")), part.atom("roff", si(number(volts) / leak, "ohm")), " closed 1" if rests == "closed" else "")]
    across = p.value("capacitance", ("typical", "most"))
    if across:
        part.model.append("capacitor across S1 S2 farads " + part.atom("across", si(across, "F")))
    part.behavior = ['behavior "model/photorelay/photorelay.c" { symbol photorelay_model }']
    part.estimate("How steep its light is, and that this has 30 pF, are estimates; it goes through %s at %s." % (words(si(drop, "V")), words(si(lit, "A"))))
    part.notes.append("It is the worst relay of its kind: it wants the most light, takes the longest and has the most resistance. The light is looked at every 20 us. Between the two currents of its light it stays as it was.")
    better = p.value("light_advised", ("typical", "least", "most"))
    if better:
        part.notes.append("Its document advises %s through the light." % words(si(better, "A")))
    part.notes.append("Left out: that its switch gives way at some voltage above the rated one, that its resistance grows with the warmth, and what goes from one side to the other through the capacitance between them.")
    apart = p.value("isolation", ("least", "typical", "most"))
    if apart:
        part.notes.append("It was tested with %s between both sides for a minute. That is no voltage to work at, and nothing here checks the distance between them." % words(si(apart, "V", 4)))
    part.rate_as_read("volts", "amps", "peak-amps", "junction", "ambient", "esd-hbm")
    part.draw([line[0] for line in part.table])
    part.lands.append("keepout " + between_rows(part))
    part.land_notes.append("No opening: its light shines inside a closed case.")
    part.land_notes.append("Nothing of either side belongs between the rows of pads.")
    most = number(p.limit("max", "A")[1] or "20mA")
    part.told = dict(on=on, off=off, on_time=number(part.atoms["on_time"]), off_time=number(part.atoms["off_time"]), rests=rests == "closed", ohms=ohms, volts=number(volts), amps=number(amps), lit=lit, drop=drop,
                     light=min(max(1.5 * on, lit), 0.9 * most), reverse=number(part.atoms["light_reverse"]))
    return part


def bench(names):
    """It moves in time with the light that surely does it, not before a tenth more than none, stays with a little more than what lets it go, and goes."""
    part = names[0][1][0]
    t, made = part.told, call(names[0][0], names[0][1], part)
    head = "use passive\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\n" % part.path
    rail = min(12.0, 0.8 * t["volts"])
    # A tenth of what it carries, and no resistor that gets hot.
    load = stocked(max(rail / (0.1 * t["amps"]), rail * rail / 0.05))
    wires = ["net V5 5V", "net IN", "net RAIL " + si(rail, "V", 4), "net OUT", "net GND ground", "k: " + made, "V5 -- k.A", "k.K -- IN", "k.S1 -- RAIL", "k.S2 -- OUT", "OUT -- r: Res(%s) -- GND" % si(load, "ohm", 4)]
    # A second one that nobody uses: both ends of its light and of its switch on one net must not end the run.
    idle = ["idle: " + made] + ["idle.%s -- GND" % pin for pin in ("A", "K", "S1", "S2")]
    rig = ["s: BenchSupply", "s.P -- V5", "s.N -- GND", "t: BenchSupply", "t.P -- RAIL", "t.N -- GND", "l: BenchLoad", "l.P -- IN", "l.N -- GND"]

    def device(title, lines, harness):
        return "device %s {\n" % title + "".join("    %s\n" % line for line in lines) + "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n\n"

    lights, dark = 1e3 * t["on_time"], 1e3 * t["off_time"]
    shut, free = "%s.." % si(0.99 * rail * load / (load + t["ohms"]), "V", 4), "..%s" % si(0.02 * rail, "V", 3)
    first, then = (shut, free) if t["rests"] else (free, shut)
    moved, less = 5 + 1.05 * lights + 0.2, 5 + 1.05 * lights + 5
    gone = less + 5 + 1.05 * dark + 0.2
    steps = ["set s.volts 5V", "set t.volts " + si(rail, "V", 4), "expect volts OUT %s from 1ms to 5ms" % first, "at 5ms set l.amps " + si(1.02 * t["on"], "A", 4), "expect volts OUT %s from %sms to %sms" % (then, plain(moved), plain(less)),
             "at %sms set l.amps %s" % (plain(less), si(1.1 * t["off"], "A", 4)), "expect volts OUT %s from %sms to %sms" % (then, plain(less), plain(less + 5)),
             "at %sms set l.amps %s" % (plain(less + 5), si(0.9 * t["off"], "A", 4)), "expect volts OUT %s from %sms to %sms" % (first, plain(gone), plain(gone + 5)),
             "at %sms set l.amps %s" % (plain(gone + 5), si(t["lit"], "A", 4)), "expect volts IN %s..%s from %sms" % (si(5 - t["drop"] - 0.03, "V", 4), si(5 - t["drop"] + 0.03, "V", 4), plain(gone + 5.1))]
    text = "// The light that surely moves it, one that just holds it and one that surely lets it go; and the voltage of its light.\n" + head + device("Test", wires + idle, rig)
    text += "scenario moves for %sms {\n" % plain(gone + 8) + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    nets, lines, supplies, sets = stacked(1.1 * t["volts"])
    # One that rests closed is opened first.
    light = ["V5 -- l: Res(%s) -- k.A" % si(stocked((5 - t["drop"]) / t["light"]), "ohm", 4)] if t["rests"] else ["k.A -- GND"]
    opened = 2 + 1.1 * lights if t["rests"] else 0
    files["wrong/too-much-voltage.nhl"] = "// C004\n// A tenth more across its switch than it bears.\n" + head + "device Wrong {\n    net V5 5V\n    net GND ground\n" + lines + "".join(
        "    %s\n" % line for line in ["k: " + made] + light + ["k.K -- GND", "k.S1 -- " + nets[-1], "k.S2 -- r: Res(1M) -- GND"]) + (
        "    harness {\n        v: BenchSupply\n        v.P -- V5\n        v.N -- GND\n%s    }\n    board { test-points none }\n}\n\n" % supplies) + (
        "scenario breaks for %sms {\n    set v.volts 5V\n%s}\n" % (plain(opened + 5), sets.replace("    set ", "    at %sms set " % plain(opened))))
    many = [line for line in wires if not line.startswith("OUT -- r:")]
    rig = rig + ["d: BenchLoad", "d.P -- OUT", "d.N -- GND"]
    files["wrong/too-much-current.nhl"] = "// S002\n// A tenth more through its switch than it carries for good.\n" + head + device("Wrong", many, rig) + "scenario heats for %sms {\n    set s.volts 5V\n    set t.volts %s\n    set l.amps %s\n    at %sms set d.amps %s\n}\n" % (
        plain(200 + 2 * lights), si(rail, "V", 4), "0A" if t["rests"] else si(t["light"], "A", 4), plain(2 + 1.1 * lights), si(1.1 * t["amps"], "A", 4))
    return files
