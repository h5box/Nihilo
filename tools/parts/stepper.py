"""Stepping motors with two windings on four wires, on the model of model/stepper."""

import math
from package import Part, call, words
from motor import small
from sheet import Missing, Product, number, plain, si

GROUP = "motor"
TITLE = "Stepping motor"
WIRES = ["A+", "A-", "B+", "B-"]
# Of the holding torque. No document tells what its bearings take. An estimate.
DRAG = 0.02


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    if [p.raw[name] for name, _, _ in pins] != WIRES:
        raise Missing("a model for a motor with other wires than A+ A- B+ B-: " + " ".join(p.raw[name] for name, _, _ in pins))
    if p.value("phases") != 2:
        raise Missing("a model for a motor that has not two windings")
    if p.value("gear_ratio") or p.value("lead"):
        raise Missing("a model for a motor with a gear or a spindle")
    step, holding, ohms, henries, inertia = (p.need(item) for item in ("step", "holding_torque", "resistance", "inductance", "rotor_inertia"))
    if abs(step - 1.8) > 1e-9:
        raise Missing("a bench for steps of %s degrees" % plain(step))
    amps = p.limit("amps")
    if not amps[1]:
        raise Missing("limits amps")
    wide, long = (p.value(item, ("most", "typical")) for item in ("frame", "length"))
    if not wide or not long:
        raise Missing("frame and length")
    rated, detent = number(amps[1]), p.value("detent_torque") or 0.0
    # Both windings have the rated current when it holds so much: their fields stand square to each other.
    kt = holding / (math.sqrt(2) * rated)

    part = Part(p, "motor", "%s, stepping motor, %s degrees, %s, %s Nm, %s mm across" % (p.number, plain(step), words(amps[1]), plain(holding), plain(wide)))
    part.uses = ["model/stepper"]
    part.extra.append("off-board")
    if p.value("mass"):
        part.extra.append("mass " + si(p.value("mass"), "g"))
    for (name, _, pads), to in zip(pins, ("AP", "AN", "BP", "BN")):
        part.pin(to, "passive", pads)
    part.pins.append("pin 5 SHAFT passive")
    part.table.append(("5", "SHAFT", "passive"))
    part.extra.append("port shaft SHAFT { shaft SHAFT }")
    part.params = [("torque", "number")]
    part.atom("torque", small(holding))
    for name, kind, text in (("ohms", "resistance", si(ohms, "ohm", 4)), ("henries", "inductance", si(henries, "H", 4)), ("rotor", "number", small(inertia)), ("kt", "number", small(kt)),
                             ("drag", "number", small(DRAG * holding, 2)), ("detent", "number", small(detent) if detent else "0")):
        part.params.append((name, kind))
        part.always.append(name)
        part.atom(name, text)
    part.extra.append("param teeth number %s" % plain(360 / (4 * step)))
    part.model = ["inductor la AP ma henries henries", "supply ea ma AN volts 0V ohms ohms", "inductor lb BP mb henries henries", "supply eb mb BN volts 0V ohms ohms"]
    part.behavior = ['behavior "model/stepper/stepper.c" { symbol stepper_model }']
    part.notes.append("Torque for each ampere, and volts for each rad/s, follow from the holding torque: both windings have the rated current then.")
    part.notes.append("Left out: iron that saturates and what it loses in a quick field. So a real one has less torque at high speed than here; the torque over the speed of its maker counts.")
    part.notes.append("Forward is where the field goes from winding A to winding B, and for that the documents draw clockwise, seen on the face with the shaft.")
    if not detent:
        part.notes.append("The document has no torque without current: here the shaft turns freely then.")
    part.estimate("What its bearings take is an estimate: 2 % of the holding torque.")
    part.rate("amps", amps[1], amps[2])
    part.rate_as_read("ambient")
    colours = p.text("colours")
    if colours and colours not in ("-", "?"):
        part.notes.append("Its wires, in the order AP AN BP BN, as the document has them: %s." % colours)
    part.body, part.room, part.color = (wide, wide, long), 9.0, "#303030"
    part.told = dict(holding=holding, ohms=ohms, henries=henries, amps=rated, detent=detent, inertia=inertia)
    return part


def frame(name, group, part, title, head):
    text = "%suse world/bench-stepper\nuse %s\n\ndevice %s {\n    net GND ground\n    net PLACE\n    net AMPS\n    m: %s\n" % (head, part.path, title, call(name, group, part))
    text += "    harness {\n        b: BenchStepper\n"
    text += "".join("        b.%s -- m.%s\n" % (pin, pin) for pin in ("AP", "AN", "BP", "BN", "SHAFT"))
    return text + "        b.PLACE -- PLACE\n        b.AMPS -- AMPS\n        b.GND -- GND\n    }\n    board { test-points none }\n}\n\n"


def bench(names):
    """Its current and how it rises, a turn of its shaft, and that it holds what the document says and no more."""
    name, group = names[0]
    part = group[0]
    t = part.told
    near = lambda value, share, unit: "%s..%s" % (si(value * (1 - share), unit, 4), si(value * (1 + share), unit, 4))
    ohms = t["ohms"] + 0.002
    volts, tau = t["amps"] * t["ohms"], t["henries"] / ohms
    text = frame(name, group, part, "Test", "// What is expected is reckoned from the numbers of the document: V / R, L / R, and the sine of a field that pulls at magnets.\n")
    length = math.ceil(10 + 1e4 * tau)
    rises = t["amps"] * (1 - math.exp(-1))
    text += "scenario rises for %dms {\n    at 1ms set b.volts %s\n" % (length, si(volts, "V", 4))
    text += "    expect volts AMPS %s from %sus to %sus\n" % (near(rises, 0.06, "V"), plain(1000 + 0.99e6 * tau + 50, 6), plain(1000 + 1.01e6 * tau + 50, 6))
    text += "    expect volts AMPS %s from %dms\n}\n\n" % (near(t["amps"], 0.02, "V"), length - 1)
    # A field that turns with both windings at the rated current has the root of two times as many volts as one of them.
    whole = si(volts * math.sqrt(2), "V", 4)
    text += "// A whole turn and back again.\nscenario turns for 2600ms {\n    set b.volts %s\n    set b.hertz 200Hz\n    at 100ms set b.to 200\n" % whole
    text += "    expect volts PLACE 199.95V..200.05V from 1300ms to 1400ms\n    at 1400ms set b.to 0\n    expect volts PLACE -0.05V..0.05V from 2550ms\n}\n\n"
    text += "// Pulled at, little by little, since a sudden pull swings beyond; then by a tenth more than it holds. In the middle of a step both\n// windings have the rated current, which is how a holding torque is measured.\nscenario holds for 1100ms {\n    set b.to 0.5\n    set b.volts %s\n" % whole
    for i, share in enumerate((0.4, 0.7, 0.9)):
        text += "    at %dms set b.nm %s\n" % (100 + 300 * i, small(share * t["holding"]))
        # Where the torque of the field and of the teeth together is the load, half of what the bearings take to either side.
        places = [lag(t, share + off) for off in (-DRAG, DRAG)]
        text += "    expect volts PLACE %s..%s from %dms to %dms\n" % (si(0.49 - places[1], "V", 4), si(0.51 - places[0], "V", 4), 350 + 300 * i, 399 + 300 * i)
    text += "    at 1000ms set b.nm %s\n    expect volts PLACE ..-4V from 1090ms\n}\n" % small((1.1 + t["detent"] / t["holding"]) * t["holding"])
    hot = frame(name, group, part, "Wrong", "// S003\n// Twice its rated current for good.\n")
    hot += "scenario hot for 400ms {\n    set b.volts %s\n}\n" % si(2 * volts * math.sqrt(2), "V", 4)
    return {"main.nhl": text, "wrong/twice-the-current.nhl": hot}


def lag(t, share):
    """How many full steps the shaft stays behind a field with both windings on that it holds with this share of its holding torque."""
    low, high = 0.0, math.pi / 2
    for _ in range(60):
        middle = (low + high) / 2
        # The field stands in the middle of a step, where the teeth would push the shaft to either side.
        torque = math.sin(middle) - t["detent"] / t["holding"] * math.sin(4 * middle)
        low, high = (middle, high) if torque < share else (low, middle)
    return low / (math.pi / 2)
