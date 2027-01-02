"""Drivers of gates: one or three half bridges with an input for each output or one for both, two low sides, and one gate. The C is that of model/gate-driver."""

from case import case_name
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si
from transceiver import NEAR, expected, input_words, middle

GROUP = "gate-driver"
TITLE = "Gate driver"
# (inputs, outputs, floating supply, its return) as model/gate-driver/driver.c knows them.
HALVES = [[(("HI", "LI"), ("HO", "LO"), "HB", "HS")], [(("HI", "LI"), ("HO", "LO"), "VB", "VS")], [(("HIN", "LIN"), ("HO", "LO"), "VB", "VS")],
          [(("HIN%d" % n, "LIN%d" % n), ("HO%d" % n, "LO%d" % n), "VB%d" % n, "VS%d" % n) for n in (1, 2, 3)]]
# One input for both outputs, and the pin that lets it: None for a driver without one.
ONES = [[(("IN", lets), ("HO", "LO"), *ends)] for ends in (("HB", "HS"), ("VB", "VS")) for lets in ("nSD", "EN", None)]
# The pin whose resistor to ground sets the dead time.
SETS = ("RDT", "RT")
LOWS = [[(("INA", "INB"), ("OUTA", "OUTB"), None, None)]]
ENABLES = (("ENA", "ENB"), ("ENBA", "ENBB"), ("EN",))


def ohms(p, part, edge, item, peak, supply):
    """What an output has inside: with which its gate rises as fast as the table says, else as it is printed, else out of its peak current."""
    line = (p.lines(edge) or [None])[0]
    if line and line.condition.get("cl", "-") != "-" and (line.typical or line.most):
        # From a tenth to nine tenths.
        return number(line.typical or line.most) / 2.197 / number(line.condition["cl"])
    if p.value(item):
        return p.value(item)
    amps = p.value(peak)
    if not amps:
        raise Missing("%s with its cl, %s or %s" % (edge, item, peak))
    part.estimate("The resistance of its outputs follows from their peak current at %s." % words(si(supply, "V")))
    return supply / amps


def lockout(p, prefix):
    rise, fall, gap = middle(p, prefix + "_rise"), middle(p, prefix + "_fall"), middle(p, prefix + "_hysteresis")
    rise = rise if rise is not None else p.value(prefix + "_rise")
    fall = fall if fall is not None else p.value(prefix + "_fall")
    if rise is None and fall is not None and gap:
        rise = fall + gap
    if fall is None and rise is not None and gap:
        fall = rise - gap
    if rise is not None and fall is None:
        fall = 0.95 * rise
    return rise, fall


def one_gate(p, pins, names, supply):
    """INP and not INN, or INP and EN; the two switches of its output at one pin or at one each."""
    grounds = [name for name, kind in names.items() if kind == "ground"]
    second = "INN" if "INN" in names else "EN" if "EN" in names else None
    outs = ("OUTH", "OUTL") if "OUTH" in names else ("OUT", "OUT")
    known = {supply, "INP", *outs, *grounds} | ({second} if second else set())
    if set(names) != known or not grounds:
        raise Missing("a model for the pin " + " ".join(sorted(set(names) ^ known) or ["GND"]))
    if second == "EN" and p.text("enable_active", default="high") != "high":
        raise Missing("a model for an enable pin that switches on when it is low")
    least, top, page = p.limit("operating", supply)
    if not least or not top:
        raise Missing("limits operating " + supply)
    span, peak = (number(least), number(top)), p.value("source_current")
    if not span[0] <= 12.0 <= span[1]:
        raise Missing("a bench for a supply that is not 12 V")
    part = Part(p, "other", "%s, gate driver for one low side%s, %s to %s, %s" % (p.number, ", " + words(si(peak, "A")) if peak else "", words(least), words(top), case_name(p)))
    part.uses = ["passive", "model/gate-driver"]
    on, off = expected(p, part, "delay_on", "delay to switch on"), expected(p, part, "delay_off", "delay to switch off")
    quiet = expected(p, part, "supply_current", "current of its supply", "A")
    if not on or not off or quiet is None:
        raise Missing("delay_on, delay_off and supply_current")
    up, down = ohms(p, part, "rise_time", "pullup_ohms", "source_current", 12.0), ohms(p, part, "fall_time", "pulldown_ohms", "sink_current", 12.0)
    part.extra += ["param on time " + si(on, "s"), "param off time " + si(off, "s"), "param standby current " + si(quiet, "A")]
    for name, kind, pads in pins:
        text = part.absolute(name)
        if name == supply:
            most = [number(line.most) for line in p.lines("supply_current") if line.most]
            part.limits.append(("operating", name, least, top, page))
            text = ("draws %s " % si(max(most), "A") if most else "") + "operating %s..%s" % (least, top) + text
        elif kind == "input":
            del part.limits[len(part.limits) - text.count(" absolute") - text.count(" over-supply"):]
            text = input_words(p, part, name, supply, span, {"INP": "down", **({second: "up"} if second else {})})
        elif "over-supply" in text:
            text = " supply %s%s" % (supply, text)
        part.pin(name, kind, pads, text)
    part.notes.append("%s high while INP is high and %s." % ("OUT is" if outs[0] == outs[1] else "OUTH is", "INN is low" if second == "INN" else "EN is high or open") if second else "OUT is high while INP is high.")
    part.needs.append("need decoupling %s 1uF within 5mm" % supply)
    part.estimate("The capacitor of 1 uF at its supply is an estimate: what the gate takes decides.")
    part.model += ["switch up %s %s ron %s roff 100Mohm" % (supply, outs[0], si(up, "ohm")), "switch down %s %s ron %s roff 100Mohm closed 1" % (outs[1], grounds[0], si(down, "ohm"))]
    rise, fall = lockout(p, "lockout")
    if rise is None:
        rise, fall = 0.9 * span[0], 0.85 * span[0]
        part.estimate("Above and below which supply it starts and stops are estimates, a tenth and more under the lowest that it is made for.")
    part.behavior = ['behavior "model/gate-driver/single.c" { symbol single_model; supply %s on %s off %s }' % (supply, si(rise, "V"), si(fall, "V"))]
    derived_watts(part)
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja")
    part.to_board("theta_jc_bottom", "theta_jb")
    part.draw([line[0] for line in part.table])
    # What surely is high at the inputs, for the supply of the bench: 5 V, or as much as that where the levels are shares.
    sure = max([number(line.most.split("xVCC")[0]) * 12.0 for line in p.lines("input_rise") + p.lines("input_high") if line.most and "xVCC" in line.most] or [0.0])
    part.told = dict(single=True, second=second, outs=outs, high=12.0 if sure > 4.5 else 5.0, supply=supply, grounds=grounds, on=on, off=off, up=up, down=down, fall=fall, absolute=p.limit("absolute", supply)[1])
    return part


def one_gate_bench(names):
    """Each input alone turns it on and off, with a gate of 1 nF; and it is off under its lockout."""
    logic = si(max(part.told["high"] for _, group in names for part in group[:2]), "V")
    device, harness = ["net MAIN 12V", "net V5 %s" % logic, "net GND ground"], ["main: BenchSupply", "main.P -- MAIN", "main.N -- GND", "five: BenchSupply", "five.P -- V5", "five.N -- GND"]
    steps, low, falls = [], [], 12.0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            t = part.told
            falls = min(falls, t["fall"])
            for way, (moves, stays, level) in enumerate((("INP", t["second"], "GND" if t["second"] == "INN" else "V5"), (t["second"], "INP", "V5"))[:2 if t["second"] else 1]):
                n = "%d%d%d" % (g + 1, i + 1, way + 1)
                device += ["u%s: %s" % (n, call(name, group, part)), "u%s.%s -- MAIN" % (n, t["supply"])] + (["u%s.%s -- %s" % (n, stays, level)] if stays else []) + ["u%s.%s -- GND" % (n, one) for one in t["grounds"]]
                out = "u%s.%s" % (n, t["outs"][0])
                if t["outs"][0] != t["outs"][1]:
                    device.append("%s -- u%s.%s" % (out, n, t["outs"][1]))
                harness += ["p%s: BenchPulses" % n, "p%s.VCC -- V5" % n, "p%s.GND -- GND" % n, "p%s.HI -- u%s.%s" % (n, n, moves),
                            "e%s: BenchEdge" % n, "e%s.FROM -- p%s.HI" % (n, n), "e%s.TO -- %s" % (n, out), "e%s.GND -- GND" % n, "e%s.UP -- e%s.READ_UP" % (n, n), "e%s.DOWN -- e%s.READ_DOWN" % (n, n)]
                steps.append("set p%s.duty 50%%" % n)
                low += ["set p%s.duty 50%%" % n, "expect volts %s ..0.1V from 0.5ms" % out]
                # From the edge to half of the supply at the gate of 1 nF; a volt is a microsecond.
                for to, late, inside in (("UP", t["on"], t["up"]), ("DOWN", t["off"], t["down"])):
                    late = (late + 0.693 * inside * 1e-9) * 1e6
                    steps.append("expect volts e%s.%s %s..%s from 1ms" % (n, to, si(late * (1 - NEAR) - 0.004, "V", 4), si(late * (1 + NEAR) + 0.004, "V", 4)))
    path = names[0][1][0].path
    text = "// Pulses at one input while the other one lets them through, with a gate of 1 nF: how long each edge takes.\nuse passive\nuse world/bench-supply\nuse world/bench-edges\nuse %s\n\n" % path
    text += "device Test {\n" + "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n"
    text += "\nscenario delays for 2ms {\n    set main.volts 12V\n    set five.volts %s\n" % logic + "".join("    %s\n" % line for line in steps) + "}\n"
    text += "\n// Too little supply: the output stays low.\nscenario supply-low for 1ms {\n    set main.volts %s\n    set five.volts %s\n" % (si(0.9 * falls, "V"), logic) + "".join("    %s\n" % line for line in low) + "}\n"
    files = {"main.nhl": text}
    name, group = names[0]
    t = group[0].told
    if t["absolute"]:
        lines = ["net MAIN %s" % si(1.1 * number(t["absolute"]), "V", 4), "net GND ground", "u: " + call(name, group, group[0]), "u.%s -- MAIN" % t["supply"], "u.INP -- GND"] + (["u.%s -- GND" % t["second"]] if t["second"] else []) + ["u.%s -- GND" % one for one in t["grounds"]]
        files["wrong/too-high.nhl"] = "// C004\n// A tenth more than its supply bears.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Wrong {\n%s    harness {\n        main: BenchSupply\n        main.P -- MAIN\n        main.N -- GND\n    }\n    board { test-points none }\n}\n" % (
            path, "".join("    %s\n" % line for line in lines))
    return files


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    # ST calls the return of the floating supply OUT, where others have the output of a single driver.
    boots = any(name == "HVG" for name, _, _ in pins)
    found = {name for name, _, _ in pins}
    phases = {}
    for n, phase in enumerate("ABC", 1):
        phases.update({"HIN%d" % n: ("INH" + phase,), "LIN%d" % n: ("INL" + phase, "nLIN%d" % n), "HO%d" % n: ("GH" + phase,), "LO%d" % n: ("GL" + phase,), "VB%d" % n: ("BST" + phase,), "VS%d" % n: ("SH" + phase,)})
    # onsemi has DRVH and DRVL, and calls the middle of its half bridge HB.
    bridge = "HB" if {"DRVH", "VB"} <= found else "BRIDGE"
    pins, called = p.called(pins, **phases, VCC=("GVDD",), HIN=("IN_HI",), LIN=("IN_LO",), HO=("DRV_HI", "HVG", "DRVH"), LO=("DRV_LO", "LVG", "DRVL"), VB=("VBOOT",), VS=("OUT",) if boots else (bridge,), INP=("INPUT",), OUT=("OUTPUT",))
    names = {name: kind for name, kind, _ in pins if kind != "no-connect"}
    supply = next((name for name in ("VCC", "VDD") if name in names), None)
    if supply and "INP" in names and {"OUT", "OUTH"} & set(names):
        return one_gate(p, pins, names, supply)
    legs = next((legs for legs in HALVES + LOWS + ONES if all({end for end in leg[0] + leg[1] + leg[2:] if end} <= set(names) for leg in legs)), None)
    if not legs or not supply:
        raise Missing("a model for these names of pins: it knows HI LI or HIN LIN, HO LO, HB HS or VB VS, the same three times with a number, INA INB OUTA OUTB, IN+ IN- OUT, IN alone, and VCC or VDD")
    grounds = [name for name, kind in names.items() if kind == "ground"]
    single = legs[0][0][0] == "IN"
    enables = next((those for those in ENABLES if set(those) <= set(names)), ()) if not single else ()
    sets = next((name for name in SETS if name in names), None) if single else None
    known = {supply, sets} | set(grounds) | set(enables) | {end for leg in legs for end in leg[0] + leg[1] + leg[2:] if end}
    if set(names) - known or not grounds:
        raise Missing("a model for the pin " + " ".join(sorted(set(names) - known) or ["GND"]))
    turned = p.text("inverted", default="none")
    halves = legs[0][2] is not None
    if single and turned != "low":
        raise Missing("a model for one input whose low level drives the upper output")
    if turned not in ("none", "low") or (turned == "low" and not halves):
        raise Missing("a model for outputs that are high while their input is low")
    if (p.text("control", default="two") != "two") != single:
        raise Missing("a model for one input that drives both sides")
    least, top, page = p.limit("operating", supply)
    if not least or not top:
        raise Missing("limits operating " + supply)
    span = (number(least), number(top))
    volts = next((one for one in (12.0, 10.0, 15.0, 5.0) if span[0] <= one <= span[1]), None)
    if volts != 12.0:
        raise Missing("a bench for a supply that is not 12 V")
    what = "%d half bridges" % len(legs) if len(legs) > 1 else "half bridge" if halves else "two low sides"
    peak = p.value("source_current")
    part = Part(p, "other", "%s, gate driver for %s%s, %s to %s, %s" % (p.number, "a " + what if what == "half bridge" else what, ", " + words(si(peak, "A")) if peak else "", words(least), words(top), case_name(p)))
    part.notes += called
    part.uses = ["passive", "gate-driver/half-bridge", "model/gate-driver"]
    on, off = expected(p, part, "delay_on", "delay to switch on"), expected(p, part, "delay_off", "delay to switch off")
    if single and off and p.lines("dead_time") and (sets or not on):
        on = off
        part.notes.append("An output rises the dead time after the other one went low.")
    if not on or not off:
        raise Missing("delay_on and delay_off")
    dead = [line for line in p.lines("dead_time") if line.condition.get("rdt", "-") == "-"]
    dead = number(dead[0].typical or dead[0].least or dead[0].most) if dead else 0.0
    slope = None
    if sets:
        # Of the two resistors that the document has, a straight line.
        points = sorted((number(line.condition["rdt"]), number(line.typical)) for line in p.lines("dead_time") if line.condition.get("rdt", "-") != "-" and line.typical)
        if len(points) != 2:
            raise Missing("dead_time at two resistors")
        slope = (points[1][1] - points[0][1]) / (points[1][0] - points[0][0])
        dead = points[0][1] - slope * points[0][0]
        ends = p.lines("dead_ohms")
        if not ends:
            raise Missing("dead_ohms, the least and the most resistor")
        part.notes.append("The dead time follows a line through its two in the document, %s at %s and %s at %s." % tuple(words(one) for ohm, late in points for one in (si(late, "s"), si(ohm, "ohm"))))
        part.estimate("How %s is fed, 3 V behind 2 kohm, is an estimate." % sets)
    elif single and not dead and not p.value("delay_on"):
        raise Missing("dead_time")
    locks = single or p.text("interlock") == "yes"
    up, down = ohms(p, part, "rise_time", "pullup_ohms", "source_current", volts), ohms(p, part, "fall_time", "pulldown_ohms", "sink_current", volts)
    quiet = expected(p, part, "supply_current", "current of its supply", "A")
    if quiet is None:
        raise Missing("supply_current")
    boot_on, boot_off = lockout(p, "boot_lockout") if halves else (None, None)
    bears = p.limit("over-supply", legs[0][2], top=True)[1] if halves else None
    if halves and not bears:
        raise Missing("limits over-supply " + legs[0][2])
    if halves and boot_on is None:
        part.notes.append("The document does not say below which floating supply the high side stays off: here it follows whatever it has.")
    part.extra += ["param %s %s %s" % one for one in (
        ("on", "time", si(on, "s")), ("off", "time", si(off, "s")), ("dead", "time", si(dead, "s")), ("locks", "number", "1" if locks else "0"),
        ("boot_on", "voltage", si(boot_on or 0.0, "V")), ("boot_off", "voltage", si(boot_off or 0.0, "V")), ("boot_most", "voltage", bears or "0V"),
        ("standby", "current", si(quiet, "A")))]
    if sets:
        part.extra += ["param dead_slope number %s" % plain(slope * 1e9, 4), "param dead_least resistance %s" % si(number(ends[0].least), "ohm"), "param dead_most resistance %s" % si(number(ends[0].most), "ohm")]
        part.model.append("supply dt %s %s volts 3V ohms 2kohm" % (sets, grounds[0]))
    if single:
        part.notes.append("HO follows IN, and LO is high while IN is low%s." % ("; while %s is low neither is" % legs[0][0][1] if legs[0][0][1] else ""))
    elif turned == "low":
        part.extra.append("param lower_turned number 1")
        part.notes.append("%s is high while %s is low." % (" ".join(leg[1][1] for leg in legs), " ".join(leg[0][1] for leg in legs)))
    if halves and locks:
        part.extra.append('param keeps-apart text "%s"' % "; ".join("%s %s" % leg[1] for leg in legs))
    for name, kind, pads in pins:
        leg = next((leg for leg in legs if name in leg[1] + leg[2:]), None)
        if name == supply:
            most = [number(line.most) for line in p.lines("supply_current") if line.most]
            part.limits.append(("operating", name, least, top, page))
            text = ("draws %s " % si(max(most), "A") if most else "") + "operating %s..%s" % (least, top) + part.absolute(name)
        elif kind == "input":
            text = input_words(p, part, name, supply, span, {"EN": "down"} if name == "EN" else dict(dict.fromkeys(enables, "up"), **(dict.fromkeys([leg[0][1] for leg in legs], "up") if turned == "low" else {})) if not single else {})
            text = text.replace(" pull", " required pull") if name == "EN" and " pull" in text else text
        elif name == sets:
            text = part.absolute(name) + " required"
        elif leg and name in leg[1]:
            text = part.absolute(name)
            if "over-supply" in text:
                text = " supply %s" % (leg[2] if leg[2] and name == leg[1][0] else supply) + text
        elif leg and name == leg[2]:
            text = part.absolute(name) + " required"
            text = text.replace(" over-supply", " supply %s over-supply" % leg[3])
        elif leg:
            text = part.absolute(name) + " required"
            low, high, at = p.limit("operating", name)
            if low and high:
                part.limits.append(("operating", name, low, high, at))
                text += " operating %s..%s" % (low, high)
        else:
            text = ""
        part.pin(name, kind, pads, text)
    part.needs.append("need decoupling %s 1uF within 5mm" % supply)
    part.needs += ["need decoupling %s to %s 100nF within 5mm" % leg[2:] for leg in legs if leg[2]]
    part.estimate("The capacitors of 1 uF at its supply%s are estimates: what the gates take decides." % (" and of 100 nF at each floating one" if halves else ""))
    current = p.value("boot_current")
    for i, leg in enumerate(legs):
        n = str(i + 1) if len(legs) > 1 else ""
        ground = grounds[0]
        high = (leg[2], leg[3]) if leg[2] else (supply, ground)
        part.model += ["switch h%s_up %s %s ron %s roff 100Mohm" % (n, high[0], leg[1][0], si(up, "ohm")), "switch h%s_down %s %s ron %s roff 100Mohm closed 1" % (n, leg[1][0], high[1], si(down, "ohm")),
                       "switch l%s_up %s %s ron %s roff 100Mohm" % (n, supply, leg[1][1], si(up, "ohm")), "switch l%s_down %s %s ron %s roff 100Mohm closed 1" % (n, leg[1][1], ground, si(down, "ohm"))]
        # On the mean of its pulses the driver draws for the gate through this one.
        if leg[2]:
            part.model.append("load q%s %s %s amps %s" % (n, leg[2], leg[3], si(current or 0, "A")))
    if halves and not current:
        part.estimate("What it draws from the floating supply is left out: the document does not say it.")
    if halves and p.text("boot_diode") == "yes":
        line = (p.lines("boot_diode_voltage") or [None])[0]
        for i, leg in enumerate(legs):
            part.model.append("diode boot%s %s %s is 1e-9A rs 2ohm" % (i + 1 if len(legs) > 1 else "", supply, leg[2]))
        part.estimate("Its diode to the floating supply is an estimate%s." % ("; the document has %s" % words(line.typical or line.most) if line and (line.typical or line.most) else ""))
    rise, fall = lockout(p, "lockout")
    if rise is None:
        rise, fall = 0.9 * span[0], 0.85 * span[0]
        part.estimate("Above and below which supply it starts and stops are estimates, a tenth and more under the lowest that it is made for.")
    part.behavior = ['behavior "model/gate-driver/driver.c" { symbol half_model; supply %s on %s off %s }' % (supply, si(rise, "V"), si(fall, "V"))]
    if halves and not locks:
        part.notes.append("Nothing in it keeps both outputs from being high at once%s." % (", but for the time between them" if dead else ""))
    derived_watts(part)
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja")
    part.to_board("theta_jc_bottom", "theta_jb")
    part.draw([line[0] for line in part.table])
    part.told = dict(single_input=single, sets=sets and (sets, max(number(ends[0].least), 10e3), dead + slope * max(number(ends[0].least), 10e3)), supply=supply, grounds=grounds, legs=legs, fed=p.text("boot_diode") == "yes", enables=enables, volts=volts, turned=turned == "low", on=on, off=off, up=up, down=down, locks=locks, dead=dead, boot=(boot_on, boot_off), absolute=p.limit("absolute", supply)[1])
    return part


def bench(names):
    if names[0][1][0].told.get("single"):
        return one_gate_bench(names)
    device, harness = ["net MAIN 12V", "net V5 5V", "net GND ground"], []
    harness += ["main: BenchSupply", "main.P -- MAIN", "main.N -- GND", "five: BenchSupply", "five.P -- V5", "five.N -- GND"]
    delays, both, low = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            t, u = part.told, "u%d%d" % (g + 1, i + 1)
            device += ["%s: %s" % (u, call(name, group, part)), "%s.%s -- MAIN" % (u, t["supply"])] + ["%s.%s -- GND" % (u, one) for one in t["grounds"]]
            device += ["%s.%s -- V5" % (u, one) for one in t["enables"]]
            for k, (ins, outs, boot, source) in enumerate(t["legs"]):
                n = "%d%d%d" % (g + 1, i + 1, k + 1)
                harness += ["p%s: BenchPulses" % n, "p%s.VCC -- V5" % n, "p%s.GND -- GND" % n, "p%s.HI -- %s.%s" % (n, u, ins[0])] + (["p%s.LI -- %s.%s" % (n, u, ins[1])] if not t["single_input"] else [])
                if t["sets"]:
                    harness += ["r%s: BenchOhms(%s)" % (n, si(t["sets"][1], "ohm")), "r%s.A -- %s.%s" % (n, u, t["sets"][0]), "r%s.B -- GND" % n]
                if t["single_input"] and ins[1]:
                    device.append("%s.%s -- V5" % (u, ins[1]))
                if t["turned"]:
                    for steps in (delays, both, low):
                        steps.append("set p%s.turned 1" % n)
                if boot:
                    device += ["net B%s 12V" % n, "%s.%s -- B%s" % (u, boot, n), "%s.%s -- GND" % (u, source)]
                    harness += ["b%s: BenchSupply" % n, "b%s.P -- B%s" % (n, n), "b%s.N -- GND" % n]
                    delays.append("set b%s.volts 12V" % n)
                    both.append("set b%s.volts 12V" % n)
                    # A diode inside feeds the floating supply, whatever the bench gives it.
                    if t["boot"][1] and not t["fed"]:
                        low += ["set b%s.volts %s" % (n, si(0.9 * t["boot"][1], "V")), "set p%s.duty 50%%" % n, "expect volts %s.%s ..0.1V from 0.5ms" % (u, outs[0])]
                delays.append("set p%s.duty 50%%" % n)
                if not t["single_input"]:
                    both += ["set p%s.duty 50%%" % n, "set p%s.both 1" % n]
                for side in (0, 1):
                    w = "%s%s" % ("hl"[side], n)
                    harness += ["%s: BenchEdge" % w, "%s.FROM -- p%s.%s" % (w, n, "HI" if t["single_input"] else "HL"[side] + "I"), "%s.TO -- %s.%s" % (w, u, outs[side]), "%s.GND -- GND" % w, "%s.UP -- %s.READ_UP" % (w, w), "%s.DOWN -- %s.READ_DOWN" % (w, w)]
                    # From the edge to half of the supply at the gate of 1 nF; a volt is a microsecond.
                    up = max(t["on"], t["off"] + (t["sets"][2] if t["sets"] else t["dead"])) if t["single_input"] else max(t["on"], 0)
                    ways = (("UP", up, t["up"]), ("DOWN", t["off"], t["down"]))
                    # One input: what it does to the upper output with its rising edge it does to the lower one with the falling.
                    for way, late, inside in ways:
                        late = (late + 0.693 * inside * 1e-9) * 1e6
                        delays.append("expect volts %s.%s %s..%s from 1ms" % (w, way, si(late * (1 - NEAR) - 0.004, "V", 4), si(late * (1 + NEAR) + 0.004, "V", 4)))
                    if t["locks"] and not t["single_input"]:
                        both.append("expect volts %s.%s ..0.1V from 0.5ms" % (u, outs[side]))
    text = "// Pulses at both inputs with a gate of 1 nF at each output: how long each edge takes.\nuse passive\nuse world/bench-supply\nuse world/bench-edges\n%suse %s\n\n" % ("use world/bench-parts\n" if any("BenchOhms" in line for line in harness) else "", names[0][1][0].path)
    text += "device Test {\n" + "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n"
    begin = "    set main.volts 12V\n    set five.volts 5V\n"
    text += "\nscenario delays for 2ms {\n" + begin + "".join("    %s\n" % line for line in delays) + "}\n"
    if any("expect" in line for line in both):
        text += "\n// Both inputs high at once: neither output is.\nscenario both for 1ms {\n" + begin + "".join("    %s\n" % line for line in both) + "}\n"
    if any("expect" in line for line in low):
        text += "\n// Too little at the floating supply: the high side stays off.\nscenario floating-supply-low for 1ms {\n" + begin + "".join("    %s\n" % line for line in low) + "}\n"
    files = {"main.nhl": text}
    name, group = names[0]
    t = group[0].told
    if t["absolute"]:
        lines = ["net MAIN %s" % si(1.1 * number(t["absolute"]), "V", 4), "net V5 5V", "net GND ground", "u: " + call(name, group, group[0]), "u.%s -- MAIN" % t["supply"]]
        lines += ["u.%s -- GND" % one for one in t["grounds"]] + ["u.%s -- V5" % one for one in t["enables"]]
        for k, (ins, outs, boot, source) in enumerate(t["legs"]):
            lines += ["u.%s -- GND" % one for one in ins if one] + (["net B%d%s" % (k, "" if t["fed"] else " 12V"), "u.%s -- B%d" % (boot, k), "u.%s -- GND" % source] if boot else [])
        if t["sets"]:
            lines.append("u.%s -- r: Res(10k) -- GND" % t["sets"][0])
        supplies = ["main: BenchSupply", "main.P -- MAIN", "main.N -- GND", "five: BenchSupply", "five.P -- V5", "five.N -- GND"]
        for k, leg in enumerate(t["legs"]):
            supplies += ["b%d: BenchSupply" % k, "b%d.P -- B%d" % (k, k), "b%d.N -- GND" % k] if leg[2] and not t["fed"] else []
        files["wrong/too-high.nhl"] = "// C004\n// A tenth more than its supply bears.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Wrong {\n%s    harness {\n%s    }\n    board { test-points none }\n}\n" % (
            group[0].path, "".join("    %s\n" % line for line in lines), "".join("        %s\n" % line for line in supplies))
    return files
