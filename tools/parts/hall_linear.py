"""Hall sensors whose voltage follows the field through the case, for both poles or for one."""

from case import case_name
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si

GROUP = "sensor"
TITLE = "Linear Hall sensor"


def triple(line):
    if not (line and line.least and line.typical and line.most):
        raise Missing(line.item + ", least, typical and most" if line else "a line of its table")
    return tuple(float("%.6g" % (number(text))) for text in (line.least, line.typical, line.most))


def build(sheet, row):
    p = Product(sheet, row)
    poles, follows = p.text("poles"), p.text("ratiometric")
    if poles not in ("both", "one") or follows not in ("yes", "no"):
        raise Missing("poles and ratiometric")
    pins, notes = p.called(p.pins(("VCC", "OUT", "GND")), OUT=("OUTPUT", "VOUT"), VCC=("VDD", "VS"))
    if sorted((name, kind) for name, kind, _ in pins) != [("GND", "ground"), ("OUT", "analog"), ("VCC", "power-in")]:
        raise Missing("a model for its pins: it knows VCC, OUT and GND")
    least, top, page = p.limit("operating", "VCC")
    if not least or not top:
        raise Missing("limits operating VCC")
    lines = sorted(p.lines("sensitivity"), key=lambda line: -number(line.condition.get("vcc", "0V")))
    gap = (p.lines("supply_gap") or [None])[0]
    if follows == "yes" and not (len(lines) == 2 and gap):
        raise Missing("two lines of sensitivity and supply_gap, for one that goes with its supply")
    if not lines:
        raise Missing("sensitivity")
    sense = [triple(line) for line in lines]
    rest = triple((p.lines("rest") or [None])[0])
    drift = p.value("rest_drift")
    part = Part(p, "sensor", "")
    if drift:
        rest = (rest[0] - drift, rest[1], rest[2] + drift)
        part.notes.append("How far its rest may lie off takes in what the document has for its drift over temperature, %s, either way." % words(si(drift, "V")))
    upper, highest = p.value("swing_high", ("typical", "most", "least")), None
    if p.lines("swing_top"):
        highest = p.value("swing_top")
    elif upper is not None:
        highest = -upper
    else:
        raise Missing("swing_high, or swing_top against ground")
    lowest = p.value("swing_low", ("typical", "most", "least"), 0.0)
    if gap:
        top = p.text("supply_top", "most") or top
    share = lambda line, vcc: "%s mV/mT%s" % (plain(line[1]), " at " + words(vcc) if len(lines) > 1 else "")
    part.brief = "%s, linear Hall sensor%s, %s, %s to %s, %s" % (
        p.number, " for one pole" if poles == "one" else "", share(sense[0], lines[0].condition.get("vcc", "-")), words(least), words(top), case_name(p))
    part.uses = ["model/hall"]
    takes = p.lines("supply_current")
    if not takes or not takes[0].typical:
        raise Missing("supply_current, typical")
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if name == "VCC":
            text = "draws %s operating %s..%s %s" % (takes[0].most or takes[0].typical, least, top, text)
            part.limits.append(("operating", name, least, top, page))
        elif name == "OUT":
            _, carries, page_ = p.limit("amps")
            text = "supply VCC " + text + (" max " + carries if carries else "")
            if carries:
                part.limits.append(("max", name, "", carries, page_))
        part.pin(name, kind, pads, text)
    part.needs = ["need decoupling VCC 100nF within 5mm"]
    numbers = [("sense", sense[0][1]), ("sense_least", sense[0][0]), ("sense_most", sense[0][2])]
    if gap:
        numbers += [("low_sense", sense[1][1]), ("low_sense_least", sense[1][0]), ("low_sense_most", sense[1][2])]
    for name, value in numbers:
        part.params.append((name, "number"))
        part.always.append(name)
        part.atom(name, plain(value))
    delay, starts = p.need("delay"), p.need("startup_time")
    part.extra += ["param rest voltage " + si(rest[1], "V", 4), "param rest-least voltage " + si(rest[0], "V", 4), "param rest-most voltage " + si(rest[2], "V", 4),
                   "param lowest voltage " + si(lowest, "V"), "param highest voltage " + si(highest, "V"), "param delay time " + si(delay, "s"), "param starts time " + si(starts, "s"), "param takes current " + takes[0].typical]
    part.extra.append('stimulus field 0 -500..500 bench -150..150 "field through the chip in mT, positive with a south pole above it"')
    part.extra.append('stimulus gain_error 0 -1..1 bench -1..1 "1: the most volts for a field that the datasheet allows, -1: the least"')
    part.extra.append('stimulus rest_error 0 -1..1 bench -1..1 "1: the highest voltage without a field that the datasheet allows, -1: the lowest"')
    warms = p.value("temperature_coefficient")
    if gap:
        part.extra += ["param at voltage " + lines[0].condition.get("vcc"), "param low-at voltage " + lines[1].condition.get("vcc"), "param gap-from voltage " + gap.least, "param gap-to voltage " + gap.most]
        part.notes.append("Between %s and %s at VCC it promises nothing: the model finds a fault there." % (words(gap.least), words(gap.most)))
    if warms:
        part.extra += ["param warms number " + plain(warms), 'stimulus temperature 25C %s..%s "of the chip"' % (p.limit("ambient")[0], p.limit("ambient")[1])]
    if poles == "one":
        part.extra.append("param one-pole number 1")
    if p.text("output_capacitor") == "none":
        part.extra.append("param bare number 1")
    part.model = ["supply level OUT GND volts 0V ohms 10ohm"]
    part.estimate("The resistance of its output, 10 ohm, is an estimate: the document has only the current that it bears.")
    volts = number(least)
    part.behavior = ['behavior "model/hall/linear.c" { symbol linear_hall_model; supply VCC on %s off %s }' % (si(0.95 * volts, "V"), si(0.9 * volts, "V"))]
    part.estimate("The supply at which it begins to work is an estimate, a twentieth below the lowest.")
    part.notes += notes
    part.notes.append("Left out: noise, that it is not quite linear%s." % ("" if warms else ", and that it moves with the temperature within its range"))
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    part.land_notes.append("No opening: a magnetic field goes through the case.")
    part.told = dict(sense=sense, rest=rest, highest=highest, lowest=lowest, poles=poles, supplies=[number(line.condition["vcc"]) if gap else 3.3 for line in lines], gap=gap and (number(gap.least), number(gap.most)),
                     warms=warms or 0, starts=p.lines("startup_time")[0], delay=p.lines("delay")[0], takes=number(takes[0].typical), absolute=p.limit("absolute", "VCC")[1])
    return part


def bench(names):
    """At each supply of the table: the rest, fields that lead to the middle of what it can show, more than it can show, and both ends of what
    the document allows; the start and what it takes."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t = part.told
            for k, vcc in enumerate(t["supplies"]):
                n = "%d%d%d" % (g + 1, i + 1, k + 1)
                u, (least, usual, most) = "u" + n, t["sense"][k]
                device += ["net V%s %s" % (n, si(vcc, "V")), "net R%s" % n, "%s: %s" % (u, call(name, group, part)), "%s.VCC -- V%s" % (u, n), "%s.GND -- GND" % u, "%s.OUT -- R%s" % (u, n),
                           "R%s -- r%s: Res(100k) -- GND" % (n, n), "V%s -- c%s: Cap(100nF) -- GND" % (n, n)]
                harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n]
                top = t["highest"] if t["highest"] > 0 else vcc + t["highest"]
                rest = t["rest"]
                show = lambda v: "%s..%s" % (si(v - 0.004, "V", 5), si(v + 0.004, "V", 5))
                here = lambda v, a, b: "expect volts R%s %s from %s to %s" % (n, show(v), a, b)
                us = lambda v: plain(v * 1e6, 8) + "us"
                steps += ["set s%s.volts %s" % (n, si(vcc, "V")), "set %s.field 0" % u, "expect volts R%s 0V..10mV from 5us to %s" % (n, us(0.9 * number(t["starts"].typical))),
                          here(rest[1], us(1.1 * number(t["starts"].most or t["starts"].typical)), "1ms"),
                          "expect current s%s %s..%s from 500us to 1ms" % (n, si(0.98 * t["takes"], "A", 4), si(1.02 * t["takes"] + rest[1] / 1e5, "A", 4))]
                # Half of the way up, in mT; the answer comes after the delay and not before half of it.
                half = float("%.3g" % ((top - rest[1]) / 2 / (1e-3 * usual)))
                at = lambda field, s=usual, r=rest[1]: min(max(r + 1e-3 * s * field, r if t["poles"] == "one" else t["lowest"]), top)
                late = number(t["delay"].most or t["delay"].typical)
                steps += ["at 1ms set %s.field %s" % (u, plain(half)), here(rest[1], "1ms", us(1e-3 + 0.5 * number(t["delay"].typical))), here(at(half), us(1.0002e-3 + 1.05 * late), "2ms"),
                          "at 2ms set %s.field %s" % (u, plain(-half)), here(at(-half), "2.1ms", "3ms"),
                          "at 3ms set %s.field %s" % (u, plain(5 * half)), here(at(5 * half), "3.1ms", "4ms"),
                          "at 4ms set %s.field %s" % (u, plain(half / 2)), "at 4ms set %s.gain_error 1" % u, here(at(half / 2, most), "4.1ms", "5ms"),
                          "at 5ms set %s.gain_error -1" % u, here(at(half / 2, least), "5.1ms", "6ms"),
                          "at 6ms set %s.gain_error 0" % u, "at 6ms set %s.rest_error 1" % u, here(at(half / 2, usual, rest[2]), "6.1ms", "7ms"),
                          "at 7ms set %s.rest_error -1" % u, here(at(half / 2, usual, rest[0]), "7.1ms", "8ms")]
                last = max(last, 8)
                if t["warms"]:
                    steps += ["at 8ms set %s.rest_error 0" % u, "at 8ms set %s.temperature 85C" % u, here(at(half / 2, usual * (1 + 60 * t["warms"])), "8.1ms", "9ms")]
                    last = 9
    text = "// The voltages follow from the table: rest, sensitivity times field, and where the output ends.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario follows for %dms {\n" % last + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    part = names[0][1][0]
    if part.told["absolute"]:
        files["wrong/too-high.nhl"] = wrong("// C004\n// A tenth more than its supply pin bears.\n", names[0][0], names[0][1], 1.1 * number(part.told["absolute"]), "")
    if part.told["gap"]:
        middle = sum(part.told["gap"]) / 2
        files["wrong/between.nhl"] = wrong("// S002 \"between its two ranges\"\n// A supply between the two for which it is made.\n", names[0][0], names[0][1], middle,
                                           "\nscenario starts for 2ms {\n    set main.volts %s\n}\n" % si(middle, "V", 3))
    return files


def wrong(head, name, group, volts, scenario):
    return head + """use passive
use %s
use world/bench-supply

device Wrong {
    net MAIN %s
    net R
    net GND ground
    u: %s
    u.VCC -- MAIN
    u.GND -- GND
    u.OUT -- R
    R -- r: Res(100k) -- GND
    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
%s""" % (group[0].path, si(volts, "V", 4), call(name, group, group[0]), scenario)
