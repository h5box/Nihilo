"""Chips that tell the temperature as a voltage, on model/analog-temperature."""

from case import case_name
from linear_regulator import in_shares, levels
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si, split

GROUP = "sensor"
TITLE = "Temperature sensor"
SUPPLIES = ("VDD", "VCC", "VS", "PVS", "VIN", "VP")
# An input that switches its output off.
ENABLES = ("nSHUTDOWN", "T_ON")
MANY = 8


def points_of(p):
    """[(C, V)], the table of the document, or its slope through a voltage that it names."""
    own = any(row["item"] == "table" and row.get("part") == p.number for row in p.of("values"))
    if "slope" in p.differs and not own:
        table = []
    else:
        table = sorted((number(line.condition["t"]), number(line.typical)) for line in p.lines("table") if line.typical and line.condition.get("t", "-") != "-")
    if len(table) >= 2:
        return table[:: max(1, -(-len(table) // MANY))] if len(table) > MANY else table, True
    slopes = [line for line in p.lines("slope") if line.typical]
    if len({line.typical for line in slopes}) != 1:
        raise Missing("table, or one slope for the whole range")
    if "slope" in p.differs and not {"at_zero", "at_room"} & set(p.differs):
        raise Missing("at_zero or at_room of the number with another slope")
    slope, zero, room = number(slopes[0].typical), p.value("at_zero"), p.value("at_room")
    if zero is None and room is None:
        raise Missing("at_zero or at_room")
    low, high = span(p)
    base = zero if zero is not None else room - 25 * slope
    return [(low, base + slope * low), (high, base + slope * high)], False


def span(p):
    """The temperatures for which its output is meant, or those that it bears."""
    line = (p.lines("measures") or [None])[0]
    if line and line.least and line.most:
        return number(line.least), number(line.most)
    low, high, _ = p.limit("ambient")
    if not low or not high:
        raise Missing("measures, or limits ambient")
    return number(low), number(high)


def off_by(p, item):
    """How many degrees a piece may be off, either way."""
    line = (p.lines(item) or [None])[0]
    if not line or not (line.least or line.most):
        return None
    return max(abs(number(end)) for end in (line.least, line.most) if end)


def build(sheet, row):
    p = Product(sheet, row)
    pins, notes = p.called(p.pins(("OUT", "GND")), OUT=("VO", "VOUT", "TAO"))
    kinds = {name: kind for name, kind, _ in pins if kind != "no-connect"}
    supply = next((name for name in kinds if name in SUPPLIES), None)
    enable = next((name for name, kind in kinds.items() if name in ENABLES and kind == "input"), None)
    if not supply or {name: kind for name, kind in kinds.items() if name != enable} != {supply: "power-in", "OUT": "analog", "GND": "ground"}:
        raise Missing("a model for its pins: it knows a supply, OUT and GND")
    points, table = points_of(p)
    low, high = span(p)
    least, top, page = p.limit("operating", supply)
    if not least or not top:
        raise Missing("limits operating " + supply)
    takes = (p.lines("supply_current") or [None])[0]
    if not takes or not (takes.typical or takes.most):
        raise Missing("supply_current")
    wide, room = off_by(p, "error"), off_by(p, "error_room")
    if wide is None and room is None:
        raise Missing("error or error_room, both ends")
    wide = max(one for one in (wide, room) if one is not None)
    middle = min(range(1, len(points)), key=lambda i: abs((points[i - 1][0] + points[i][0]) / 2 - 25))
    slope = (points[middle][1] - points[middle - 1][1]) / (points[middle][0] - points[middle - 1][0])
    part = Part(p, "sensor", "%s, analog temperature sensor, %s mV for each degree, %s to %s, %s" % (p.number, plain(1e3 * slope, 3), words(least), words(top), case_name(p)))
    part.uses = ["model/analog-temperature"]
    part.params = [("points", "number")]
    part.always = ["points"]
    part.atom("points", plain(len(points)))
    for i in range(MANY):
        # The unused pairs repeat the last one; `points` ends before them.
        celsius, volts = points[min(i, len(points) - 1)]
        for name, kind, text in (("t%d" % (i + 1), "number", plain(celsius)), ("v%d" % (i + 1), "voltage", si(volts, "V", 6))):
            part.params.append((name, kind))
            part.always.append(name)
            part.atom(name, text)
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if name == supply:
            text = "draws %s operating %s..%s %s" % (part.atom("draws", takes.most or takes.typical), least, top, text)
            part.limits.append(("operating", name, least, top, page))
        elif name == "OUT":
            _, carries, page_ = p.limit("amps")
            text = "supply %s %s%s" % (supply, text, " max " + carries if carries else "")
            if carries:
                part.limits.append(("max", name, "", carries, page_))
        elif name == enable:
            on, off = levels(p, name, 1.0)
            unit = (lambda share: plain(share)) if in_shares(p) else (lambda volts: si(volts, "V"))
            # `over-supply` counts from the same pin.
            text = " ".join(one for one in ("supply " + supply, "vih", unit(on), "vil", unit(off), text, "required") if one)
        part.pin(name, kind, pads, text)
    part.needs = ["need decoupling %s 100nF within 10mm" % supply]
    starts = p.value("startup_time")
    if starts is None:
        starts = 1e-3
        part.estimate("The document has no time to the first voltage: 1 ms is an estimate.")
    ohms = p.value("output_ohms") or p.value("load_regulation")
    unit = (p.lines("output_ohms") or p.lines("load_regulation") or [None])[0]
    if ohms is None or unit is None or split(unit.typical or unit.most or unit.least)[1] not in ("ohm", "mohm", "kohm", "V/A", "mV/mA", "mV/uA"):
        ohms = 10.0
        part.estimate("The resistance of its output, 10 ohm, is an estimate.")
    part.extra += ["param starts time " + si(starts, "s"), "param takes current " + (takes.typical or takes.most)]
    if enable:
        rests = (p.lines("shutdown_current") or [None])[0]
        part.extra.append("param rests current " + ((rests.most or rests.typical) if rests else takes.typical or takes.most))
        part.notes.append("After %s goes high it takes as long as after its supply comes." % enable)
        if not rests:
            part.notes.append("%s opens a switch between its amplifier and OUT; the chip itself runs on." % enable)
    part.extra.append('stimulus temperature 25C %sC..%sC "of the chip"' % (plain(low), plain(high)))
    part.extra.append('stimulus deviation 0 -%s..%s bench -%s..%s "degrees by which this piece is off; above 0 it tells too much"' % ((plain(wide),) * 2 + (plain(room or wide),) * 2))
    part.model = ["supply level %s GND volts 0V ohms %s" % ("INNER" if enable else "OUT", part.atom("ohms", si(ohms, "ohm")))]
    if enable:
        part.model.append("switch joins INNER OUT ron 1ohm roff 1Gohm")
    volts = number(least)
    part.behavior = ['behavior "model/analog-temperature/analog-temperature.c" { symbol analog_temperature_model; supply %s on %s off %s }' % (supply, si(0.95 * volts, "V"), si(0.9 * volts, "V"))]
    part.estimate("The supply at which it begins to work is an estimate, a twentieth below the lowest.")
    if table:
        part.notes.append("Its voltage goes straight between the points of the table of its document; what it bends in between is left out.")
    else:
        part.notes.append("Its document has no table that is meant for this number: its voltage follows the one slope that it names.")
    slow = p.value("time_constant")
    part.notes += notes
    part.notes.append("Left out: that it follows the air slowly%s; noise; and that it needs more supply than its lowest where its voltage is high." % (", with %s by its document" % words(si(slow, "s")) if slow else ""))
    bears = p.lines("load_capacitance")
    if bears and (bears[0].most or bears[0].typical):
        part.notes.append("Its output bears %s straight at it; behind more it wants a resistor, which nothing here checks." % words(bears[0].most or bears[0].typical))
    if p.text("ground_shift") == "yes":
        part.notes.append("Below 0 C its voltage would lie below ground, for which its document has a resistor to a negative supply: here it ends at 0 V.")
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    part.land_notes.append("No opening: it has the temperature of the board, by its legs.")
    ends = p.limit("ambient")
    part.told = dict(enable=enable, points=points, low=low, high=high, wide=wide, supply=supply, volts=(number(least) + number(top)) / 2 if number(top) < 6 else min(5.0, number(top)), least=number(least),
                     starts=starts, takes=number(takes.typical or takes.most), absolute=p.limit("absolute", supply)[1], ends=ends)
    return part


def voltage(points, celsius):
    i = next((k for k in range(1, len(points) - 1) if celsius <= points[k][0]), len(points) - 1)
    (t0, v0), (t1, v1) = points[i - 1], points[i]
    return v0 + (v1 - v0) * (celsius - t0) / (t1 - t0)


def bench(names):
    """The voltages of the table, one after the other, and those of the pieces that are off most."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            vcc = max(t["volts"], t["least"])
            device += ["net V%s %s" % (n, si(vcc, "V")), "net R%s" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.%s -- V%s" % (n, t["supply"], n), "u%s.GND -- GND" % n, "u%s.OUT -- R%s" % (n, n),
                       "R%s -- r%s: Res(1M) -- GND" % (n, n)] + (["u%s.%s -- E%s" % (n, t["enable"], n), "net E%s" % n] if t["enable"] else []) + ["V%s -- c%s: Cap(100nF) -- GND" % (n, n)]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n]
            if t["enable"]:
                harness += ["e%s: BenchSupply" % n, "e%s.P -- E%s" % (n, n), "e%s.N -- GND" % n]
                steps.append("set e%s.volts %s" % (n, si(vcc, "V")))
            steps += ["set s%s.volts %s" % (n, si(vcc, "V")), "expect volts R%s ..5mV to %sms" % (n, plain(0.9e3 * t["starts"], 4))]
            now = float(int(1.1e3 * t["starts"]) + 2)
            slope = max(abs((b[1] - a[1]) / (b[0] - a[0])) for a, b in zip(t["points"], t["points"][1:]))

            def show(celsius):
                # Within a twentieth of a degree, and what a megohm draws through the output.
                volts = min(max(voltage(t["points"], celsius), 0.0), vcc)
                return "%s..%s" % (si(volts - 0.05 * slope - 1e-4, "V", 5), si(volts + 0.05 * slope + 1e-4, "V", 5))

            for celsius in [c for c, _ in t["points"] if t["low"] <= c <= t["high"]]:
                steps += ["at %sms set u%s.temperature %sC" % (plain(now), n, plain(celsius)), "expect volts R%s %s from %sms to %sms" % (n, show(celsius), plain(now + 0.5), plain(now + 1))]
                now += 1
            steps.append("at %sms set u%s.temperature 25C" % (plain(now), n))
            for off in (t["wide"], -t["wide"]):
                steps += ["at %sms set u%s.deviation %s" % (plain(now), n, plain(off)), "expect volts R%s %s from %sms to %sms" % (n, show(25 + off), plain(now + 0.5), plain(now + 1))]
                now += 1
            if t["enable"]:
                back = now + 1.5 + 1.1e3 * t["starts"]
                steps += ["at %sms set e%s.volts 0V" % (plain(now), n), "expect volts R%s ..5mV from %sms to %sms" % (n, plain(now + 0.5), plain(now + 1)),
                          "at %sms set e%s.volts %s" % (plain(now + 1), n, si(vcc, "V")), "expect volts R%s %s from %sms to %sms" % (n, show(25 - t["wide"]), plain(back), plain(back + 1))]
                now = back + 1
            last = max(last, now)
    head = "use passive\nuse world/bench-supply\nuse %s\n\n" % names[0][1][0].path
    text = "// The voltages of the table, and the pieces that tell too much and too little.\n" + head + "device Test {\n    net GND ground\n"
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario tells for %sms {\n" % plain(last) + "".join("    %s\n" % line for line in steps) + "}\n"
    files, part = {"main.nhl": text}, names[0][1][0]
    if part.told["absolute"]:
        files["wrong/too-high.nhl"] = "// C004\n// A tenth more than its supply pin bears.\n" + head + """device Wrong {
    net MAIN %s
    net R
    net GND ground
    u: %s
    u.%s -- MAIN
    u.GND -- GND
    u.OUT -- R
%s    R -- r: Res(100k) -- GND
    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
""" % (si(1.1 * number(part.told["absolute"]), "V", 4), call(names[0][0], names[0][1], part), part.told["supply"], "    u.%s -- GND\n" % part.told["enable"] if part.told["enable"] else "")
    return files
