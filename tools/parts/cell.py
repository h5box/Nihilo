"""Round cells without a protection of their own, on model/cell."""

from package import Part, call, words
from sheet import Missing, Open, Product, number, si

GROUP = "battery"
TITLE = "Cell"
AGAIN = ("li-ion", "lifepo4")  # those that a charger fills again
ONCE = ("lithium-primary", "alkaline")
USED = (100, 80, 60, 40, 20, 0)  # % that is gone, as the element of the circuit counts it from empty to full


def amperes(text, capacity):
    """`0.2C` of a cell of so many Ah, or a current."""
    return float(text[:-1]) * capacity if text.endswith("C") else number(text)


def rest(p, capacity, ohms):
    """The voltage at rest from empty to full: the curve, and what its current loses in the cell."""
    found = {}
    for line in p.lines("discharge_curve"):
        used, rate = line.condition.get("used", "-"), line.condition.get("rate", "-")
        if used != "-" and rate != "-" and line.typical:
            found[round(100 * number(used))] = number(line.typical) + ohms * amperes(rate, capacity)
    if set(USED) - set(found):
        raise Missing("discharge_curve at " + ", ".join("%d %%" % used for used in USED if used not in found))
    volts = [found[used] for used in USED]
    if any(b < a - 1e-9 for a, b in zip(volts, volts[1:])):
        raise Missing("a discharge_curve that falls")
    return volts


def build(sheet, row):
    p = Product(sheet, row)
    chemistry = p.text("chemistry")
    if chemistry not in AGAIN + ONCE:
        raise Missing("a model for the chemistry `%s`: it knows %s" % (chemistry, ", ".join(AGAIN + ONCE)))
    if p.text("protection") != "no" or p.text("plug"):
        raise Missing("a model for a cell with a protection or a plug")
    pins = p.pins()
    if [(name, pads) for name, _, pads in pins] != [("PLUS", ["1"]), ("MINUS", ["2"])]:
        raise Missing("pins PLUS and MINUS")
    capacity = p.need("capacity") / 1.0
    line = next((one for one in p.lines("dc_ohms") + p.lines("ac_ohms") if one.typical or one.most), None)
    if not line:
        raise Missing("dc_ohms: how far its voltage falls under a load")
    ohms = number(line.typical or line.most)
    volts = rest(p, capacity, ohms)
    amps = p.limit("amps")
    if not amps[1]:
        raise Missing("limits amps")
    length, wide, high = p.size("body_across", ("most",)), p.size("body_along", ("most",)), p.size("height", ("most",))
    if not length or not wide or abs(wide - (high or 0)) > 0.05:
        raise Missing("the length and the diameter of a round cell")
    mass = p.need("mass")
    nominal, cutoff = p.need("nominal_voltage"), p.need("cutoff_voltage")

    part = Part(p, "battery", "%s, %s, %s down to %s, %s, bare cell without protection" % (p.number, words(si(nominal, "V")), words(si(capacity, "Ah")), words(si(cutoff, "V")), words(si(number(amps[1]), "A"))))
    part.uses = ["model/cell"]
    part.color = "#2f6f4f"
    part.extra += ["off-board", "mass " + si(mass, "g"), "param contacts resistance 0ohm"]
    if chemistry in AGAIN:
        most, end = p.need("charge_current", ("most", "typical")), p.need("charge_voltage")
        air = (p.lines("charge_ambient") or [None])[0]
        if not air or not air.least or not air.most:
            raise Missing("charge_ambient, both ends")
        coldest, warmest = number(air.least), number(air.most)
        part.notes.append("Nothing in it opens the circuit: a board has to protect it, and it says when it is charged too fast, too far, in the cold or emptied too far.")
        if not p.lines("charge_current")[0].most:
            part.notes.append("The document has one current to charge it: more than that is called too much.")
    else:
        most, end, coldest, warmest = 0.0, 0.0, 0.0, 0.0
        part.notes.append("It cannot be charged, and says so when more than 10 uA flow into it.")
    part.extra += ["param charge_amps current " + si(most, "A"), "param charge_volts voltage " + si(end, "V"), "param coldest temperature %gC" % coldest, "param warmest temperature %gC" % warmest,
                   "param empty_volts voltage " + si(cutoff, "V")]
    part.pin("PLUS", "power-out", ["1"])
    part.pin("MINUS", "passive", ["2"], "required")
    part.extra += ['stimulus connected 1 0..1 "put it into the holder"', 'stimulus turned 0 0..1 passing "put it in the wrong way round"', 'stimulus charge 1 0..1 passing "how full it is at the start"']
    curve = " ".join("v%d %s" % (100 - used, si(one, "V", 4)) for used, one in zip(USED, volts))
    part.model = ["battery cell CELL BOTTOM %s ohms %s coulombs %s charge charge" % (curve, si(ohms, "ohm"), ("%.6g" % (3600 * capacity))),
                  "resistor gauge CELL BOTTOM ohms 10Mohm", "resistor ends CELL TOP ohms 1uohm"]
    part.model += ["switch %s %s %s ron 10uohm roff 1Gohm" % one for one in (("right_p", "TOP", "PLUS"), ("right_n", "BOTTOM", "MINUS"), ("wrong_p", "TOP", "MINUS"), ("wrong_n", "BOTTOM", "PLUS"))]
    part.behavior = ['behavior "model/cell/cell.c" { symbol cell_model }']
    part.notes.append("The voltage at rest is the curve of the document at %s, with what that current loses in the cell put back." % words(p.lines("discharge_curve")[0].condition["rate"]))
    if not p.lines("dc_ohms"):
        part.estimate("The document has its resistance at 1 kHz alone: that a load which stays finds no more is an estimate, and it finds more.")
    part.notes.append("Left out: that it warms itself, grows weak in the cold and recovers when it rests.")
    part.rate("amps", amps[1], amps[2])
    part.rate_as_read("ambient")
    if chemistry in AGAIN:
        part.ratings["charge-ambient"] = "%gC..%gC" % (coldest, warmest)
    part.body, part.room = (length, wide, high), 9.0
    part.told = dict(capacity=capacity, ohms=ohms, volts=volts, amps=number(amps[1]), charge=most, coldest=coldest, nominal=nominal, again=chemistry in AGAIN)
    return part


FRAME = """use passive
use world/bench-supply
use world/bench-load
use %s

device %s {
    net GND ground
    net CELL %s
    net HIGH 5V
    cell: %s
    cell.PLUS -- CELL
    cell.MINUS -- GND
    CELL -- r: Res(100k) -- GND
    HIGH -- idle: Res(10k) -- GND
    harness {
        load: BenchLoad
        load.P -- CELL
        load.N -- GND
        high: BenchSupply
        high.P -- HIGH
        high.N -- GND
        fill: BenchLoad
        fill.P -- HIGH
        fill.N -- CELL
    }
    board { test-points none }
}
"""


def bench(names):
    """At rest as full and with a fifth gone, with a load, and the wrong way round; what it must not get."""
    name, group = names[0]
    part = group[0]
    t = part.told
    frame = lambda title: FRAME % (part.path, title, si(t["nominal"], "V"), call(name, group, part))
    full, later = t["volts"][-1], t["volts"][3]
    amps = min(t["amps"], 0.3 * later / t["ohms"], 20.0) / 2
    near = lambda v: "%s..%s" % (si(v - 0.004, "V", 5), si(v + 0.004, "V", 5))
    text = "// Its curve at rest, what a load takes from it, and the wrong way round.\n" + frame("Test")
    text += "\nscenario full for 0.4s {\n    set high.volts 0V\n    at 0.2s set cell.turned 1\n    expect volts CELL %s from 50ms to 0.2s\n    expect volts CELL -%s..-%s from 0.25s\n}\n" % (near(full), si(full + 0.004, "V", 5), si(full - 0.004, "V", 5))
    text += "\nscenario used for 0.4s {\n    set high.volts 0V\n    set cell.charge 0.6\n    at 0.2s set load.amps %s\n    expect volts CELL %s from 50ms to 0.2s\n    expect volts CELL %s from 0.25s\n}\n" % (si(amps, "A", 4), near(later), near(later - amps * t["ohms"]))
    files = {"main.nhl": text}
    if t["again"]:
        # A load on the bench does not draw dozens of amperes over the last volt.
        high = "12V" if t["charge"] > 15 else "5V"
        files["wrong/too-fast.nhl"] = "// S002\n// A tenth more than its maker lets in.\n" + frame("Wrong").replace("HIGH 5V", "HIGH " + high) + "\nscenario fill for 0.5s {\n    set high.volts " + high + "\n    set cell.charge 0.5\n    set fill.amps %s\n}\n" % si(1.1 * t["charge"], "A", 4)
        files["wrong/in-frost.nhl"] = "// S002\n// A gentle current, but colder than its maker allows.\n" + frame("Wrong") + "\nscenario fill for 0.5s {\n    set high.volts 5V\n    set cell.charge 0.5\n    ambient %gC\n    set fill.amps %s\n}\n" % (t["coldest"] - 10, si(0.1 * t["charge"], "A", 4))
    else:
        files["wrong/charged.nhl"] = "// S002\n// Nothing may flow into it.\n" + frame("Wrong") + "\nscenario fill for 0.5s {\n    set high.volts 5V\n    set cell.charge 0.5\n    set fill.amps 10mA\n}\n"
    return files
