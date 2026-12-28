"""Motors with three wires and three Hall sensors that a cable leads to a board. The rotor is that of model/brushless."""

import math
from package import Part, call, stacked, words
from sheet import Missing, Product, number, plain, si

GROUP = "motor"
TITLE = "Brushless motor"
# The names a cable has for the three sensors and their supply; here they are the same for all motors.
SENSORS = {"H1": "H1", "H2": "H2", "H3": "H3", "HALL_A": "H1", "HALL_B": "H2", "HALL_C": "H3"}
SUPPLY = ("P5V", "VCC", "VHALL", "VH")
# Where the current goes in and out, and where its field lies, in degrees from U over V to W.
WAYS = {"UV": -30, "UW": 30, "VW": 90, "VU": 150, "WU": 210, "WV": 270}
# What the sensors say H1 first, and between which wires the maker puts the voltage then, where a document has it not.
USUAL = {"001": "WV", "101": "UV", "100": "UW", "110": "VW", "010": "VU", "011": "WU"}
# A voltage that is switched between two wires sees on average so much of the highest voltage that the magnets induce there.
MEAN = 3 / math.pi
RUBS = 0.05  # of the rated torque, where the document has no current without a load
SOURCE = 0.05  # ohm, of world/bench-supply
DRAWS = 15e-3  # A, of three sensors


def steps(p):
    """What the sensors say -> way of the current, and whether the document has it."""
    told = {line.condition["halls"]: line.typical for line in p.lines("step")}
    if told and (sorted(told) != sorted(USUAL) or sorted(told.values()) != sorted(WAYS)):
        raise Missing("six lines `step`, each with another word for the sensors and another way of the current")
    return (told or USUAL), bool(told)


def places(ways):
    """The electrical angle at which each sensor sees the middle of a pole. The magnets turn a quarter behind the field that pulls them,
    so each word of the sensors has its place, and each sensor sees half a turn of them."""
    out = []
    for i in range(3):
        at = [math.radians(WAYS[way] - 90) for halls, way in ways.items() if halls[i] == "1"]
        x, y = sum(math.cos(a) for a in at), sum(math.sin(a) for a in at)
        if len(at) != 3 or abs(math.hypot(x, y) - 2) > 1e-6:
            raise Missing("lines `step` in which each sensor changes twice in a turn")
        out.append(round(math.degrees(math.atan2(y, x))))
    return out


def halved(p, item):
    """From one wire to the star point."""
    line = (p.lines(item) or [None])[0]
    if not line or not line.typical or line.condition.get("between") not in ("wires", "phase"):
        raise Missing(item + ", between wires or of a phase")
    return number(line.typical) / (2 if line.condition["between"] == "wires" else 1)


def build(sheet, row):
    p = Product(sheet, row)
    pins, named = p.pins(), {}
    for name, kind, pads in pins:
        role = SENSORS.get(name.upper()) or ("VHALL" if name.upper() in SUPPLY else name.upper())
        if role in ("U", "V", "W", "H1", "H2", "H3", "VHALL", "GND") and role not in named:
            named[role] = (name, pads)
        elif kind != "no-connect":
            raise Missing("a model for the pin " + name)
    if len(named) != 8:
        raise Missing("a model for these pins: " + " ".join(name for name, _, _ in pins))
    pairs, nominal = p.need("pole_pairs"), p.need("nominal_voltage")
    ohms, henries = halved(p, "resistance"), halved(p, "inductance")
    constant, torque, inertia = p.need("torque_constant"), p.need("rated_torque"), p.need("rotor_inertia")
    amps = p.limit("amps")
    if not amps[1]:
        raise Missing("limits amps")
    ways, told = steps(p)
    at = places(ways)
    idle = p.value("free_current", ("typical", "most"))
    drag = constant * idle if idle else RUBS * torque
    wide = p.value("diameter") or p.size("body_across") or p.size("body_along")
    long = p.value("length")
    if not wide or not long:
        raise Missing("diameter and length")

    part = Part(p, "motor", "%s, brushless with Hall sensors, %s, %s, %s mNm, %s" % (
        p.number, words(si(nominal, "V")), words(amps[1]), plain(1000 * torque), "%s mm across" % plain(wide)))
    part.uses = ["model/brushless"]
    part.extra += ["off-board", "mass " + si(p.need("mass"), "g")]
    for role in ("U", "V", "W"):
        part.pin(role, "passive", named[role][1])
    least, most, page = p.limit("operating", named["VHALL"][0])
    if least and most:
        part.limits.append(("operating", "VHALL", least, most, page))
    else:
        least, most = "4.5V", "5.5V"
        part.limits.append(("operating", "VHALL", "", "", "-"))
        part.estimate("Its sensors want 5 V within a tenth: %s." % ("the document has the 5 V alone" if named["VHALL"][0] == "P5V" else "the document has no number"))
    part.pin("VHALL", "power-in", named["VHALL"][1], "draws %s operating %s..%s" % (si(DRAWS, "A"), least, most))
    for role in ("H1", "H2", "H3"):
        part.pin(role, "open-drain", named[role][1])
    part.pin("GND", "ground", named["GND"][1])
    loose = [pad for name, kind, pads in pins if kind == "no-connect" for pad in pads]
    for i, pad in enumerate(loose):
        part.pin("NC" if len(loose) == 1 else "NC%d" % (i + 1), "no-connect", [pad])
    used = {int(pad) for pad, _, _ in part.table}
    part.pins.append("pin %d SHAFT passive" % (max(used) + 1))
    part.table.append((str(max(used) + 1), "SHAFT", "passive"))
    part.extra += ["port phases PHASES { u U; v V; w W }", "port shaft SHAFT { shaft SHAFT }"]
    part.extra += ["param pairs number %s" % plain(pairs), "param inertia number %s" % plain(inertia, 4), "param drag number %s" % plain(drag, 3)]
    part.extra += ["param at-%d number %d" % (i + 1, one) for i, one in enumerate(at)] + ["param works voltage %s" % si(0.8 * number(least), "V", 3)]
    # The document tells torque for a direct current that is switched from wire to wire; the element counts from the amplitude of three sines.
    kt = constant / MEAN * math.sqrt(3) / 2
    part.model = ["pmsm windings U V W ohms %s henries %s kt %s poles %s" % (si(ohms, "ohm", 4), si(henries, "H", 4), plain(kt, 4), plain(2 * pairs))]
    part.behavior = ['behavior "model/brushless/halls.c" { symbol brushless_model }']
    part.notes.append("The torque constant of the document, %s Nm/A, is taken for that of a direct current switched from wire to wire by the sensors." % plain(constant))
    part.notes.append("Left out: heat, iron that saturates, teeth that hold the rotor, and which way round is positive seen from the shaft.")
    if p.text("winding") == "delta":
        part.notes.append("Its windings are a delta; the model has the star that behaves alike between the wires.")
    if not told:
        part.estimate("How its sensors stand to the windings the document does not say: as in other motors of this maker is an estimate.")
    if not idle:
        part.estimate("What it takes to turn it without a load, %s %% of its rated torque, is an estimate." % plain(100 * RUBS))
    elif not p.value("free_current", ("typical",)):
        part.notes.append("What it takes to turn it without a load is the most that the document allows.")
    part.estimate("That its sensors are switches to ground, which need a resistor to a supply each, and together draw %s, is an estimate." % words(si(DRAWS, "A")))
    free = p.value("free_speed")
    if free:
        here = 30 / math.pi * (nominal - 2 * ohms * drag / constant) / constant
        if abs(here / free - 1) > 0.1:
            part.notes.append("The document does not agree with itself: by its torque constant it would turn at some %d rpm without a load, and it says %d." % (round(here, -2), free))
    part.rate("volts", p.limit("volts")[1], p.limit("volts")[2])
    part.rate("amps", amps[1], amps[2])
    part.rate_as_read("peak-amps", "ambient")
    part.body, part.room, part.color = (wide, wide, long), 9.0, "#404040"
    part.told = dict(pairs=pairs, nominal=nominal, ohms=ohms, constant=constant, torque=torque, amps=number(amps[1]), ways=ways, free=free, drag=drag, sensors=number(most))
    return part


def bench(names):
    """The torque of its rated current at a shaft that stands, and its speed without a load behind six switches that follow its sensors."""
    name, group = names[0]
    part = group[0]
    t = part.told
    nets, device, harness, full = stacked(t["nominal"])
    bus, volts = nets[-1], t["amps"] * (2 * t["ohms"] + 2e-3 + SOURCE)
    scale = float("%.2g" % (5 / t["torque"]))
    order = list(WAYS)
    # H1 is the lowest bit there.
    said = {int(halls[::-1], 2): 1 + order.index(way) for halls, way in t["ways"].items()}
    text = "// It is held where the current from U to V pulls most, and then runs alone: its document says how much, %s Nm/A, and how fast.\n" % plain(t["constant"])
    text += "use passive\nuse world/bench-supply\nuse world/bench-motor\nuse %s\n\ndevice Test {\n    net GND ground\n    net LOGIC 5V\n    net TORQUE\n    net SPEED\n%s" % (part.path, device)
    text += "    m: %s\n    m.VHALL -- LOGIC\n    m.GND -- GND\n" % call(name, group, part)
    text += "".join("    net H%d\n    LOGIC -- r%d: Res(4.7k) -- H%d -- m.H%d\n" % (i, i, i, i) for i in (1, 2, 3))
    text += "    harness {\n%s        logic: BenchSupply\n        logic.P -- LOGIC\n        logic.N -- GND\n" % harness
    text += "        six: BenchSixStep(%s)\n        six.P -- %s\n        six.N -- GND\n" % (", ".join("s%d: %d" % one for one in sorted(said.items())), bus)
    text += "".join("        six.%s -- m.%s\n" % (one, one) for one in ("U", "V", "W")) + "".join("        six.H%d -- H%d\n" % (i, i) for i in (1, 2, 3))
    text += "        shaft: BenchShaft(scale: %s)\n        shaft.SHAFT -- m.SHAFT\n        shaft.GND -- GND\n        shaft.TORQUE -- TORQUE\n        shaft.SPEED -- SPEED\n    }\n    board { test-points none }\n}\n" % plain(scale)
    # What stands may be held back by its friction, one way or the other.
    most, rubs = t["constant"] / MEAN * t["amps"] * scale, t["drag"] * scale
    text += "\nscenario holds for 60ms {\n    set logic.volts 5V\n    set shaft.angle %sdeg\n" % plain(round(-120 / t["pairs"], 4))
    text += "".join("    set s%d.volts 0V\n" % (i + 1) for i in range(1, len(nets)))
    text += "    at 10ms set s1.volts %s\n    expect volts TORQUE %s..%s from 50ms\n}\n" % (si(volts, "V", 4), si(0.98 * most - rubs, "V", 4), si(1.01 * most + rubs, "V", 4))
    if t["free"]:
        begin = "".join("    set s%d.volts 0V\n    at 1ms set s%d.volts %s over 200ms\n" % (i + 1, i + 1, si(t["nominal"] / len(nets), "V", 5)) for i in range(len(nets)))
        text += "\nscenario runs-alone for 400ms {\n    set logic.volts 5V\n    set shaft.hold 0\n%s" % begin
        text += "    expect volts SPEED %s..%s from 350ms\n}\n" % (si(0.8 * t["free"] / 1000, "V", 4), si(1.2 * t["free"] / 1000, "V", 4))
    return {"main.nhl": text, "wrong/sensors-too-high.nhl": """// C003
// A fifth more than its sensors work at.
use passive
use world/bench-supply
use %s

device Wrong {
    net GND ground
    net LOGIC %s
    m: %s
    m.VHALL -- LOGIC
    m.GND -- GND
    LOGIC -- r1: Res(4.7k) -- m.H1
    LOGIC -- r2: Res(4.7k) -- m.H2
    LOGIC -- r3: Res(4.7k) -- m.H3
    harness {
        logic: BenchSupply
        logic.P -- LOGIC
        logic.N -- GND
    }
    board { test-points none }
}
""" % (part.path, si(1.2 * t["sensors"], "V", 3), call(name, group, part))}
