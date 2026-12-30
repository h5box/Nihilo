"""Protectors of one or two lithium cells whose two transistors stand outside. The C is that of model/cell-protector."""

from case import case_name
from package import Part, call, words
from sheet import Missing, Product, number, plain, si

GROUP = "battery"
TITLE = "Cell protector"
# What model/cell-protector/protector.c knows each pin as.
NAMES = {"top": ("VCC", "VDD", "BAT"), "low": ("GND", "VSS"), "sense": ("CS", "VM", "VN"), "od": ("OD", "DOUT"), "oc": ("OC", "COUT"), "middle": ("VC",)}
HIGH_OHMS, LOW_OHMS = 5e3, 15e3  # of the two outputs, where no document says
LEAST = 1.5  # V, from which on they work, where no document says
# The two transistors of battery/fs8205a: 1 / (KP * (volts at the gate - VTO)) + RDS, ohm, both the same.
VTO, KP, RDS = 0.7, 53.0, 14.5e-3
MOST_AMPS = 20.0  # that they bear for a moment
CHARGER = 0.5  # ohm


def timed(p, item):
    seconds = p.value(item + "_delay")
    if seconds is None:
        raise Missing(item + "_delay")
    return seconds


def spread(p, item):
    """Half of the way between the ends of a voltage, 0 where the document has none."""
    low, high = p.value(item, ("least",)), p.value(item, ("most",))
    return (high - low) / 2 if low is not None and high is not None else 0.0


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = {name: kind for name, kind, _ in pins}
    has = {what: next((name for name in known if name in names), None) for what, known in NAMES.items()}
    cells = p.value("cells")
    if p.text("switch") != "outside":
        raise Missing("a model for a protector with its transistors inside")
    if cells not in (1, 2) or (cells == 2) != bool(has["middle"]):
        raise Missing("a model for %s cells, or the pin between the two" % plain(cells or 0))
    strange = [name for name, kind in names.items() if name not in has.values() and name != "TD" and kind != "no-connect"]
    if strange or not all(has[what] for what in ("top", "low", "sense", "od", "oc")):
        raise Missing("a model for these pins: " + " ".join(strange or sorted(names)))
    volts = {item: p.value(item) for item in ("full", "full_release", "empty", "empty_release", "discharge_trip", "short_trip")}
    for item, found in volts.items():
        if found is None:
            raise Missing(item)
    late = {item: timed(p, item) for item in ("full", "empty", "discharge", "short")}
    charging = p.value("charge_trip") or 0.0
    late["charge"] = timed(p, "charge") if charging else 0.0
    quiet = p.value("supply_current")
    if quiet is None:
        raise Missing("supply_current")
    asleep = p.value("empty_current", ("typical", "most", "least"))
    part = Part(p, "other", "%s, protects %s, %s and %s, %s" % (p.number, "one cell" if cells == 1 else "two cells", words(si(volts["full"], "V")), words(si(volts["empty"], "V")), case_name(p)))
    part.uses = ["model/cell-protector", "passive"]
    if asleep is None:
        asleep = quiet
        part.notes.append("The document has no current for empty cells: it is that of every day here.")

    def param(name, kind, text):
        part.params.append((name, kind))
        part.always.append(name)
        part.atom(name, text)

    for name, item in (("full", "full"), ("full_over", "full_release"), ("empty", "empty"), ("empty_over", "empty_release"), ("current", "discharge_trip"), ("short", "short_trip")):
        param(name, "voltage", si(volts[item], "V", 5))
    param("charging", "voltage", si(charging, "V", 4))
    for name, item in (("full_spread", "full"), ("empty_spread", "empty"), ("current_spread", "discharge_trip")):
        param(name, "voltage", si(spread(p, item), "V", 4))
    for name, item in (("full_late", "full"), ("empty_late", "empty"), ("current_late", "discharge"), ("short_late", "short"), ("charging_late", "charge")):
        param(name, "time", si(late[item], "s", 4))
    param("quiet", "current", si(quiet, "A"))
    param("asleep", "current", si(asleep, "A"))

    top, high_cells = has["top"], cells * (volts["full"] + spread(p, "full"))
    for name, kind, pads in pins:
        if kind in ("ground", "no-connect"):
            part.pin(name, kind, pads)
            continue
        if name == top:
            least, most, page = p.limit("operating", top)
            if not most or number(most) < high_cells:
                most, page = si(1.05 * high_cells, "V", 3), "-"
                part.estimate("Up to which voltage it works the document does not say: a twentieth above full cells is an estimate.")
            if not least or number(least) < 0:
                # Some name what it bears among what it works at.
                least, page = si(LEAST, "V"), "-"
                part.notes.append("It works from %s on here." % words(least))
            part.limits.append(("operating", name, "" if page == "-" else least, "" if page == "-" else most, page))
            drawn = p.value("supply_current", ("most", "typical"))
            part.pin(name, kind, pads, "draws %s operating %s..%s%s" % (si(drawn, "A"), least, most, part.absolute(name)))
            continue
        if name in (has["sense"], has["oc"]):
            # Counted from the supply, for a charger pulls both below the cells.
            below = [line for line in p.lines("below_supply") if line.condition.get("pin") in (p.raw[name], "-", None)]
            over = p.limit("over-supply", name, top=True)[1]
            if not below or not over:
                raise Missing("below_supply and over-supply of " + name)
            lowest = high_cells - number(below[0].typical)
            text = "supply %s over-supply %s absolute %s" % (top, over, part.atom("bears", si(lowest, "V", 4) + ".."))
            # Out of two numbers of the document, so it stands in none of its cells.
            part.limits.append(("absolute", name, "", "", "-"))
            part.limits.append(("over-supply", name, "", over, p.limit("over-supply", name, top=True)[2]))
            part.pin(name, "analog" if name == has["sense"] else "output", pads, text + (" required" if name == has["sense"] else ""))
            continue
        text = part.absolute(name)
        if "over-supply" in text:
            text = " supply %s%s" % (top, text)
        if name == has["od"]:
            part.pin(name, "output", pads, text)
        elif name == has["middle"]:
            part.pin(name, "analog", pads, text + " required")
        else:
            part.pin(name, "analog", pads, text + " optional")
            part.notes.append("Left out: %s, which shortens the delays for a test." % name)
    up, down = p.value("output_high_ohms"), p.value("output_low_ohms")
    if not up or not down:
        up, down = up or HIGH_OHMS, down or LOW_OHMS
        part.estimate("How strong its outputs are is an estimate, %s upwards and %s downwards." % (words(si(up, "ohm")), words(si(down, "ohm"))))
    low, sense, od, oc = has["low"], has["sense"], has["od"], has["oc"]
    up, down = si(up, "ohm"), si(down, "ohm")
    part.model += ["switch od_up %s %s ron %s closed 1" % (top, od, up), "switch od_down %s %s ron %s" % (od, low, down), "switch oc_up %s %s ron %s closed 1" % (top, oc, up),
                   "switch oc_down %s %s ron %s" % (oc, sense, down), "switch back %s %s ron 100kohm" % (sense, low), "switch up %s %s ron 300kohm" % (top, sense), "load self %s %s amps %s volts_min 1V" % (top, low, si(quiet, "A"))]
    part.extra.append('stimulus deviation 0 -1..1 bench -1..1 "1: opens at the highest voltages that the document allows, -1: at the lowest"')
    part.behavior = ['behavior "model/cell-protector/protector.c" { symbol cell_protector; supply %s on 1V off 0.9V }' % top]
    part.needs.append("need decoupling %s 100nF within 5mm" % top)
    part.estimate("The two resistors that pull %s, 100 kohm to %s after too large a current and 300 kohm to %s while the cells are empty, are estimates." % (sense, low, top))
    part.notes.append("After too large a current it waits until %s is back below that limit, so until the load has gone. Empty, it sleeps until a charger is there and the cells have more than the voltage of its release." % sense)
    flat = p.text("flat_charging")
    part.notes.append("Left out: that a load ends its overcharge sooner%s." % (", and that it %s a cell of 0 V be charged" % ("lets" if flat == "yes" else "does not let") if flat in ("yes", "no") else ""))
    if not charging:
        part.notes.append("The document names no limit for the current of a charger, and it has none here.")
    if not spread(p, "discharge_trip"):
        part.notes.append("`deviation` moves nothing of which the document has a typical voltage only.")
    part.rate_as_read("watts", "theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    part.draw([one[0] for one in part.table])
    part.told = dict(has=has, cells=int(cells), volts=volts, late=late, charging=charging, asleep=asleep, absolute=p.limit("absolute", top)[1])
    return part


def both(gate):
    """Of the two transistors, with so much at each gate."""
    return 2 * (1 / (KP * (gate - VTO)) + RDS)


def circuit(name, group, part, n, volts=None):
    """The circuit of its document: the transistors between the lower end of the cells and the terminal T."""
    t = part.told
    has, cells = t["has"], t["cells"]
    whole = volts or 3.7 * cells
    device = ["net B%s %s" % (n, si(whole, "V", 4)), "net T%s" % n, "net P%s %s" % (n, si(whole, "V", 4)), "u%s: %s" % (n, call(name, group, part)), "k%s: Fs8205a" % n, "B%s -- r%s: Res(100ohm) -- P%s -- u%s.%s" % (n, n, n, n, has["top"]), "u%s.%s -- GND" % (n, has["low"]),
              "u%s.%s -- s%s: Res(1kohm) -- T%s" % (n, has["sense"], n, n), "u%s.%s -- k%s.G1" % (n, has["od"], n), "u%s.%s -- k%s.G2" % (n, has["oc"], n), "k%s.S1 -- GND" % n, "k%s.S2 -- T%s" % (n, n)]
    harness = ["a%s: BenchSupply" % n]
    if cells == 2:
        device += ["net M%s %s" % (n, si(whole / 2, "V", 4)), "M%s -- q%s: Res(100ohm) -- u%s.%s" % (n, n, n, has["middle"])]
        harness += ["a%s.P -- M%s" % (n, n), "a%s.N -- GND" % n, "b%s: BenchSupply" % n, "b%s.P -- B%s" % (n, n), "b%s.N -- M%s" % (n, n)]
    else:
        harness += ["a%s.P -- B%s" % (n, n), "a%s.N -- GND" % n]
    return device, harness


def ms(seconds):
    return plain(1e3 * seconds, 6) + "ms"


def bench(names):
    """One with a load: too large a current, until that has gone, and an empty cell. One with a charger: a full cell, an empty one that comes back, and too large a current."""
    # Its transistors may carry more than their rating for a moment, of which a second in all is the measure.
    device, harness, first, second, ends = [], [], [], [], [1.2, 0.0]
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            t = part.told
            has, cells, volts, late = t["has"], t["cells"], t["volts"], t["late"]
            whole, ohms = 3.7 * cells, both(3.7 * cells)
            n, m = "%d%d1" % (g + 1, i + 1), "%d%d2" % (g + 1, i + 1)
            for one in (n, m):
                a, b = circuit(name, group, part, one)
                device, harness = device + a, harness + b
            harness += ["l%s: BenchLoad" % n, "l%s.P -- B%s" % (n, n), "l%s.N -- T%s" % (n, n)]
            harness += ["c%s: BenchSupply" % m, "o%s: BenchOhms(%s)" % (m, si(CHARGER, "ohm")), "c%s.P -- o%s.A" % (m, m), "o%s.B -- B%s" % (m, m), "c%s.N -- T%s" % (m, m)]
            held = ["set a%s.volts 3.7V" % n] + (["set b%s.volts 3.7V" % n] if cells == 2 else [])
            both_rest = held + [line.replace(n, m) for line in held] + ["set c%s.volts %s" % (m, si(whole, "V", 4))]
            first += both_rest
            second += both_rest

            def waits(steps, net, at, delay, over):
                """High until nearly `delay` after `at`, low soon afterwards, to `over`."""
                steps.append("expect volts %s %s.. from %s to %s" % (net, si(0.7 * min(whole, volts["empty"] * cells), "V", 3), ms(at), ms(at + 0.9 * delay)))
                steps.append("expect volts %s ..0.3V from %s to %s" % (net, ms(at + 1.05 * delay + 1.5e-3), ms(over)))

            def high(steps, net, begin, end):
                steps.append("expect volts %s %s.. from %s to %s" % (net, si(0.7 * min(whole, volts["empty"] * cells), "V", 3), ms(begin), ms(end)))

            out, let = "u%s.%s" % (n, has["od"]), "u%s.%s" % (m, has["oc"])
            trip = volts["discharge_trip"] / ohms
            now = 5e-3
            first.append("at %s set l%s.amps %s" % (ms(now), n, si(0.7 * trip, "A", 3)))
            high(first, out, now, now + 2 * late["discharge"])
            now += 2 * late["discharge"]
            first.append("at %s set l%s.amps %s" % (ms(now), n, si(1.4 * trip, "A", 3)))
            waits(first, out, now, late["discharge"], now + 1.5 * late["discharge"] + 5e-3)
            now += 1.5 * late["discharge"] + 5e-3
            first.append("at %s set l%s.amps 0A" % (ms(now), n))
            high(first, out, now + 5e-3, now + 10e-3)
            now += 10e-3
            brief = 1.3 * volts["short_trip"] / ohms
            if brief <= MOST_AMPS and late["short"] < 0.2 * late["discharge"]:
                first += ["at %s set l%s.amps %s" % (ms(now), n, si(brief, "A", 3)), "expect volts %s ..0.3V from %s to %s" % (out, ms(now + 0.5 * late["discharge"]), ms(now + 0.8 * late["discharge"])), "at %s set l%s.amps 0A" % (ms(now + 0.8 * late["discharge"]), n)]
                now += 0.8 * late["discharge"] + 10e-3
            # One cell alone; without a charger it sleeps on when that has recovered.
            first.append("at %s set a%s.volts %s" % (ms(now), n, si(volts["empty"] - 0.05, "V", 4)))
            waits(first, out, now, late["empty"], now + 1.5 * late["empty"] + 10e-3)
            now += 1.5 * late["empty"] + 10e-3
            first += ["at %s set a%s.volts 3.7V" % (ms(now), n), "expect volts %s ..0.3V from %s to %s" % (out, ms(now + 1e-3), ms(now + 20e-3)), "expect current a%s %s..%s from %s to %s" % (
                n, si(-1.3 * t["asleep"] - 2e-8, "A", 3), si(1.3 * t["asleep"] + 2e-8, "A", 3), ms(now + 10e-3), ms(now + 20e-3))]
            ends[0] = max(ends[0], now + 20e-3)

            now = 5e-3
            second += ["at %s set a%s.volts %s" % (ms(now), m, si(volts["full"] + 0.03, "V", 4)), "at %s set c%s.volts %s" % (ms(now), m, si(whole - 3.7 + volts["full"] + 0.1, "V", 4))]
            waits(second, let, now, late["full"], now + 1.2 * late["full"] + 10e-3)
            now += 1.2 * late["full"] + 10e-3
            second.append("at %s set a%s.volts %s" % (ms(now), m, si(volts["full_release"] - 0.05, "V", 4)))
            high(second, let, now + 5e-3, now + 10e-3)
            now += 10e-3
            second += ["at %s set a%s.volts %s" % (ms(now), m, si(volts["empty"] - 0.05, "V", 4)), "at %s set c%s.volts %s" % (ms(now), m, si(whole - 3.7 + volts["empty"], "V", 4))]
            out = "u%s.%s" % (m, has["od"])
            waits(second, out, now, late["empty"], now + 1.5 * late["empty"] + 10e-3)
            now += 1.5 * late["empty"] + 10e-3
            second += ["at %s set a%s.volts 3.7V" % (ms(now), m), "at %s set c%s.volts %s" % (ms(now), m, si(whole + 0.1, "V", 4))]
            high(second, out, now + 5e-3, now + 10e-3)
            now += 10e-3
            if t["charging"]:
                amps = 1.4 * t["charging"] / ohms
                second.append("at %s set c%s.volts %s" % (ms(now), m, si(whole + amps * (CHARGER + ohms + 0.05 * (cells + 1)), "V", 4)))
                over = now + 1.5 * late["charge"] + 5e-3
                high(second, let, now, now + 0.9 * late["charge"])
                second.append("expect volts %s ..0.3V from %s to %s" % (let, ms(now + 1.05 * late["charge"] + 1.5e-3), ms(over)))
                second.append("at %s set c%s.volts %s" % (ms(over), m, si(whole, "V", 4)))
                high(second, let, over + 5e-3, over + 10e-3)
                now = over + 10e-3
            ends[1] = max(ends[1], now)
    path = names[0][1][0].path
    head = "use passive\nuse battery/fs8205a\nuse world/bench-supply\n"
    text = "// The circuit of its document, once with a load and once with a charger. One of the cells changes, the other one stays at 3.7 V.\n" + head + "use world/bench-load\nuse world/bench-parts\nuse %s\n\ndevice Test {\n    net GND ground\n" % path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n"
    text += "\n// Below its limit it lets a current through and above it does not, until the load has gone; and it sleeps when a cell is empty.\nscenario discharged for %s {\n" % ms(ends[0]) + "".join("    %s\n" % line for line in first) + "}\n"
    text += "\n// It stops a charger at a full cell, and an empty one wakes it.\nscenario charged for %s {\n" % ms(ends[1]) + "".join("    %s\n" % line for line in second) + "}\n"
    files = {"main.nhl": text}
    name, group = names[0]
    if group[0].told["absolute"]:
        a, b = circuit(name, group, group[0], "1", 1.1 * number(group[0].told["absolute"]))
        files["wrong/too-high.nhl"] = "// C004\n// A tenth more than its supply bears.\n" + head + "use %s\n\ndevice Wrong {\n    net GND ground\n" % path + "".join("    %s\n" % line for line in a) + "    harness {\n" + "".join("        %s\n" % line for line in b) + "    }\n    board { test-points none }\n}\n"
    return files
