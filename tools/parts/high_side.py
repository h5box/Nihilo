"""Switches to the supply that tell the current of their load at a pin, on model/high-side."""

from case import case_name
from linear_regulator import levels
from package import Part, call, derived_watts, lockout, words
from sheet import Missing, number, plain, si

# The names that model/high-side knows.
INPUTS, ASKS, SENSES, LIMITS = ("IN", "INPUT"), ("DIAG_EN", "DEN", "SEN"), ("CS", "IS", "MULTISENSE"), ("CL",)
# What stands at a pin whose resistor sets the limit, while the model measures that.
SET_OHMS = 1e3
# The supply of the bench and its ohms.
SUPPLY, BEHIND = 12.0, 0.05
HELD = 0.5


def takes(pins):
    return any(name.upper() in ASKS for name, kind, _ in pins if kind == "input") and any(name.upper() in SENSES for name, kind, _ in pins if kind == "analog")


def build(sheet, p):
    pins, called = p.called(p.pins(), SEN=("SEn",), MULTISENSE=("MultiSense",))
    find = lambda names, kind: next((name for name, what, _ in pins if name in names and what == kind), None)
    asks, sense, limits = find(ASKS, "input"), find(SENSES, "analog"), find(LIMITS, "analog")
    only = {kind: [name for name, what, _ in pins if what == kind] for kind in ("power-in", "power-out", "ground", "input")}
    way_in = find(INPUTS, "input")
    grounds = [name for name in only["ground"] if name != "EP"]
    if len(only["power-in"]) != 1 or len(only["power-out"]) != 1 or len(grounds) != 1 or len(only["input"]) != 2 or not way_in:
        raise Missing("a model for a high side with these pins")
    vin, out, gnd = only["power-in"][0], only["power-out"][0], grounds[0]
    if vin not in ("VS", "VCC"):
        raise Missing("a model for a supply pin with the name " + vin)
    line = next((one for one in p.lines("on_ohms") if one.typical), None)
    ratio, fault, top_amps = p.need("sense_ratio"), p.need("sense_fault_amps"), p.value("limit_current", ("typical",))
    if not line:
        raise Missing("on_ohms")
    if not top_amps:
        ends = p.lines("limit_current")
        if not ends or not ends[0].least or not ends[0].most:
            raise Missing("limit_current")
        top_amps = (number(ends[0].least) + number(ends[0].most)) / 2
    ohms = number(line.typical)
    amps = p.limit("amps")[1]
    low, top, page = p.limit("operating", vin)
    if not low or not top:
        raise Missing("limits operating " + vin)
    quiet, rest = p.value("quiescent_current", ("typical", "most")), p.value("shutdown_current", ("typical", "most")) or 0.0
    if quiet is None:
        raise Missing("quiescent_current")
    part = Part(p, "other", "%s, to the supply, %s, %s%s, tells its current, %s" % (p.number, words(top), words(amps) + ", " if amps else "", words(si(ohms, "ohm")), case_name(p)))
    part.uses = ["passive", "model/high-side"]
    part.notes += called
    high, down = levels(p, way_in)
    told = p.value("sense_fault_volts")
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if "over-supply" in text:
            text = "supply %s " % vin + text
        if name == vin:
            text = "operating %s..%s %s" % (low, top, text)
            part.limits.append(("operating", vin, low, top, page))
        elif name == out:
            text = "operating 0V..%s %s" % (top, text)
            part.limits.append(("operating", out, "", "", "-"))
        elif name in (way_in, asks):
            text = "vih %s vil %s %s" % (si(high, "V"), si(down, "V"), text) + ("" if p.value("enable_ohms") else " required")
        elif name == limits:
            text += " required"
        elif name == sense or kind in ("analog", "open-drain"):
            text += " optional"
        part.pin(name, kind, pads, text.strip())
    found = (p.lines("input_capacitor") or [None])[0]
    if found and (found.typical or found.least):
        part.needs.append("need decoupling %s %s within 5mm" % (vin, part.capacitor(found.typical or found.least, min(number(top), 50.0) if number(top) > 30 else 0.0)))
    part.extra.append('param open-while-low text "%s %s: %s"' % (vin, out, way_in))
    values = [("quiet current", si(quiet, "A", 4)), ("mirror number", plain(1 / ratio, 5)), ("fault current", si(fault, "A")), ("most current", si(top_amps, "A"))]
    share = p.value("limit_constant") if limits else None
    if limits and not share:
        raise Missing("limit_constant")
    if limits:
        stands = p.need("limit_volts")
        values += [("set_volts voltage", si(stands, "V", 4)), ("set_ohms resistance", si(SET_OHMS, "ohm")), ("set_share number", plain(share, 5))]
        part.notes.append("A resistor at %s lowers the limit to %s V divided by it; on ground it has its own." % (limits, plain(share)))
    part.extra += ["param %s %s" % one for one in values]
    part.model.append("switch pass %s %s ron %s roff 1Gohm limit %s closed 0" % (vin, out, part.atom("ron", si(ohms, "ohm")), part.atom("limit", si(top_amps, "A"))))
    clamp = p.value("clamp", ("typical", "least"))
    part.model.append("diode back %s %s is 1e-9A rs %s%s" % (out, vin, part.atom("back", si(ohms / 2, "ohm", 2)), " bv %s" % si(clamp, "V") if clamp else ""))
    part.estimate("The body diode of its transistor, from the output to the supply, is an estimate.")
    if clamp:
        part.notes.append("A coil that it lets go draws its output below ground until %s stand across it." % words(si(clamp, "V")))
    else:
        part.notes.append("Left out: how far a coil that it lets go may draw its output below ground. Give it a diode.")
    part.model.append("load mirror %s %s amps 0A volts_min 1V" % (vin, sense))
    if told:
        part.model.append("diode ends %s %s is 1e-12A rs 10ohm bv %s" % (gnd, sense, si(told, "V")))
    if limits:
        part.model.append("supply set %s %s volts %s ohms %s" % (limits, gnd, si(stands, "V", 4), si(SET_OHMS, "ohm")))
    if p.value("enable_ohms"):
        part.model += ["resistor pull_%s %s %s ohms %s" % (name.lower(), name, gnd, si(p.value("enable_ohms"), "ohm", 4)) for name in (way_in, asks)]
    if rest:
        part.model.append("load self %s %s amps %s volts_min 0.8V" % (vin, gnd, si(rest, "A")))
    begins, ends_ = lockout(part, number(low))
    part.behavior = ['behavior "model/high-side/high.c" { symbol high_side; supply %s on %s off %s }' % (vin, si(begins, "V"), si(ends_, "V"))]
    if p.value("on_delay", ("typical", "most")):
        part.notes.append("Left out: that it waits %s before its output rises, and the slope of that, which takes some ten microseconds; and what it says while nothing is connected." % words(si(p.value("on_delay", ("typical", "most")), "s")))
    part.notes.append("In a short the model holds the current at the limit, and %s tells that; left out: that it gets hot, lets go and tries again. S003 says what the part bears." % sense)
    if p.value("shutdown_temperature"):
        part.notes.append("Left out: that it switches off at %s C." % plain(p.value("shutdown_temperature")))
    part.rate_as_read("amps", "theta-ja", "junction", "ambient", "esd-hbm")
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja")
    part.to_board("theta_jc_bottom", "theta_jb")
    part.guess_board()
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    flow = min(0.5 * number(amps) if amps else 1.0, 5.0)
    # So that the pin has 2 V with this current, or four fifths of that at which it ends.
    part.told = dict(vin=vin, out=out, grounds=only["ground"], way_in=way_in, asks=asks, sense=sense, limits=limits, ohms=ohms, clamp=clamp, flow=flow, ratio=ratio, loads=2.0 * ratio / flow, fault=fault, told=told, most=top_amps, high=high, rest=rest,
                     share=share, absolute=p.limit("absolute", vin)[1])
    return part


def board(name, group, part, n, resistor=None):
    """(lines of the device, lines of the harness) with one part; `resistor` lowers its limit."""
    t = part.told
    device = ["net V%s %s" % (n, si(SUPPLY, "V")), "net O%s" % n, "net I%s 5V" % n, "net D%s 5V" % n, "net M%s" % n, "u%s: %s" % (n, call(name, group, part))]
    device += ["u%s.%s -- %s%s" % (n, pin, net, n) for pin, net in ((t["vin"], "V"), (t["out"], "O"), (t["way_in"], "I"), (t["asks"], "D"), (t["sense"], "M"))] + ["u%s.%s -- GND" % (n, one) for one in t["grounds"]]
    harness = []
    for one, net in (("s", "V"), ("i", "I"), ("d", "D")):
        harness += ["%s%s: BenchSupply" % (one, n), "%s%s.P -- %s%s" % (one, n, net, n), "%s%s.N -- GND" % (one, n)]
    harness += ["a%s: BenchLoad" % n, "a%s.P -- O%s" % (n, n), "a%s.N -- GND" % n, "r%s: BenchOhms(%s)" % (n, si(t["loads"], "ohm", 4)), "r%s.A -- M%s" % (n, n), "r%s.B -- GND" % n,
                "o%s: BenchOhms(10kohm)" % n, "o%s.A -- O%s" % (n, n), "o%s.B -- GND" % n]
    if t["limits"] and resistor:
        device += ["net L%s" % n, "u%s.%s -- L%s" % (n, t["limits"], n)]
        harness += ["q%s: BenchOhms(%s)" % (n, si(resistor, "ohm", 4)), "q%s.A -- L%s" % (n, n), "q%s.B -- GND" % n]
    elif t["limits"]:
        device.append("u%s.%s -- GND" % (n, t["limits"]))
    return device, harness


def bench(names):
    """It gives its load what its ohms leave, tells the current while it is asked, and holds a limit and says so."""
    name, group = names[0]
    part = group[0]
    t = part.told
    device, harness = board(name, group, part, "1")
    left = [SUPPLY - t["flow"] * (BEHIND + t["ohms"] * share) for share in (1.1, 0.9)]
    steps = ["set s1.volts %s" % si(SUPPLY, "V"), "set i1.volts 0V", "set d1.volts 5V", "expect volts O1 -50mV..0.1V from 1ms to 2ms", "expect volts M1 ..20mV from 1ms to 2ms",
             "at 2ms set i1.volts 5V", "at 5ms set a1.amps %s" % si(t["flow"], "A"), "expect volts O1 %s..%s from 6ms to 8ms" % (si(left[0] - 2e-3, "V", 5), si(left[1] + 2e-3, "V", 5)),
             # 2 V by the choice of the resistor; what the model takes for no change and for its steps is 1 %.
             "expect volts M1 1.96V..2.04V from 6ms to 8ms", "at 8ms set d1.volts 0V", "expect volts M1 ..20mV from 9ms to 10ms", "at 10ms set d1.volts 5V", "at 10ms set a1.amps %s" % si(t["flow"] / 2, "A"),
             "expect volts M1 0.97V..1.03V from 11ms to 12ms", "at 12ms set a1.amps 0A", "at 13ms set i1.volts 0V", "expect volts M1 ..20mV from 15ms to 16ms"]
    if t["rest"]:
        steps.append("expect current s1 %s..%s from 15ms to 16ms" % (si(0.9 * t["rest"], "A", 3), si(1.1 * t["rest"] + 1e-6, "A", 3)))
    last = 16.0
    if t["limits"]:
        # Short enough that the heat of it stays below what the part bears on the average: a limit of HELD amperes, twice as much is asked for.
        a, b = board(name, group, part, "2", t["share"] / HELD)
        device, harness = device + a, harness + b
        says = min(t["told"] or 1e9, t["fault"] * t["loads"], SUPPLY - 1.0)
        steps += ["set s2.volts %s" % si(SUPPLY, "V"), "set i2.volts 5V", "set d2.volts 5V", "at 5ms set a2.amps %s" % si(2 * HELD, "A"), "expect current s2 %s..%s from 6ms to 7ms" % (si(0.97 * HELD, "A", 4), si(1.03 * HELD + 0.01, "A", 4)),
                  "expect volts M2 %s..%s from 6ms to 7ms" % (si(0.95 * says, "V", 4), si(1.05 * says, "V", 4)), "at 7ms set a2.amps %s" % si(HELD / 2, "A"), "expect volts O2 11.8V.. from 9ms to 10ms"]
    if t["clamp"]:
        # A coil of 50 mH and 20 ohm has 0.6 A, and needs half a millisecond and more to lose them against the clamp.
        a, b = board(name, group, part, "3")
        device, harness = device + a, harness + b + ["w3: BenchCoil(50mH, ohms: 20ohm)", "w3.A -- O3", "w3.B -- GND"]
        steps += ["set s3.volts %s" % si(SUPPLY, "V"), "set i3.volts 5V", "set d3.volts 0V", "at 14ms set i3.volts 0V", "expect volts O3 %s.. from 13ms to 14ms" % si(SUPPLY - 0.6 * (BEHIND + 1.1 * t["ohms"]) - 2e-3, "V", 5),
                  "expect volts O3 %s..%s from 14.1ms to 14.3ms" % (si(SUPPLY - t["clamp"] - 2.5, "V", 4), si(SUPPLY - t["clamp"], "V", 4)), "expect volts O3 -0.1V..0.1V from 15.9ms to 16ms"]
    text = "// Its load gets what its ohms leave, its pin tells the current while it is asked%s.\n" % (", and the resistor sets a limit that it says it holds" if t["limits"] else "")
    files = {"main.nhl": text + frame("Test", part, device, harness) + "\nscenario tells for %sms {\n" % plain(last) + "".join("    %s\n" % line for line in steps) + "}\n"}
    if t["absolute"]:
        device, harness = board(name, group, part, "1")
        device[0] = "net V1 %s" % si(1.1 * number(t["absolute"]), "V", 4)
        files["wrong/too-high.nhl"] = "// C004\n// A tenth more than its supply pin bears.\n" + frame("Wrong", part, device, harness)
    return files


def frame(name, part, device, harness):
    text = "use passive\nuse world/bench-supply\nuse world/bench-load\nuse world/bench-parts\nuse %s\n\ndevice %s {\n    net GND ground\n" % (part.path, name)
    return text + "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n"
