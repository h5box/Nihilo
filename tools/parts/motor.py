"""Motors with brushes on two wires, on the model of motor/brushed. Without a gear and without an encoder: what both do stands in few documents."""

import math
from package import Part, call, stacked, words
from sheet import Missing, Product, number, plain, si

GROUP = "motor"
TITLE = "Motor with brushes"
RPM = 2 * math.pi / 60  # rad/s


def small(value, digits=4):
    """The inertia of a rotor is a few ten millionths, and a source has no exponents."""
    return ("%.*f" % (digits - 1 - math.floor(math.log10(value)), value)).rstrip("0").rstrip(".")


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    if [(name, pads) for name, _, pads in pins] != [("M1", ["1"]), ("M2", ["2"])]:
        raise Missing("a model for a motor with more than two wires: " + " ".join(name for name, _, _ in pins))
    if p.value("gear_ratio"):
        raise Missing("a model for a gear of which only the ends are known")
    nominal, free, idle, stall = (p.need(item) for item in ("nominal_voltage", "free_speed", "free_current", "stall_torque"))
    ohms, henries, constant, inertia = (p.need(item) for item in ("resistance", "inductance", "torque_constant", "rotor_inertia"))
    torque, amps = p.need("rated_torque"), p.limit("amps")
    if not amps[1]:
        raise Missing("limits amps")
    wide, long = (p.value(item, ("most", "typical")) for item in ("diameter", "length"))
    if not wide or not long:
        raise Missing("diameter and length")
    # Three numbers of one line: a cell that was read in the wrong column shows here.
    drag, apart = constant * idle, 0.0
    for what, here, said in (("free_speed", (nominal - idle * ohms) / constant, free * RPM), ("stall_torque", constant * nominal / ohms - drag, stall)):
        off = abs(here / said - 1)
        if off > 0.05:
            raise Missing("a %s that fits its resistance and its torque constant" % what)
        apart = max(apart, off)

    part = Part(p, "motor", "%s, with brushes, %s, %s, %s mNm, %s mm across" % (p.number, words(si(nominal, "V")), words(amps[1]), plain(1000 * torque), plain(wide)))
    part.uses = ["motor/brushed"]
    part.extra += ["off-board", "mass " + si(p.need("mass"), "g")]
    for name, _, pads in pins:
        part.pin(name, "passive", pads)
    part.pins.append("pin 3 SHAFT passive")
    part.table.append(("3", "SHAFT", "passive"))
    part.extra.append("port shaft SHAFT { shaft SHAFT }")
    part.params = [("nominal", "voltage"), ("torque", "number")]
    part.atom("nominal", si(nominal, "V"))
    part.atom("torque", small(torque))
    # The model is that of a motor with a gear. Here is none: it turns one for one, loses nothing, and nothing in it can break.
    for name, kind, text in (("ohms", "resistance", si(ohms, "ohm", 4)), ("henries", "inductance", si(henries, "H", 4)), ("rotor", "number", small(inertia)), ("kt", "number", small(constant)),
                             ("drag", "number", small(drag, 3)), ("most", "number", small(100 * stall, 3))):
        part.params.append((name, kind))
        part.always.append(name)
        part.atom(name, text)
    part.extra += ["param gear number 1", "param passes number 1", "param drag-speed number 0"]
    part.model = ["dcmotor turns M1 M2 ohms ohms henries henries kt kt"]
    part.behavior = ['behavior "motor/brushed/bare.c" { symbol gear_motor_model }']
    part.notes.append("Its winding stays at the temperature of the document: a real one that works at its rated torque gets warm, and turns slower than here.")
    if apart > 0.02:
        part.notes.append("The document does not agree with itself: its speed without a load and its stall torque are up to %s %% from what its resistance and its torque constant make, and here those two count." % plain(100 * apart, 2))
    part.notes.append("Left out: wear, the strokes of its commutator, and what its bearings bear.")
    part.rate("amps", amps[1], amps[2])
    part.rate_as_read("peak-amps", "ambient")
    part.body, part.room, part.color = (wide, wide, long), 9.0, "#808080"
    part.told = dict(nominal=nominal, free=free, idle=idle, stall=stall, torque=torque, constant=constant, apart=apart)
    return part


def frame(t, name, group, part, title, head):
    """A motor at a supply that reaches its voltage, and a shaft that can be held."""
    nets, device, harness, full = stacked(t["nominal"])
    text = "%suse world/bench-supply\nuse world/tachometer\nuse %s\n\ndevice %s {\n    net GND ground\n    net RPM\n%s" % (head, part.path, title, device)
    text += "    m: %s\n    m.M1 -- %s\n    m.M2 -- GND\n    harness {\n%s" % (call(name, group, part), nets[-1], harness)
    text += "        t: Tachometer\n        t.SHAFT -- m.SHAFT\n        t.RPM -- RPM\n        t.GND -- GND\n    }\n    board { test-points none }\n}\n\n"
    return text, full


def bench(names):
    """Its speed without a load, and what its rated torque leaves of it and takes."""
    name, group = names[0]
    part = group[0]
    t = part.told
    near = lambda value, share, unit: "%s..%s" % (si(value * (1 - share), unit, 4), si(value * (1 + share), unit, 4))
    text, full = frame(t, name, group, part, "Test", "// Its speed without a load, and with the rated torque what the document's straight line from there to its stall torque has left.\n")
    share = 0.02 + t["apart"]
    left = t["free"] * (1 - t["torque"] / t["stall"])
    text += "scenario turns for 600ms {\n%s" % full
    text += "    expect volts RPM %s from 250ms to 295ms\n    at 300ms set t.load %s\n" % (near(t["free"] / 100, share, "V"), small(t["torque"]))
    text += "    expect volts RPM %s from 500ms\n    expect current s1 %s from 500ms\n}\n" % (near(left / 100, share, "V"), near(t["idle"] + t["torque"] / t["constant"], 0.03, "A"))
    held, full = frame(t, name, group, part, "Wrong", "// S003\n// Something holds its shaft for good.\n")
    held += "scenario held for 400ms {\n    set t.load %s\n%s}\n" % (small(3 * t["stall"]), full)
    return {"main.nhl": text, "wrong/held.nhl": held}
