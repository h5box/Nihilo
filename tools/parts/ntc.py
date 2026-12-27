"""Thermistors that lose resistance as they get warm, on the curve of model/ntc."""

import math
from case import case_name
from package import Part, call, stocked, words
from sheet import Missing, Product, number, plain, si
from shunt import spread

GROUP = "sensor"
TITLE = "Thermistor"
ROOM = 298.15
# C. No air around a board is warmer; the tip of a sensor may be.
MOST_AIR = 200.0


def table_of(p):
    """[(C, ohms over those at 25 C)], from a table that is meant for this number."""
    own = any(row["item"] == "ratio" and row.get("part") == p.number for row in p.of("values"))
    if "beta" in p.differs and not own:
        # Another material has another curve, and the document told that of the first number.
        return []
    found = {number(line.condition["t"]): number(line.typical or line.most or line.least) for line in p.lines("ratio") if line.condition.get("t", "-") != "-"}
    if len(found) > 1 and 25.0 not in found:
        raise Missing("ratio at 25 C, from which the others are counted")
    return sorted((t, r / found[25.0]) for t, r in found.items()) if len(found) > 1 else []


def solve(rows, right):
    """Least squares by the normal equations; the sizes of the columns are alike."""
    n = len(rows[0])
    a = [[sum(row[i] * row[j] for row in rows) for j in range(n)] + [sum(row[i] * y for row, y in zip(rows, right))] for i in range(n)]
    for i in range(n):
        top = max(range(i, n), key=lambda k: abs(a[k][i]))
        a[i], a[top] = a[top], a[i]
        for k in range(n):
            if k != i:
                share = a[k][i] / a[i][i]
                a[k] = [x - share * y for x, y in zip(a[k], a[i])]
    return [a[i][n] / a[i][i] for i in range(n)]


def curve(points):
    """beta, bend and twist through the points of a table, and how far it is off at the worst of them."""
    away = [(1 / (t + 273.15) - 1 / ROOM, math.log(r)) for t, r in points if t != 25.0]
    terms = min(3, max(1, len(away) - 1))
    # Thousandths of 1/K, so that the powers have one size.
    out = solve([[(1e3 * x) ** (i + 1) for i in range(terms)] for x, _ in away], [y for _, y in away]) + [0.0, 0.0]
    beta, bend, twist = out[0] * 1e3, out[1] * 1e6, out[2] * 1e9
    return beta, bend, twist


def share(t, beta, bend, twist):
    x = 1 / (t + 273.15) - 1 / ROOM
    return math.exp(x * (beta + x * (bend + x * twist)))


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    ends = [name for name, kind, _ in pins if kind != "no-connect"]
    if sorted(ends) != ["A", "B"]:
        raise Missing("a model for these names of pins: it knows A and B")
    named = (p.lines("resistance") or [None])[0]
    if not named or named.condition.get("t", "25C") not in ("25C", "-"):
        raise Missing("resistance at 25 C")
    ohms, tolerance = p.need("resistance"), spread(p, "tolerance")
    if tolerance is None:
        raise Missing("tolerance")
    low, high, _ = p.limit("ambient")
    if not low or not high:
        raise Missing("limits ambient")
    points = table_of(p)
    given = (p.lines("beta") or [None])[0]
    if not points and not given:
        raise Missing("ratio, or beta")
    if points:
        numbers = [float("%.6g" % one) for one in curve(points)]
    else:
        beta = number(given.typical or given.least or given.most)
        ends_of = [number(one) for one in given.condition.get("between", "25C/50C").split("/")]
        if ends_of[0] != 25.0:
            raise Missing("beta from 25 C on")
        numbers = [beta, 0.0, 0.0]
    part = Part(p, "sensor", "%s, thermistor, %s at 25 C, %s %%%s, %s" % (
        p.number, words(si(ohms, "ohm")), plain(100 * tolerance), ", B %s K" % plain(number(given.typical or given.least or given.most)) if given else "", case_name(p)))
    part.uses = ["model/ntc"]
    part.params = [("ohms", "resistance"), ("tolerance", "ratio"), ("beta", "number"), ("bend", "number"), ("twist", "number")]
    part.always = ["ohms", "beta", "bend", "twist"]
    part.color = "#2c2c30"
    part.atom("ohms", si(ohms, "ohm", 4))
    part.atom("tolerance", plain(100 * tolerance) + "%")
    for name, value in zip(("beta", "bend", "twist"), numbers):
        part.atom(name, plain(value))
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    part.through = "A B"
    part.extra.append('stimulus temperature 25C %s..%s "temperature where it stands"' % (low, high))
    part.extra.append('stimulus deviation 0 -%s..%s "share by which the resistance of this piece is off; above 0 it has too much, and seems colder than it is"' % ((plain(tolerance),) * 2))
    part.model.append("resistor r A B ohms " + part.atom("start", si(ohms, "ohm", 4)))
    part.behavior = ['behavior "model/ntc/ntc.c" { symbol ntc_model }']
    if points:
        off = max(abs(share(t, *numbers) / r - 1) for t, r in points)
        part.notes.append("With `bend` and `twist` its resistance follows the table of its document from %s to %s C, within %s %%." % (
            plain(points[0][0]), plain(points[-1][0]), next((text for text in ("0.1", "0.3", "1") if off <= float(text) / 100), "3")))
        if off > 0.03:
            raise Missing("a curve that meets its table: the best is off by %s %%" % plain(round(100 * off, 1)))
    else:
        part.notes.append("With a `bend` and a `twist` of 0 no table was at hand: its resistance follows its B value from 25 to %s C, which is less true the farther it is from there." % plain(ends_of[1]))
    wide = spread(p, "beta_tolerance")
    left = ["that its B value is off by up to %s %%" % plain(100 * wide)] if wide else []
    heats = p.value("dissipation")
    left.append("that its own current warms it" + (", by one degree for each %s" % words(si(heats, "W")) if heats else ""))
    slow = p.value("time_constant")
    left.append("that it follows the air slowly%s" % (", with %s" % words(si(slow, "s")) if slow else ""))
    part.notes.append("Left out: %s." % "; ".join(left))
    part.rate_as_read("watts", "volts", "amps")
    if number(high) > MOST_AIR:
        part.rate("ambient", "%s..%s" % (low, si(MOST_AIR, "C")), p.limit("ambient")[2])
        part.notes.append("It measures up to %s; `ambient` is that of the air around a board, and ends at %s." % (words(high), words(si(MOST_AIR, "C"))))
    else:
        part.rate_as_read("ambient")
    if p.size("leads_down"):
        part.leads = min(p.size("leads_down"), 3.5)
    part.draw([line[0] for line in part.table])
    part.land_notes.append("No opening: it has the temperature of the board, or of what its case or its leads touch.")
    # What a document allows it only for the first number is checked at the temperatures of its table.
    span = (number(low), number(high))
    seen = [(t, r) for t, r in points if span[0] <= t <= span[1]] or [(25.0, 1.0)] + ([(ends_of[1], share(ends_of[1], *numbers))] if not points and ends_of[1] <= span[1] else [])
    part.told = dict(ohms=ohms, seen=seen, off=0.031 if points else 0.001, tolerance=tolerance)
    return part


def bench(names):
    """The voltage in the middle of a divider at each temperature of the table."""
    device, harness, steps, last = [], [], [], 1
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            above = stocked(min(max(t["ohms"], 100.0), 1e6))
            device += ["net V%s 3.3V" % n, "net WARM%s" % n, "V%s -- r%s: Res(%s) -- WARM%s" % (n, n, si(above, "ohm"), n), "t%s: %s" % (n, call(name, group, part)), "t%s.A -- WARM%s" % (n, n), "t%s.B -- GND" % n]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n]
            steps.append("set s%s.volts 3.3V" % n)

            def span(ratio, room):
                return "%s..%s" % tuple(si(3.3 * r / (r + above) + end, "V", 5) for r, end in ((t["ohms"] * ratio * (1 - room), -1e-4), (t["ohms"] * ratio * (1 + room), 1e-4)))

            now = 1
            for celsius, ratio in t["seen"]:
                steps += ["at %dms set t%s.temperature %sC" % (now, n, plain(celsius)), "expect volts WARM%s %s from %d.1ms to %dms" % (n, span(ratio, t["off"]), now, now + 1)]
                now += 1
            steps += ["at %dms set t%s.temperature 25C" % (now, n), "at %dms set t%s.deviation %s" % (now, n, plain(t["tolerance"])), "expect volts WARM%s %s from %d.1ms to %dms" % (n, span(1 + t["tolerance"], 0.0005), now, now + 1)]
            last = max(last, now + 1)
    text = "// Below a resistor, at the temperatures of its table; at last a piece with the most resistance that its tolerance allows.\n"
    text += "use passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario warms for %dms {\n" % last + "".join("    %s\n" % line for line in steps) + "}\n"
    return {"main.nhl": text}
