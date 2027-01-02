"""Finished modules that carry power across an isolation, on model/isolated-converter."""

import math
from case import WIRE_ROOM, case_name
from package import Part, call, stacked, words
from sheet import Missing, Product, number, plain, si

GROUP = "power"
TITLE = "Isolated converter"
WARM = 0.02585  # V, k T / q at 25 degrees
START, STEEP = 1e-6, 1.05  # of the rectifier, an estimate
BEYOND = 2.0  # times its rated current it gives into a short circuit, an estimate
SOURCE = 0.05  # ohm, of world/bench-supply
KNEE = 0.05  # V that the limit of the current takes away before it holds
LEAKS, GAP = 1e9, 20e-12  # ohm and F between both sides where the document has no number


def ahead(amps):
    return STEEP * WARM * math.log(1 + amps / START)


def beside(pins, name, others):
    """Of two grounds the one whose pad is nearer to that of a pin: makers put both ends of a side next to each other."""
    where = {n: int(pads[0]) for n, _, pads in pins if pads[0].isdigit()}
    if name not in where or any(o not in where for o in others):
        raise Missing("pads with numbers")
    return sorted(others, key=lambda o: abs(where[o] - where[name]))


def single_row(p):
    """Rows of lands.csv for a case on one row of leads, of which the document draws the leads alone."""
    pitch, wire = p.size("pitch"), p.size("lead_width", ("most", "typical", "middle"))
    if not pitch or not wire:
        raise Missing("lands.csv, or case pitch and lead_width of its row")
    # A hole for a flat lead, whose other side is no wider than this one.
    drill = math.ceil(10 * (math.hypot(wire, 0.6 * wire) + WIRE_ROOM) - 1e-6) / 10
    return [dict(case=p.case_name, part="all", pad=row["pad"], x=plain(pitch * (int(row["pad"]) - 1)), y="0", width="-", height="-", drill=plain(drill), page="-") for row in p.of("pins")]


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    of = {kind: [name for name, k, _ in pins if k == kind] for kind in ("power-in", "power-out", "ground")}
    if p.value("outputs", default=1) != 1 or [len(of[kind]) for kind in ("power-in", "power-out", "ground")] != [1, 1, 2]:
        raise Missing("a model for its pins: it knows one input and one output, each with its ground")
    strange = [name for name, kind, _ in pins if kind not in ("power-in", "power-out", "ground", "no-connect")]
    if strange:
        raise Missing("a model for its pins " + ", ".join(strange))
    vin, vout = of["power-in"][0], of["power-out"][0]
    gin, gout = beside(pins, vin, of["ground"])[0], beside(pins, vout, of["ground"])[0]
    if gin == gout:
        raise Missing("which ground belongs to which side: one of them is next to both")
    how = p.text("regulated")
    if how not in ("yes", "no"):
        raise Missing("regulated, yes or no")
    low, top, page = p.limit("operating", vin)
    amps = p.limit("amps")
    if "operating" in p.differs:
        # A version with another input has its range in the list of numbers.
        p.unused.discard("operating")
        low, top = p.differs["operating"].split("..")
    if not low or not top or not amps[1]:
        raise Missing("limits operating %s and amps" % vin)
    volts, rated = p.need("output_voltage"), number(amps[1])
    if "output_voltage" in p.differs and "amps" not in p.differs:
        raise Missing("amps of the version with another output")
    if "operating" in p.differs and "input_current" not in p.differs:
        raise Missing("input_current of the version with another input")
    middle = (number(low) + number(top)) / 2 if how == "no" else p.value("input_nominal") or math.sqrt(number(low) * number(top))
    falls = p.value("load_regulation", ("typical", "most"))
    if falls is None:
        raise Missing("load_regulation")
    least = (p.value("load_least") or 10.0 if how == "no" else p.value("load_least") or 0.0)
    least = least / 100 if least > 1 else least
    good = p.value("efficiency", ("typical", "least"))
    takes = p.value("input_current", ("typical", "most"))
    if not good and not takes:
        raise Missing("efficiency or input_current")
    full = volts * rated / good / middle if good else takes
    idle = p.value("free_current", ("typical", "most"))
    if idle is None:
        raise Missing("free_current")
    follows = p.value("line_regulation", ("typical", "most")) if how == "no" else 0.0
    if how == "no" and follows is None:
        follows = 1.0
        part_note = "The document has no line regulation: that the output follows the input in the same share is an estimate."
    else:
        part_note = None
        # Percent of the output for each percent of the input; some forms have the sign of percent behind it.
        follows = follows * 100 if how == "no" and follows < 0.1 else follows
    part = Part(p, "regulator", "%s, isolated converter, %s to %s in, %s, %s, %s, %s" % (p.number, words(low), words(top), words(si(volts, "V")), words(amps[1]), "regulated" if how == "yes" else "not regulated", case_name(p)))
    part.uses = ["passive", "model/isolated-converter"]
    if part_note:
        part.estimate(part_note)
    # At its full current it has the voltage of its name, and with the least load more by its load regulation.
    span = volts * falls
    ohms = max((span - ahead(rated) + ahead(least * rated)) / (rated * (1 - least)), 1e-3)
    limit = BEYOND * rated
    gives = volts + ahead(rated) + rated * ohms + KNEE * rated / limit
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if name == vin:
            text = "operating %s..%s %s" % (part.atom("low", low), part.atom("top", top), text)
            part.limits.append(("operating", vin, low, top, page))
        elif name == vout and "absolute" not in text:
            text = "absolute -0.3V..%s %s" % (part.atom("bears", si(1.6 * volts, "V")), text)
            part.limits.append(("absolute", vout, "", "", "-"))
            part.estimate("The document has no highest voltage for its output: 1.6 times its own is an estimate.")
        elif name == gout:
            text = "required"
        if name == vout:
            text = "against %s %s" % (gout, text)
        part.pin(name, kind, pads, text)
    numbers = [("nominal", "voltage", si(middle, "V", 4)), ("gives", "voltage", si(gives, "V", 5)), ("regulated", "number", "1" if how == "yes" else "0"), ("follows", "number", plain(follows)),
               ("idle", "current", si(idle, "A")), ("ratio", "number", plain((full - idle) / rated, 5))]
    for name, kind, text in numbers:
        part.params.append((name, kind))
        part.always.append(name)
        part.atom(name, text)
    found = p.lines("input_capacitor")
    part.needs.append("need decoupling %s %s within 10mm" % (vin, part.capacitor(found[0].typical or found[0].least) if found and (found[0].typical or found[0].least) else "2.2uF"))
    if not found:
        part.estimate("The 2.2 uF that it asks for at its input are an estimate: the form of the readers does not have it.")
    leak, gap = p.value("isolation_ohms", ("least", "typical")) or LEAKS, p.value("isolation_capacitance", ("typical", "most")) or GAP
    part.model += [
        "resistor sees %s half ohms 500kohm" % vin, "resistor rests half %s ohms 500kohm" % gin, "load take %s %s amps 0A volts_min 1V" % (vin, gin),
        "supply turns TOP %s volts 0V ohms 1mohm" % gout, "load most TOP MID amps %s volts_min %s" % (part.atom("limit", si(limit, "A")), si(2 * KNEE, "V")),
        "resistor winding MID UP ohms " + part.atom("winding", si(ohms, "ohm")), "diode rectifier UP %s is %s n %s rs 1mohm tc_v 0" % (vout, si(START, "A"), plain(STEEP)),
        "capacitor output %s %s farads 1uF esr 10mohm" % (vout, gout), "resistor leak %s %s ohms %s" % (gin, gout, si(leak, "ohm")), "capacitor gap %s %s farads %s" % (gin, gout, si(gap, "F")),
    ]
    begins = 0.6 * number(low)
    part.behavior = ['behavior "model/isolated-converter/isolated-converter.c" { symbol isolated_converter_model; supply %s on %s off %s }' % (vin, part.atom("begins", si(begins, "V")), part.atom("ends", si(0.9 * begins, "V")))]
    part.estimate("The supply at which it starts, three fifths of the lowest, the capacitor of 1 uF at its output, and twice its rated current into a short circuit are estimates.")
    part.notes.append("Its numbers hold from %s %% of its load on; with less its output climbs further than here." % plain(100 * least) if least else "It is said to hold its voltage without a load as well.")
    left = ["the ripple" + (" of %s" % words(si(p.value("ripple"), "V")) if p.value("ripple") else ""), "that it takes a moment to start"]
    if p.value("load_capacitance", ("most", "typical")):
        left.append("that more than %s at its output may keep it from starting" % words(si(p.value("load_capacitance", ("most", "typical")), "F")))
    if p.text("short") in ("moment", "no"):
        left.append("that it does not bear a short circuit for long")
    part.notes.append("Left out: %s." % "; ".join(left))
    apart = p.value("isolation", ("least", "typical", "most"))
    if apart:
        part.notes.append("It was tested with %s between both sides for a minute. That is no voltage to work at, and nothing here checks the distance between them." % words(si(apart, "V", 4)))
    begin, end, still = p.value("derating_start"), p.value("derating_end"), p.value("derating_left")
    if begin and end:
        part.notes.append("Above %s C it may give less%s, which nothing here checks." % (plain(begin), ", %s %% at %s C" % (plain(still * 100 if still <= 1 else still), plain(end)) if still else ""))
    part.rate("amps", amps[1], amps[2])
    warmer = p.value("case_rise")
    lost = middle * full - volts * rated
    if warmer and lost > 0:
        part.rate("theta-ja", si(warmer / lost, "C/W"), None)
        part.notes.append("`theta-ja` is what its case gets warmer at full load, over what it loses then.")
    else:
        part.rate("theta-ja", "100C/W", None)
        part.estimate("The document does not say how much warmer it gets: 100 C/W are an estimate.")
    part.rate_as_read("ambient")
    if p.size("leads_down"):
        part.leads = min(p.size("leads_down"), 4.5)
    drawn = bool(p.of("lands")) or p.size("span") is not None
    if not drawn:
        sheet.tables["lands"] = [one for one in sheet.tables["lands"] if one.get("case") != p.case_name] + single_row(p)
    part.draw([line[0] for line in part.table])
    if not drawn:
        # The row runs along the longer side of the case.
        across, along, height = part.body
        part.body = (max(across, along), min(across, along), height)
        part.estimate("Its holes are its leads and %s mm more, and where its case lies over them is taken for the middle: estimates." % plain(WIRE_ROOM))
    part.land_notes.append("Nothing of one side belongs near the other, below it either.")
    part.told = dict(vin=vin, gin=gin, vout=vout, gout=gout, middle=middle, volts=volts, rated=rated, least=least, span=span, idle=idle, full=full, follows=follows, how=how, low=number(low), top=number(top), absolute=p.limit("absolute", vin)[1])
    return part


def bench(names):
    """The voltage at full and at the least load, what the input takes, another input, and a short circuit from which it comes back."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            u = "u" + n
            device += ["net V%s %s" % (n, si(t["middle"], "V", 4)), "net O%s" % n, "net FAR%s" % n, "%s: %s" % (u, call(name, group, part)), "%s.%s -- V%s" % (u, t["vin"], n), "%s.%s -- GND" % (u, t["gin"]), "%s.%s -- O%s" % (u, t["vout"], n),
                       "%s.%s -- FAR%s" % (u, t["gout"], n), "V%s -- c%s: Cap(2.2uF, volts: 50V) -- GND" % (n, n), "O%s -- d%s: Cap(1uF, volts: 50V) -- FAR%s" % (n, n, n)]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "a%s: BenchLoad" % n, "a%s.P -- O%s" % (n, n), "a%s.N -- FAR%s" % (n, n), "m%s: BenchOhms(1Mohm)" % n, "m%s.A -- FAR%s" % (n, n), "m%s.B -- GND" % n]
            show = lambda v, off=0.01: "%s..%s" % (si(v * (1 - off), "V", 5), si(v * (1 + off), "V", 5))
            see = lambda text, a, b: "expect volts O%s %s from %dms to %dms" % (n, text, a, b)
            take = lambda amps, a, b: "expect current s%s %s..%s from %dms to %dms" % (n, si(0.95 * amps, "A", 4), si(1.05 * amps + 1e-4, "A", 4), a, b)
            other = t["middle"] + 0.5 * (t["top"] - t["middle"])
            # What the supply of the bench loses itself on the way to the input.
            loses = t["follows"] * SOURCE * t["full"] / t["middle"]
            moved = t["volts"] * (1 + t["follows"] * (other / t["middle"] - 1))
            steps += ["set s%s.volts %s" % (n, si(t["middle"], "V", 4)), take(t["idle"], 8, 10), "at 10ms set a%s.amps %s" % (n, si(max(t["least"], 0.02) * t["rated"], "A", 4)), see(show(t["volts"] + t["span"], 0.015), 14, 16),
                      "at 16ms set a%s.amps %s" % (n, si(t["rated"], "A", 4)), see(show(t["volts"] * (1 - loses)), 20, 22), take(t["full"], 20, 22), "at 22ms set s%s.volts %s" % (n, si(other, "V", 4)), see(show(moved * (1 - loses), 0.012), 26, 28),
                      "at 28ms set s%s.volts %s" % (n, si(t["middle"], "V", 4)), "at 30ms set a%s.shorted 1" % n, see("..%s" % si(0.1 * BEYOND * t["rated"] * 1.1 + 0.01, "V"), 32, 35), "at 35ms set a%s.shorted 0" % n, see(show(t["volts"] * (1 - loses)), 45, 50)]
    head = "use passive\nuse world/bench-supply\nuse world/bench-load\nuse world/bench-parts\nuse %s\n\n" % names[0][1][0].path
    text = "// Its load knows nothing of the ground at its input. A meter joins both by a megohm, or the other ground would drift.\n" + head + "device Test {\n    net GND ground\n" + "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario carries for 50ms {\n" + "".join("    %s\n" % line for line in steps) + "}\n"
    files, part = {"main.nhl": text}, names[0][1][0]
    t = part.told
    if t["absolute"]:
        nets, _, harness, sets = stacked(1.1 * number(t["absolute"]))
        # The drawing promises what is usual; that it gets more shows only when it runs.
        device = "".join("    net %s %s\n" % (net, si(t["middle"] * (k + 1) / len(nets), "V", 4)) for k, net in enumerate(nets))
        made = ["u: " + call(names[0][0], names[0][1], part), "u.%s -- %s" % (t["vin"], nets[-1]), "u.%s -- GND" % t["gin"], "u.%s -- OUT" % t["vout"], "u.%s -- FAR" % t["gout"], "%s -- c: Cap(2.2uF, volts: 50V) -- GND" % nets[-1], "OUT -- r: Res(100k) -- FAR"]
        files["wrong/too-high.nhl"] = "// S003\n// A tenth more than its input bears.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Wrong {\n    net GND ground\n    net OUT\n    net FAR\n%s" % (part.path, device) + "".join("    %s\n" % line for line in made) + (
            "    harness {\n%s    }\n    board { test-points none }\n}\n\nscenario breaks for 5ms {\n%s}\n" % (harness, sets))
    return files
