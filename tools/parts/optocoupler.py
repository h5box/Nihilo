"""Optocouplers with a transistor behind the light, on model/optocoupler."""

import math
import re
from case import case_name
from ntc import solve
from package import Part, call, stacked, stocked, words
from sheet import Missing, Product, number, plain, si

GROUP = "isolator"
TITLE = "Optocoupler"
WARM = 0.02585  # V, k T / q at 25 degrees
# Nobody tells the gain of the transistor by itself: only its products with the light and with its capacitances show.
GAIN = 300.0
# F, gain times the capacitance from collector to base. Figures of three documents come to 2.8, 4.5 and 4.7 nF.
SLOW = 4e-9
LIGHT = (("share_500ua", 0.5e-3), ("share_1ma", 1e-3), ("share_2ma", 2e-3), ("share_5ma", 5e-3), ("share_10ma", 10e-3), ("share_20ma", 20e-3), ("share_50ma", 50e-3))
# The highest ratio over the lowest, where the document has the lowest alone.
ALONE = 2.5
# V at 100 ohm of the bench: a small resistor bears no more.
MOST_FALL = 2.4
WARMTH = (("share_m40c", -40.0), ("share_0c", 0.0), ("share_50c", 50.0), ("share_75c", 75.0), ("share_100c", 100.0))


def between(points, x):
    """Straight between two points and on beyond the last."""
    i = 1
    while i < len(points) - 1 and x > points[i][0]:
        i += 1
    (x0, y0), (x1, y1) = points[i - 1], points[i]
    return y0 + (y1 - y0) * (x - x0) / (x1 - x0)


def by_light(points, amps):
    """The same of the logarithms; with more light than in the last point nothing changes."""
    return math.exp(between([(math.log(i), math.log(s)) for i, s in points], math.log(min(amps, points[-1][0]))))


def lamp(p):
    """is, n and rs of the light, through its curve."""
    points = sorted((number(line.condition["if"]), number(line.typical)) for line in p.lines("light_curve") if line.typical and line.condition.get("if", "-") != "-")
    if len(points) < 2:
        raise Missing("light_curve at two currents")
    rows = [[math.log(i), 1.0] + ([i] if len(points) > 2 else []) for i, _ in points]
    slope, start, ohms = (solve(rows, [v for _, v in points]) + [0.0])[:3]
    if ohms < 0:
        slope, start = solve([row[:2] for row in rows], [v for _, v in points])
        ohms = 0.0
    if slope <= 0:
        raise Missing("a light_curve that rises")
    return math.exp(-start / slope), slope / WARM, ohms, points


def between_rows(part):
    """The room between both rows, less a quarter of a millimetre at each of them, as long as the case."""
    row = re.search(r"dual \S+ pitch \S+ span (\S+) pad (\S+) x", "\n".join(part.lands))
    leads = re.search(r"dual \S+ pitch \S+ span ([^. ]+(?:\.\d+mm)?)\.\.\S+ lead \S+?\.\.(\S+) x", "\n".join(part.lands))
    single = [(number(w), number(x)) for w, x in re.findall(r"pad \S+ rect (\S+) x \S+ at (\S+) ", "\n".join(part.lands))]
    if row:
        across = number(row.group(1)) - number(row.group(2)) - 0.5
    elif single and len({abs(x) for _, x in single}) == 1 and len({x for _, x in single}) == 2:
        across = min(2 * abs(x) - w for w, x in single) - 0.5
    elif leads:
        # Its lands follow from the leads and reach at most 0.65 mm behind the heel.
        across = number(leads.group(1)) - 2 * number(leads.group(2)) - 1.8
    else:
        raise Missing("two rows of pads, one for each side")
    return "%smm x %smm" % (plain(across, 3), plain(part.body[1], 3))


def left(ic, ib, back):
    """Ebers and Moll: what stays between collector and emitter."""
    return WARM * math.log((1 + (1 + ic / ib) / back) / (1 - ic / (ib * GAIN)))


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    if p.text("output") in ("open-collector", "push-pull"):
        import light_driver
        import logic_coupler
        return (light_driver if p.value("peak_current", ("least", "typical")) else logic_coupler).build(sheet, row)
    ends = sorted(name for name, kind, _ in pins if kind != "no-connect")
    if ends not in (["A", "C", "E", "K"], ["A", "B", "C", "E", "K"]):
        raise Missing("a model for these names of pins: it knows A, K, C and E, and B for the base")
    base_pin = "B" in ends
    if p.text("output") != "transistor":
        raise Missing("a model for the output `%s`: it knows a transistor" % p.text("output"))
    main = next((line for line in p.lines("transfer") if line.least and line.condition.get("if", "-") != "-"), None)
    if not main:
        raise Missing("transfer, least and most, with its if")
    rated, least = number(main.condition["if"]), number(main.least)
    # Makers who guarantee both ends have the highest at two to three times the lowest.
    most = number(main.most) if main.most else ALONE * least
    ratio = number(main.typical) if main.typical else (least + most) / 2

    def curve_of(item, key, own):
        """The points of a curve, with that at which `transfer` is told, of which the others are shares."""
        points = {number(line.condition[key]): number(line.typical) for line in p.lines(item) if line.typical and line.condition.get(key, "-") != "-"}
        return sorted((x, y / points.get(own, 1.0)) for x, y in points.items() if x != own) + [(own, 1.0)]

    light = sorted(curve_of("transfer_over_current", "if", rated))
    if light[0][0] > rated / 2 or light[-1][0] < 2 * rated:
        raise Missing("transfer_over_current with half and with twice the light of `transfer`: how the ratio changes with it")
    warmth = sorted(curve_of("transfer_over_temperature", "t", 25.0))
    if warmth[0][0] > 0 or warmth[-1][0] < 75:
        raise Missing("transfer_over_temperature at 0 C or less and at 75 C or more: how the ratio changes with the warmth")
    start, n, ohms, curve = lamp(p)
    left_over = [line for line in p.lines("saturation") if (line.typical or line.most) and "-" not in (line.condition.get("if", "-"), line.condition.get("ic", "-"))]
    if not left_over:
        raise Missing("saturation with its if and ic")
    # A typical number tells more than a highest one, and the resistance of the transistor shows at large currents.
    kept = max(left_over, key=lambda line: (bool(line.typical), number(line.condition["ic"]) if line.typical else 0.0))
    part = Part(p, "other", "%s, optocoupler, %s at %s, %s, %s" % (
        p.number, "%s to %s %%" % (plain(100 * least), plain(100 * most)) if main.most else "%s %% and more" % plain(100 * least), words(si(rated, "A")), words(p.limit("volts")[1]), case_name(p)))
    part.uses = ["model/optocoupler"]
    part.color = "#202020"
    names = ["light_reverse", "bears", "gain", "dark"] + [name for name, _ in LIGHT + WARMTH]
    part.params = [("light_reverse", "voltage"), ("bears", "voltage"), ("gain", "number"), ("dark", "current")] + [(name, "number") for name, _ in LIGHT + WARMTH]
    part.always = names
    part.atom("light_reverse", si(p.need("light_reverse", ("most", "typical", "least")), "V"))
    if not p.limit("volts")[1]:
        raise Missing("limits volts")
    part.atom("bears", p.limit("volts")[1])
    part.atom("gain", plain(GAIN))
    for name, amps in LIGHT:
        # Below the first point of the document the model goes on in its direction, as this does.
        part.atom(name, plain(by_light(light, amps), 3))
    for name, celsius in WARMTH:
        part.atom(name, plain(max(between(warmth, celsius), 0.0), 3))
    dark = p.lines("dark_current")
    if dark and dark[0].typical:
        leak = number(dark[0].typical)
    elif dark and dark[0].most:
        leak = number(dark[0].most) / 100
        part.estimate("The document has no typical current in the dark: a hundredth of the highest is an estimate.")
    else:
        raise Missing("dark_current")
    part.atom("dark", si(leak, "A"))
    for name, kind, pads in pins:
        top = p.limit("max", name)[1] if name in "AC" else None
        part.pin(name, kind, pads, ("max " + part.atom("max_" + name.lower(), top) if top else "") + ("" if kind == "no-connect" or name == "B" else " required"))
        if top:
            part.limits.append(("max", name, "", top, p.limit("max", name)[2]))
            judged = "most_light" if name == "A" else "most_amps"
            part.params.append((judged, "current"))
            part.always.append(judged)
            part.atom(judged, top)
    part.extra.append('stimulus ratio %s %s..%s bench %s..%s "collector current of this very piece for each milliampere in its light, at %s and 25 C"' % (
        plain(ratio), plain(least), plain(most), plain(least), plain(most), words(si(rated, "A"))))
    if not main.most:
        part.estimate("The document has only the lowest ratio: that a piece has up to %s times as much is an estimate%s." % (plain(ALONE), "" if main.typical else ", and so is the middle"))
    elif not main.typical:
        part.estimate("The document has no typical ratio: the middle of its ends is an estimate.")
    # The transistor
    if_kept, ic, volts = number(kept.condition["if"]), number(kept.condition["ic"]), number(kept.typical or kept.most)
    if not kept.typical:
        volts *= 0.75
        part.estimate("The document has only the most that stays while it is saturated: three quarters of it are an estimate.")
    base = if_kept * ratio * by_light(light, if_kept) / GAIN
    if ic >= 0.9 * base * GAIN:
        raise Missing("saturation with less current than the transistor could take")
    back = next((br for br in (0.15, 0.3, 0.6, 1.0, 2.0, 5.0) if volts - left(ic, base, br) >= ic * 1.0), None)
    if back is None:
        raise Missing("a saturation that a transistor can have: %s are too little" % words(si(volts, "V")))
    series = (volts - left(ic, base, back)) / ic
    weak = p.value("fall_time_weak")
    if weak:
        slow = weak / math.log(9) / 10e3
        part.notes.append("It is as slow as its document says with 10 kohm at its collector.")
    else:
        slow = SLOW
        part.estimate("The document does not say how slow it is with 10 kohm at its collector: that it needs %s from 90 to 10 %%, as others of its kind, is an estimate." % words(si(math.log(9) * SLOW * 1e4, "s", 2)))
    if base_pin:
        part.notes.append("B is the base of its transistor and may stay open; a resistor from there to E makes it faster and takes some of the ratio.")
    base = "B" if base_pin else "base"
    part.model += [
        "resistor light A lamp ohms " + part.atom("lamp_ohms", si(max(ohms, 0.1), "ohm")),
        "diode glows lamp K is %s n %s cj 30pF" % (part.atom("start", "%.3gA" % start), part.atom("n", plain(n, 4))),
        "supply glow warm E volts 5V ohms 1ohm",
        "load photo warm %s amps 0A" % base,
        "resistor series C inner ohms " + part.atom("series", si(series, "ohm")),
        "npn pass inner %s E is 1e-14A bf %s br %s cbe %s cbc %s" % (base, plain(GAIN), part.atom("back", plain(back)), part.atom("cbe", si(5 * slow / GAIN, "F")), part.atom("cbc", si(slow / GAIN, "F"))),
    ]
    part.behavior = ['behavior "model/optocoupler/optocoupler.c" { symbol optocoupler_model }']
    part.estimate("The gain of its transistor by itself, %s, how it works backwards, its capacitance at the base and the 30 pF of its light are estimates; what comes over, how much voltage stays and how slow it is come from the document." % plain(GAIN))
    part.notes.append("How the ratio changes with the light and with the warmth was read off curves that show a typical piece; the model multiplies the two, though with little light the warmth takes more.")
    part.notes.append("The light is looked at every 10 us: an edge comes over up to that much later. Left out: the few percent that the current grows with the voltage at the collector, what goes from one side to the other through the capacitance between them, and that the ratio falls over the years.")
    part.notes.append("Held against figures of the EL357N that it was not made from (registry/model/optocoupler/test), the model has up to half too much current at 0.4 V, and needs twice as long as the figure with 100 kohm, two thirds with 1 kohm.")
    apart = p.value("isolation")
    if apart:
        part.notes.append("It was tested with %s between both sides for a minute. That is no voltage to work at, and nothing here checks the distance between them." % words(si(apart, "V", 4)))
    part.rate_as_read("volts", "watts", "junction", "ambient", "esd-hbm")
    part.draw([line[0] for line in part.table])
    part.lands.append("keepout " + between_rows(part))
    part.land_notes.append("Nothing of either side belongs between the rows of pads.")
    part.told = dict(rated=rated, least=least, most=most, ratio=ratio, light=light, warmth=warmth, curve=curve, volts=volts, volts_most=number(p.limit("volts")[1]), top=number(kept.most) if kept.most else None,
                     if_kept=if_kept, ic=ic, slow=slow, high=number(p.limit("max", "C")[1] or "1A"), span=[number(end) if end else None for end in p.limit("ambient")[:2]])
    return part


def bench(names):
    """The curve of the light and the ratio at a small resistor; what stays at the current of the table; and how long the dark takes."""
    device, harness, steps, last = [], [], [], 1.0
    warm = []

    def unlike(group):
        """Those that differ in more than how they are packed."""
        return list({str(sorted((key, str(value)) for key, value in part.told.items())): part for part in reversed(group)}.values())[::-1]

    # The supply of the bench has 50 milliohm, and all of them hang on it.
    sags = 0.05 * sum(t["if_kept"] + t["ic"] + 2 * t["rated"] for _, group in names for t in (part.told for part in unlike(group)[:3]))
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(unlike(group)[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            held, slow = stocked((5 - t["volts"]) / t["ic"]), 10e3
            # What the bench drives through a transistor it bears, also when its light is brightest.
            load = 100.0 if 5 / 100.0 <= t["high"] else stocked(5 / (0.95 * t["high"]))
            for kind, ohms in (("A", load), ("B", held), ("C", slow)):
                k = kind + n
                device += ["net IN%s" % k, "net OUT%s" % k, "o%s: %s" % (k, call(name, group, part)), "V5 -- o%s.A" % k, "o%s.K -- IN%s" % (k, k),
                           "V5 -- r%s: Res(%s) -- OUT%s" % (k, si(ohms, "ohm", 4), k), "o%s.C -- OUT%s" % (k, k), "o%s.E -- GND" % k]
                harness += ["l%s: BenchLoad" % k, "l%s.P -- IN%s" % (k, k), "l%s.N -- GND" % k]
            now = 1.0

            def out(share, t=t, load=load):
                """What its load leaves of 5 V, within 2 % of the current."""
                fall = load * t["rated"] * share
                return "%s..%s" % (si(5 - 1.02 * fall - 1e-3 - sags, "V", 5), si(5 - 0.98 * fall + 1e-3, "V", 5))

            for amps, volts in t["curve"]:
                steps += ["at %sms set lA%s.amps %s" % (plain(now), n, si(amps, "A", 4)), "expect volts INA%s %s..%s from %sms to %sms" % (n, si(5 - volts - 0.02, "V", 5), si(5 - volts + 0.02, "V", 5), plain(now + 0.5), plain(now + 1))]
                now += 1
            for amps, share in t["light"]:
                if amps * share * t["ratio"] * load > MOST_FALL or amps * share * t["ratio"] > t["high"]:
                    continue
                steps += ["at %sms set lA%s.amps %s" % (plain(now), n, si(amps, "A", 4)), "expect volts OUTA%s %s from %sms to %sms" % (n, out(share * t["ratio"] * amps / t["rated"]), plain(now + 0.5), plain(now + 1))]
                now += 1
            steps.append("at %sms set lA%s.amps %s" % (plain(now), n, si(t["rated"], "A", 4)))
            for ratio in (t["least"], t["most"], t["ratio"]):
                steps.append("at %sms set oA%s.ratio %s" % (plain(now), n, plain(ratio)))
                if t["rated"] * ratio * load < MOST_FALL:
                    steps.append("expect volts OUTA%s %s from %sms to %sms" % (n, out(ratio), plain(now + 0.5), plain(now + 1)))
                now += 1
            # The table has a typical number, or only a highest one.
            steps += ["set lB%s.amps %s" % (n, si(t["if_kept"], "A", 4)), "expect volts OUTB%s %s..%s from 1ms to 2ms" % (n, si(0.75 * t["volts"], "V"), si(min(1.25 * t["volts"], t["top"] or 9), "V"))]
            # From 90 to 10 % of the current it takes 2.2 times `slow`; before that the charge of the base goes, and a look at the light.
            edge = math.log(9) * t["slow"] * slow
            steps += ["set lC%s.amps %s" % (n, si(t["rated"], "A", 4)), "at 2ms set lC%s.amps 0A" % n, "expect volts OUTC%s ..4.5V from 1ms to %sms" % (n, plain(2 + 1e3 * 0.9 * edge)),
                      "expect volts OUTC%s 4.5V.. from %sms to %sms" % (n, plain(2.02 + 1e3 * 2.5 * edge), plain(3 + 1e3 * 2.5 * edge))]
            last = max(last, now, 3 + 1e3 * 2.5 * edge)
            warm.append((n, t, out, load))
    # One that nobody uses: both ends of its light on ground must not end the run.
    device += ["net REST", "idle: " + call(names[0][0], names[0][1], names[0][1][0]), "idle.A -- GND", "idle.K -- GND", "V5 -- rest: Res(10k) -- REST", "idle.C -- REST", "idle.E -- GND"]
    steps.append("expect volts REST 4.95V.. from 1ms to 2ms")
    now = last
    span = [max((w[1]["span"][0] for w in warm if w[1]["span"][0] is not None), default=-40.0), min((w[1]["span"][1] for w in warm if w[1]["span"][1] is not None), default=100.0)]
    for celsius in sorted({c for _, t, _, _ in warm for c, _ in t["warmth"] if c != 25.0 and span[0] <= c <= span[1]}):
        steps.append("at %sms ambient %sC" % (plain(now), plain(celsius)))
        for n, t, out, load in warm:
            share = dict(t["warmth"]).get(celsius)
            if share and t["rated"] * t["ratio"] * share * load < MOST_FALL:
                steps.append("expect volts OUTA%s %s from %sms to %sms" % (n, out(share * t["ratio"]), plain(now + 0.5), plain(now + 1)))
        now += 1
    text = "// The curve of its light and how much comes over, by light and by warmth; what stays at its transistor; how long it goes on in the dark.\n"
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\ndevice Test {\n    net V5 5V\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n        supply: BenchSupply\n        supply.P -- V5\n        supply.N -- GND\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario comes-over for %sms {\n    set supply.volts 5V\n" % plain(now) + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    first, t = names[0][1][0], names[0][1][0].told
    made = call(names[0][0], names[0][1], first)
    turned = 1.3 * number(first.atoms["light_reverse"])
    files["wrong/turned.nhl"] = wrong(first, "S002", "Its light the wrong way round, with a third more than it bears.", made, turned, "GND -- o.A", "TOP -- r1: Res(10k) -- o.K", "o.C -- r2: Res(100k) -- TOP")
    if "most_light" in first.atoms:
        # What the light has with three tenths too much, and a small resistor that stays cool.
        much = 1.3 * number(first.atoms["most_light"])
        stays = number(first.atoms["n"]) * WARM * math.log(much / number(first.atoms["start"])) + much * number(first.atoms["lamp_ohms"])
        ahead = stocked(0.6 / much)
        files["wrong/too-much-light.nhl"] = wrong(first, "S002", "Three tenths more through its light than it bears.", made, round(stays + much * ahead, 2), "TOP -- r1: Res(%s) -- o.A" % si(ahead, "ohm"), "o.K -- GND", "o.C -- GND")
    files["wrong/too-much-voltage.nhl"] = wrong(first, "S002", "A tenth more at its transistor than it bears.", made, 1.1 * t["volts_most"], "o.A -- GND", "o.K -- GND", "o.C -- TOP")
    return files


def wrong(part, code, what, made, volts, *wires):
    nets, device, harness, sets = stacked(volts)
    wires = ["o: " + made] + [wire.replace("TOP", nets[-1]) for wire in wires] + ["o.E -- GND"]
    return "// %s\n// %s\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Wrong {\n    net GND ground\n%s" % (code, what, part.path, device) + "".join("    %s\n" % line for line in wires) + (
        "    harness {\n%s    }\n    board { test-points none }\n}\n\nscenario breaks for 5ms {\n%s}\n" % (harness, sets))
