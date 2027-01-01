"""Hall switches with an open drain that watch the field all the time: latches, those for one pole and those for either."""

from case import case_name
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si

GROUP = "sensor"
TITLE = "Hall switch"
KINDS = {"latch": "latch", "unipolar": "switch for a south pole", "omnipolar": "switch for either pole"}


def points(p, part, kind):
    """The operate and the release point in mT, each as that of the most sensitive piece, the usual and the least sensitive one."""
    out = []
    for item in ("operate", "release"):
        line = (p.lines(item) or [None])[0]
        if not (line and line.least and line.typical and line.most):
            raise Missing(item + ", least, typical and most")
        out.append([number(text) * 1e3 for text in (line.least, line.typical, line.most)])
    on, off = out
    if kind == "latch":
        off.reverse()
    gap = p.value("hysteresis", ("least",), 0) * 1e3
    if on[0] - off[0] < max(gap, 1e-9):
        if not gap:
            raise Missing("hysteresis, its least: the ranges of the two points overlap")
        middle = (on[0] + off[0]) / 2
        on[0], off[0] = middle + gap / 2, middle - gap / 2
        part.notes.append("The ranges of its two points overlap: the most sensitive piece here has the least hysteresis of the document, %s mT, around the middle." % plain(gap))
    if any(a <= b for a, b in zip(on, off)):
        raise Missing("an operate point above the release point")
    return on, off


def build(sheet, row):
    p = Product(sheet, row)
    kind = p.text("kind")
    if kind not in KINDS:
        raise Missing("kind")
    if p.text("output") != "open-drain" or p.text("active") != "low":
        raise Missing("a model for an output that is not an open drain, low near a magnet")
    if p.lines("period"):
        raise Missing("a model for one that sleeps between two looks")
    if p.text("axis") != "through":
        raise Missing("a model for a field along the case")
    pins, notes = p.called(p.pins(("VCC", "OUT", "GND")), OUT=("OUTPUT", "VOUT"), VCC=("VDD", "VS"))
    of = {what: [name for name, k, _ in pins if k == what] for what in ("power-in", "open-drain", "ground")}
    if [name for name, _, _ in pins if name not in ("VCC", "OUT", "GND")] or any(len(names) != 1 for names in of.values()):
        raise Missing("a model for its pins: it knows VCC, OUT and GND")
    least, top, page = p.limit("operating", "VCC")
    if not least or not top:
        raise Missing("limits operating VCC")
    ohms = p.lines("output_ohms")
    if ohms:
        ron = number(ohms[0].most or ohms[0].typical)
    else:
        low = (p.lines("output_low") or [None])[0]
        if not low or low.condition.get("isink", "-") == "-":
            raise Missing("output_ohms, or output_low with its isink")
        ron = number(low.most or low.typical) / number(low.condition["isink"])
    part = Part(p, "sensor", "")
    on, off = points(p, part, kind)
    part.brief = "%s, Hall %s, %s to %s, operates at %s mT, open drain, %s" % (p.number, KINDS[kind], words(least), words(top), plain(on[1]), case_name(p))
    part.uses = ["model/hall"]
    takes = p.lines("supply_current")
    if not takes or not takes[0].typical:
        raise Missing("supply_current, typical")
    for name, k, pads in pins:
        text = part.absolute(name).strip()
        if k == "power-in":
            text = "draws %s operating %s..%s %s" % (takes[0].most or takes[0].typical, least, top, text)
            part.limits.append(("operating", name, least, top, page))
        elif k == "open-drain":
            _, carries, page_ = p.limit("max", name)
            low, high, page__ = p.limit("operating", name)
            text = "supply VCC drive %s %s" % (si(ron, "ohm"), text)
            if carries:
                text += " max " + carries
                part.limits.append(("max", name, "", carries, page_))
            if high:
                text += " operating %s..%s" % (low or "", high)
                part.limits.append(("operating", name, low or "", high, page__))
        part.pin(name, k, pads, text)
    part.needs = ["need decoupling VCC 100nF within 5mm", "need pull-up OUT 10k"]
    part.params += [("operate", "number"), ("release", "number"), ("operate_least", "number"), ("operate_most", "number"), ("release_least", "number"), ("release_most", "number")]
    part.always += [name for name, _ in part.params]
    for name, value in (("operate", on[1]), ("release", off[1]), ("operate_least", on[0]), ("operate_most", on[2]), ("release_least", off[0]), ("release_most", off[2])):
        part.atom(name, plain(value))
    delay = p.need("delay")
    starts = p.need("startup_time")
    part.extra += ["param either number %d" % (kind == "omnipolar"), "param delay time " + si(delay, "s"), "param starts time " + si(starts, "s"), "param takes current " + takes[0].typical]
    part.extra.append('stimulus field 0 -500..500 bench -30..30 "field through the chip in mT, positive with a south pole above it"')
    part.extra.append('stimulus threshold 0 -1..1 bench -1..1 "-1: the most sensitive piece of the datasheet, 1: the least"')
    begins = p.text("begins")
    if begins not in (None, "low"):
        raise Missing("a model for an output that begins " + begins)
    if not begins:
        part.extra.append('stimulus begins 0 0..1 bench 0..1 "whether it comes on low, 1, or open, 0, while the field lies between its two points"')
        part.notes.append("Which way its output comes on while the field lies between its two points no document says: that is the stimulus `begins`.")
    volts = number(least)
    part.behavior = ['behavior "model/hall/hall.c" { symbol hall_model; supply VCC on %s off %s }' % (si(0.95 * volts, "V"), si(0.9 * volts, "V"))]
    part.estimate("The supply at which it begins to work is an estimate, a twentieth below the lowest.")
    part.notes += notes
    part.notes.append("Left out: the short pulse with which its output tells after the start that it is valid, its limit of the current, noise, and that the points of one piece move with the temperature.")
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    part.land_notes.append("No opening: a magnetic field goes through the case.")
    part.told = dict(on=on, off=off, kind=kind, ron=ron, delay=p.lines("delay")[0], starts=p.lines("startup_time")[0], takes=number(takes[0].typical), most=p.limit("max", "OUT")[1], begins=begins, absolute=p.limit("absolute", "VCC")[1])
    return part


VOLTS, LOAD = 3.3, 330.0


def bench(names):
    """Each point from both sides, for the usual piece and for both ends of the range; the delay, the start, what it takes, and the
    level of its output with 10 mA."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            u = "u" + n
            device += ["net V%s 3.3V" % n, "net R%s" % n, "%s: %s" % (u, call(name, group, part)), "%s.VCC -- V%s" % (u, n), "%s.GND -- GND" % u, "%s.OUT -- R%s" % (u, n),
                       "V%s -- up%s: Res(330ohm) -- R%s" % (n, n, n), "V%s -- c%s: Cap(100nF) -- GND" % (n, n)]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n]
            down = VOLTS * t["ron"] / (t["ron"] + LOAD)
            low, free = "%s..%s" % (si(0.95 * down, "V", 4), si(1.02 * down, "V", 4)), "3.28V..3.31V"
            here = "expect volts R%s %%s from %%s to %%s" % n
            us = lambda v: plain(v * 1e6, 9) + "us"
            steps.append("set s%s.volts 3.3V" % n)
            # Between the two points when it comes on: as the document says, or either way.
            between = (t["on"][1] + t["off"][1]) / 2
            steps.append("set %s.field %s" % (u, plain(between, 4)))
            starts = t["starts"]
            begin = number(starts.typical or starts.most)
            comes = low if t["begins"] == "low" or i == 1 else free
            if i == 1 and not t["begins"]:
                steps.append("set %s.begins 1" % u)
            steps += [here % (free, us(10e-6), us(0.9 * begin)), here % (comes, us(1.1 * number(starts.most or starts.typical)), us(200e-6)),
                      "expect current s%s %s..%s from 150us to 200us" % (n, *(si(k * t["takes"] + ((VOLTS - down) / LOAD if comes == low else 0), "A", 4) for k in (0.98, 1.02)))]
            now, sign = 1, 1
            out = plain(t["off"][0] - 1 - abs(t["off"][2]), 4) if t["kind"] == "latch" else "0"
            for at, k in ((0, 1), (1, 2), (-1, 0)):
                near = 0.02 * (t["on"][k] - t["off"][k])
                for sign in ((1, -1) if t["kind"] == "omnipolar" else (1,)):
                    field = lambda v: "%s.field %s" % (u, plain(sign * v, 5))
                    ms = lambda v: plain(v, 9) + "ms"
                    steps += ["at %dms set %s.threshold %d" % (now, u, at), "at %dms set %s.field %s" % (now, u, out),
                              "at %dms set %s" % (now + 1, field(t["on"][k] - near)), here % (free, ms(now + 0.5), ms(now + 2)),
                              "at %dms set %s" % (now + 2, field(t["on"][k] + near)),
                              # The output is still as it was after half the delay, and has changed after the longest.
                              here % (free, ms(now + 2), ms(now + 2 + 0.5e3 * number(t["delay"].typical))), here % (low, ms(now + 2 + 1e3 * number(t["delay"].most)), ms(now + 3)),
                              "at %dms set %s" % (now + 3, field(t["off"][k] + near)), here % (low, ms(now + 3), ms(now + 4)),
                              "at %dms set %s" % (now + 4, field(t["off"][k] - near)), here % (free, ms(now + 4 + 1e3 * number(t["delay"].most)), ms(now + 5))]
                    now += 5
            if t["kind"] == "unipolar":
                # A north pole does nothing.
                steps += ["at %dms set %s.field -100" % (now, u), here % (free, "%dms" % now, "%dms" % (now + 1))]
                now += 1
            last = max(last, now)
    text = "// Each field is set 2 %% of the hysteresis beside the point at which the output changes.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario watches for %dms {\n" % last + "".join("    %s\n" % line for line in steps) + "}\n"
    part = names[0][1][0]
    volts = 1.1 * number(part.told["absolute"] or "0V")
    files = {"main.nhl": text}
    if volts:
        files["wrong/too-high.nhl"] = """// C004 C010
// A tenth more than its supply pin bears, and its output no more either.
use passive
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
    MAIN -- up: Res(100k) -- R
    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
""" % (part.path, si(volts, "V", 4), call(names[0][0], names[0][1], part))
    return files
