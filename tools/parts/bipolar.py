"""Bipolar transistors: one, two alike or an NPN and a PNP in a case, also with resistors at the base."""

import math
from case import case_name
from package import Part, call, derived_watts, floor, stacked, words
from sheet import Missing, Product, number, plain, si, split

GROUP = "transistor"
TITLE = "Bipolar transistor"
WARM = 0.02585  # V, k T / q at 25 degrees
REVERSE = 2.0  # gain with collector and emitter changed over, an estimate
# How far the bench may find a gain or a voltage from its typical number.
NEAR, NEAR_VOLTS = 0.15, 0.35


def gains(p):
    """[(collector current, its voltage, least, typical, most)] of the table, the smallest current first."""
    out = []
    for line in p.lines("gain"):
        if line.condition.get("ic", "-") != "-":
            vce = line.condition.get("vce", "-")
            out.append((number(line.condition["ic"]), number(vce) if vce != "-" else 5.0) + tuple(number(end) if end else None for end in (line.least, line.typical, line.most)))
    if not out:
        raise Missing("gain with its ic")
    return sorted(out)


def saturations(p, item):
    """[(ic, ib, typical, most)], the smallest current first; a gain that is forced may stand for the base current."""
    out = []
    for line in p.lines(item):
        ic, ib = line.condition.get("ic", "-"), line.condition.get("ib", "-")
        if "-" not in (ic, ib) and (line.typical or line.most):
            out.append((number(ic), number(ib), number(line.typical) if line.typical else None, number(line.most) if line.most else None))
    return sorted(out, key=lambda one: one[:2])


def middle(line, part, what):
    """The typical number; without one, that between both ends, or a little below the highest."""
    if line.typical:
        return number(line.typical)
    if line.least and line.most:
        return (number(line.least) + number(line.most)) / 2
    part.estimate("The document has no typical %s: nine tenths of the highest is an estimate." % what)
    return 0.9 * number(line.most or line.least)


def kept(ic, ib, start, bf, n, leak):
    """The voltage inside while it is saturated, where the diode that takes gain away has its share of the base current."""
    low, high = ic, 100 * ic
    for _ in range(80):
        ahead = (low + high) / 2
        back = (ahead - ic) / (1 + 1 / REVERSE)
        takes = ahead / bf + back / REVERSE + leak * (ahead / start) ** (1 / n)
        low, high = (ahead, high) if takes < ib else (low, ahead)
    return WARM * math.log(low / max((low - ic) / (1 + 1 / REVERSE), 1e-6 * ic))


def fit(p, part, r1, r2):
    """What the element `npn` needs, and the diode that takes gain away at high currents."""
    table = gains(p)
    on, base = p.lines("base_voltage"), [line for line in p.lines("base_saturation") if line.condition.get("ic", "-") != "-"]
    if on and on[0].condition.get("ic", "-") != "-":
        volts, amps = middle(on[0], part, "voltage of its base"), number(on[0].condition["ic"])
    elif base:
        volts, amps = middle(base[0], part, "voltage of its base"), number(base[0].condition["ic"])
    elif r1:
        volts, amps = 0.65, table[0][0]
        part.estimate("The document has no voltage of the base behind the resistors: 0.65 V at %s are an estimate." % words(si(amps, "A")))
    else:
        raise Missing("base_voltage or base_saturation with its ic")
    start = amps * math.exp(-volts / WARM)

    def through(ic):
        """What the resistor between base and emitter takes."""
        return WARM * math.log(ic / start) / r2 if r2 else 0.0

    # The current at which the gain is told best: with both ends, else where it is highest.
    main = max(table, key=lambda one: (bool(one[2] and one[4]), one[2] or one[3] or 0))
    ic, vce, least, typical, most = main
    given = typical or (math.sqrt(least * most) if least and most else 1.5 * least if least else most / 1.5)
    if not typical:
        part.estimate("The typical gain is an estimate: %s." % ("the geometric middle of its ends" if least and most else "half as much again as the lowest"))
    own = ic / given - through(ic)
    if own <= 0:
        raise Missing("gain: the resistor between base and emitter takes more than the gain leaves")
    bf = ic / own
    # Above that current the gain of a piece falls in the same proportion as the lowest gain of the table.
    crowd = None
    high = [(one[0], (one[3] or given * one[2] / (least or given)) if one[3] or one[2] else None) for one in table if one[0] > ic]
    high = [(i, h) for i, h in high if h and h < 0.95 * given]
    if high:
        best = None
        for n in (0.5, 0.4, 0.6, 0.75, 1.0):
            i, h = high[-1]
            extra = i / h - through(i) - i / bf
            if extra <= 0:
                continue
            leak = extra * (start / i) ** (1 / n)
            miss = max(abs(math.log((x / bf + leak * (x / start) ** (1 / n) + through(x)) * y / x)) for x, y in high + [(ic, given)])
            if best is None or miss < best[0] - 1e-9:
                best = (miss, n, leak)
        if best:
            crowd = best[1:]
    # The voltage that is left while it is saturated, by Ebers and Moll, and the resistance that the table adds.
    series = []
    for i, ib, typ, top in saturations(p, "saturation"):
        inside = ib - through(i)
        if inside <= 0 or i / inside >= 0.9 * bf:
            continue
        forced = i / inside
        left = WARM * math.log((1 + (1 + forced) / REVERSE) / (1 - forced / bf))
        if crowd and not typ:
            left = kept(i, inside, start, bf, *crowd)
        series.append((max(0.0, ((typ or top) - left) / i), i))
    if not series:
        raise Missing("saturation with its ic and ib")
    rc = min(series[-1][0], *[r for r, _ in series]) if len(series) > 1 else series[0][0]
    return dict(start=start, bf=bf, crowd=crowd, rc=max(rc, 1e-4), given=given, main=main, table=table, through=through)


def charge(p, part, f):
    """cbe and cbc in farads."""
    back = p.lines("output_capacitance")
    cbc = number(back[0].typical or back[0].most) if back else None
    front = p.lines("input_capacitance")
    cbe = number(front[0].typical or front[0].most) if front else None
    speed = p.lines("transition")
    if cbc is None:
        cbc = 3e-12 * max(1.0, number(p.limit("amps")[1]) / 0.1)
        part.estimate("The document has no capacitance from the collector to the base: %s is an estimate." % words(si(cbc, "F")))
    if cbe is None and speed and speed[0].condition.get("ic", "-") != "-":
        rate = number(speed[0].typical or speed[0].least or speed[0].most)
        cbe = max(number(speed[0].condition["ic"]) / WARM / (2 * math.pi * rate) - cbc, cbc)
        part.notes.append("The capacitance at its base is what its transition frequency comes to.")
    if cbe is None:
        cbe = 3 * cbc
        part.estimate("The document has no capacitance of the base: three times that of the collector is an estimate.")
    return cbe, cbc


def pair(ic, start, gain, r1, r2, leak=0.0, n=1.0, vce=4.0):
    """(current into the base, voltages of both junctions, collector current of the first) of two transistors behind each other that carry `ic` together, with the
    gain of each."""
    low, high = 0.0, ic
    for _ in range(50):
        second = (low + high) / 2
        ahead = max(WARM * math.log(max(second, 1e-15) / start), 0.0)
        # What the collector's voltage adds by `vaf`.
        grown = 1 + max(vce - 1.4, 0) / 100
        first = (second / gain[1] / grown + leak * (second / start) ** (1 / n) + ahead / r2) * gain[0] / (gain[0] + 1)
        low, high = (second, high) if first + second < ic else (low, second)
    front = max(WARM * math.log(max(first, 1e-15) / start), 0.0)
    return first / gain[0] / grown + front / r1, front, ahead, first


def halved(good, low, high):
    """Where `good` ends to hold between these two exponents of ten."""
    for _ in range(40):
        middle = (low + high) / 2
        low, high = (middle, high) if good(middle) else (low, middle)
    return low


def darlington(p, part, names):
    """Two transistors, the emitter of the first at the base of the second, with a resistor across each junction as the documents draw it."""
    r1, r2 = p.need("inner_ohms"), p.need("shunt_ohms")
    table = [one for one in gains(p) if one[3]]
    front = sorted((number(one.condition["ic"]), number(one.typical)) for one in p.lines("base_voltage") if one.typical and one.condition.get("ic", "-") != "-")
    left = [one for one in saturations(p, "saturation") if one[2]]
    if len(table) < 3 or len(front) < 2 or not left:
        raise Missing("typical numbers of a Darlington: gain at three currents, base_voltage at two, saturation")
    amps, volts = front[0]
    start = 10 ** halved(lambda e: sum(pair(amps, 10 ** e, (80, 80), r1, r2)[1:3]) > volts, -16, -6)
    ic, vce, _, last, _ = table[-1]
    best = None
    for n in (0.2, 0.3, 0.4):
        for bf in ((one, two) for one in range(20, 110, 10) for two in range(40, 220, 20)):
            for gain in (0.9 * last, last, 1.1 * last):
                if ic / pair(ic, start, bf, r1, r2, vce=vce)[0] < gain:
                    continue
                leak = 10 ** halved(lambda e: ic / pair(ic, start, bf, r1, r2, 10 ** e, n, vce)[0] > gain, -100, -3)
                # What the current of the table into the base brings, as the bench asks: the resistors take the same share of it at any gain.
                miss = max(abs(one[0] - 10 ** halved(lambda e: pair(10 ** e, start, bf, r1, r2, leak, n, one[1])[0] < one[0] / one[3], -3, 2)) / one[0] for one in table)
                if best is None or miss < best[0] - 1e-9:
                    best = (miss, n, bf, leak)
    if best is None or best[0] > NEAR:
        raise Missing("gain: no two transistors have as much at all of these currents")
    _, n, bf, leak = best
    drops = [(i, v - sum(pair(i, start, bf, r1, r2, leak, n)[1:3])) for i, v in front]
    emitter = max(sum(i * v for i, v in drops) / sum(i * i for i, _ in drops), 1e-4)
    rest = []
    for i, ib, typical, _ in left:
        _, ahead, behind, first = pair(i, start, bf, r1, r2, leak, n)
        forced = first / max(ib - ahead / r1, 1e-9)
        if forced < 0.9 * bf[0]:
            rest.append((i, typical - behind - emitter * i - WARM * math.log((1 + (1 + forced) / REVERSE) / (1 - forced / bf[0]))))
    collector = max(sum(i * v for i, v in rest) / sum(i * i for i, _ in rest), 1e-4) if rest else 1e-4
    back = p.lines("output_capacitance")
    if not back:
        raise Missing("output_capacitance")
    cbc = number(back[0].typical or back[0].most)
    c, b, e = names
    kind = p.text("polarity")
    way = lambda one, two: (one, two) if kind == "npn" else (two, one)
    s, cb = part.atom("start", plain(start, 3) + "A"), part.atom("cbc", si(cbc, "F"))
    for tag, base, emits, one in (("a", b, "m", part.atom("gain", plain(bf[0]))), ("z", "m", "e1", part.atom("gain_2", plain(bf[1])))):
        part.model.append("%s %s c1 %s %s is %s bf %s br %s vaf 100V cbe %s cbc %s" % (kind, tag, base, emits, s, one, plain(REVERSE), part.atom("cbe", si(3 * cbc, "F")), cb))
    part.model += [
        "diode crowd %s %s is %s n %s" % (*way("m", "e1"), part.atom("leak", plain(leak, 3) + "A"), part.atom("crowd", plain(n))),
        "resistor first %s m ohms %s" % (b, part.atom("inner", si(r1, "ohm"))),
        "resistor second m e1 ohms %s" % part.atom("shunt", si(r2, "ohm")),
        "resistor re e1 %s ohms %s" % (e, part.atom("re", si(emitter, "ohm"))),
        "resistor rc %s c1 ohms %s" % (c, part.atom("rc", si(collector, "ohm"))),
        "diode back %s %s is 1e-12A rs 50mohm" % way(e, c)]
    top = 1.05 * number(p.limit("volts")[1])
    part.model.append("diode breaks %s %s is 1e-20A bv %s" % (*way(b, "c1"), part.atom("breaks", si(top, "V", 4))))
    part.notes.append("Two transistors with the resistors that its document draws. Their numbers go through its typical curves at the currents of test/main.nhl.")
    part.notes.append("The charge that it has to get rid of before it switches off is left out: a real one lets go some microseconds later.")
    part.estimate("The diode from its emitter to its collector is drawn without numbers: how much it lets through is an estimate, as is that its collector breaks "
                  "down a twentieth above what it may have, and that the capacitance of each base is three times that of its collector.")
    main = max(table, key=lambda one: one[3])
    return dict(pair=True, kind=kind, at=1, names=names, p=p, r1=None, r2=r2, bf=0.0, main=main, table=gains(p))


def channel(p, part, tag, at, joined):
    kind = p.text("polarity") or ""
    if kind not in ("npn", "pnp"):
        raise Missing("polarity")
    names = [joined.get(end + str(at)) or joined.get(end) for end in "CBE"]
    if None in names:
        raise Missing("pins.csv: base, emitter and collector of transistor %d" % at)
    if p.text("darlington") == "yes":
        return darlington(p, part, names)
    r1, r2 = p.value("base_ohms"), p.value("shunt_ohms")
    f = fit(p, part, r1, r2)
    cbe, cbc = charge(p, part, f)
    c, b, e = names
    inner = "c%d" % at
    base = "b%d" % at if r1 else b

    def put(name, text):
        return part.atom(name + tag, text)

    knob = "gain" if at == 1 else "gain%d" % at
    ic, vce, least, typical, most = f["main"]
    if r1 or r2 or not (least and most):
        gain = put("gain", plain(f["bf"], 3))
    else:
        gain = knob
        typ, ends = plain(f["bf"], 3), "%s..%s" % (plain(min(least, f["bf"])), plain(max(most, f["bf"])))
        # Written out, so that two ranks of gain are two parts: a knob has no parameters.
        part.extra.append('stimulus %s %s %s bench %s "collector over base current of this piece, below the currents at which it drops"' % (knob, typ, ends, ends))
    rows = ["%s q%d %s %s %s is %s bf %s br %s vaf 100V cbe %s cbc %s" % (
        kind, at, inner, base, e, put("start", plain(f["start"], 3) + "A"), gain, plain(REVERSE), put("cbe", si(cbe, "F")), put("cbc", si(cbc, "F"))),
        "resistor rc%d %s %s ohms %s" % (at, c, inner, put("rc", si(f["rc"], "ohm")))]
    # The current of the base flows from it in an NPN and into it in a PNP.
    way = lambda one, two: (one, two) if kind == "npn" else (two, one)
    if f["crowd"]:
        n, leak = f["crowd"]
        rows.append("diode crowd%d %s %s is %s n %s" % (at, *way(base, e), put("leak", plain(leak, 3) + "A"), put("crowd", plain(n))))
    if r1:
        rows.append("resistor r1_%d %s %s ohms %s" % (at, b, base, put("r1", si(r1, "ohm", 4))))
    if r2:
        rows.append("resistor r2_%d %s %s ohms %s" % (at, base, e, put("r2", si(r2, "ohm", 4))))
    top = p.lines("collector_base")
    if top and (top[0].most or top[0].typical or top[0].least):
        volts = number(top[0].most or top[0].typical or top[0].least)
        rated = p.limit("volts")[1]
        if rated and volts < 1.05 * number(rated):
            # Else a collector held above its rating stays at it, and nobody is told.
            volts = 1.05 * number(rated)
            part.estimate("That its collector breaks down a twentieth above what it may have is an estimate: the document has the same voltage for both.")
        # It lies across the junction of the collector, which conducts while it is saturated, and must not have a share of that.
        small = "1e-20" if f["start"] > 1e-19 else plain(f["start"] / 100, 1)
        rows.append("diode breaks%d %s %s is %s bv %s" % (at, *way(base, inner), put("little", small + "A") if small != "1e-20" else "1e-20A", put("breaks", si(volts, "V", 4))))
    part.model += rows
    return dict(kind=kind, at=at, names=names, p=p, r1=r1, r2=r2, **f)


def build(sheet, row):
    first = Product(sheet, row)
    mixed = any(line["part"].endswith((":n", ":p")) for line in sheet.tables["values"] if "part" in line)
    kinds = [Product(sheet, row, "n"), Product(sheet, row, "p")] if mixed else [first]
    pins = first.pins()
    joined = {word: name for name, _, _ in pins for word in name.split("_")}
    many = 2 if mixed else int(first.need("transistors"))
    if many > 2 or many == 2 and "B1" not in joined:
        raise Missing("a model for %d transistors" % many)
    part = Part(first, "transistor", "")
    for name, kind, pads in pins:
        part.pin(name, kind, pads, "required" if kind == "passive" else "")
    part.told, said = [], []
    for i in range(many):
        p = kinds[i if mixed else 0]
        t = channel(p, part, "" if not i else "_%d" % (i + 1), i + 1, joined)
        part.told.append(t)
        ends = t["main"][2:]
        said.append("%s, %s, %s, hFE %s" % (t["kind"].upper(), words(p.limit("volts")[1] or "-"), words(p.limit("amps")[1] or "-"),
                                            "%s to %s" % (plain(ends[0]), plain(ends[2])) if ends[0] and ends[2] else plain(ends[0] or ends[1] or ends[2])))
        if "pair" in t:
            said[-1] = "%s Darlington, %s, %s, hFE typically %s" % (t["kind"].upper(), words(p.limit("volts")[1] or "-"), words(p.limit("amps")[1] or "-"), plain(ends[1]))
        elif t["r1"] or t["r2"]:
            said[-1] += ", resistors " + " and ".join(words(si(r, "ohm")) for r in (t["r1"], t["r2"]) if r)
    part.brief = "%s, %s, %s" % (first.number, "; ".join(said if mixed else said[:1]) if many == 1 or mixed else "two " + said[0], case_name(first))
    part.estimate("That the current grows with the voltage as if by 100 V (`vaf`), and the gain backwards, are estimates.")
    for ic, typical in dict.fromkeys(faint(t) for t in part.told):
        if ic:
            part.notes.append("At %s its typical gain is %s; this one keeps that of larger currents." % (words(si(ic, "A")), plain(typical)))
    ratings(part, kinds)
    part.draw([line[0] for line in part.table])
    return part


def ratings(part, kinds):
    p = kinds[0]

    def least(what):
        found = [(number(q.limit(what)[1]), q.limit(what)) for q in kinds if q.limit(what)[1]]
        return min(found, key=lambda one: one[0])[1] if found else (None, None, "-")

    if len(kinds) > 1:
        part.notes.append("Ratings are those of the transistor that bears less.")
    for what in ("volts", "amps"):
        if least(what)[1] is None:
            raise Missing("limits " + what)
        part.rate(what, least(what)[1], least(what)[2])
    if least("peak-amps")[1]:
        part.rate("peak-amps", least("peak-amps")[1], least("peak-amps")[2])
    if least("gate")[1]:
        part.rate("base", least("gate")[1], least("gate")[2])
    elif not part.told[0]["r1"]:
        raise Missing("limits gate, the voltage from emitter to base")
    if not p.limit("junction")[1]:
        raise Missing("limits junction")
    part.rate_as_read("junction")
    part.rate("ambient", part.atoms["junction"], None)
    if p.limit("theta-ja")[1]:
        part.rate("theta-ja", p.limit("theta-ja")[1], p.limit("theta-ja")[2])
    elif p.high("watts"):
        part.rate("theta-ja", plain((number(p.limit("junction")[1]) - 25) / p.high("watts"), 3) + "C/W", None)
        part.notes.append("`theta-ja` is what `watts` at 25 C comes to.")
    else:
        raise Missing("limits theta-ja or watts")
    part.to_board("theta_jc", "theta_jl")
    derived_watts(part)
    esd = p.limit("esd-hbm")
    if esd[1]:
        part.rate("esd-hbm", esd[1], esd[2])


def faint(t):
    """A current below that of the best gain at which the typical one has fallen, which nothing in the model does."""
    for ic, _, _, typical, _ in t["table"]:
        if ic < t["main"][0] and typical and typical < (1 - NEAR) * t["bf"]:
            return ic, typical
    return None, None


def bench(names):
    """Short pulses, each with some rest behind it: the gain at each current of the table, then the voltage while it is saturated."""
    device, harness, found = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            q = "q%d%d" % (g + 1, i + 1)
            device.append("%s: %s" % (q, call(name, group, part)))
            for t in part.told:
                c, b, e = t["names"]
                b_ = "t%s_%d" % (q[1:], t["at"])
                harness.append("%s: Bench%s" % (b_, "Npn" if t["kind"] == "npn" else "Pnp"))
                harness += ["%s.V -- V24" % b_, "%s.%s -- GND" % (q, e)] if t["kind"] == "npn" else ["%s.E -- %s.%s" % (b_, q, e)]
                harness += ["%s.GND -- GND" % b_, "%s.B -- %s.%s" % (b_, q, b), "%s.C -- %s.%s" % (b_, q, c)]
                found.append((q, b_, t, part))
    device += [line for line in harness if line.startswith("q")]
    harness = [line for line in harness if not line.startswith("q")]
    steps, expects = [], []
    slots = 0
    for q, b, t, part in found:
        now = 1.0
        bears = max(number(part.atoms[k]) for k in ("amps", "peak_amps") if k in part.atoms)

        def pulse(settings):
            steps.extend("at %sms set %s.%s %s" % (plain(now, 9), b, what, value) for what, value in settings)
            steps.extend("at %sms set %s.%s %s" % (plain(now + 0.3, 9), b, what, "0" if what == "held" else "0A") for what, _ in settings if what != "volts")

        for ic, vce, least, typical, most in t["table"]:
            if ic > bears or ic == faint(t)[0]:
                continue
            h = typical or (math.sqrt(least * most) if least and most else least or most)
            base = ic / h
            low = max((1 - NEAR) * ic if typical else 0, least * base * 0.99 if least else 0)
            high = min((1 + NEAR) * ic if typical else 1e9, most * base * 1.01 if most else 1e9)
            pulse([("held", "1"), ("volts", si(vce, "V", 4)), ("base", si(base, "A", 4))])
            expects.append("expect current %s %s..%s from %sms to %sms" % (b, si(low, "A", 4), si(high, "A", 4) if high < 1e8 else "", plain(now + 0.25, 9), plain(now + 0.29, 9)))
            now += 2
        for ic, ib, typical, most in saturations(t["p"], "saturation"):
            if ic > bears:
                continue
            low = (1 - NEAR_VOLTS) * typical if typical else 0.05 * most
            high = min(x for x in ((1 + NEAR_VOLTS) * typical if typical else None, most * 1.01 if most else None) if x)
            pulse([("amps", si(ic, "A", 4)), ("base", si(ib, "A", 4))])
            ends = (low, high) if t["kind"] == "npn" else (10 - high, 10 - low)
            expects.append("expect volts %s.%s %s..%s from %sms to %sms" % (q, t["names"][0], si(ends[0], "V", 6), si(ends[1], "V", 6), plain(now + 0.25, 9), plain(now + 0.29, 9)))
            now += 2
        slots = max(slots, now)
    text = "// The gain at each current of the table and the voltage while it is saturated, in pulses of 0.3 ms: most of it is too much heat to last.\n"
    text += "// Within %d %% of a typical gain, and always between the ends of the table.\n" % (100 * NEAR)
    text += "use passive\nuse world/bench-supply\nuse world/bench-bipolar\nuse %s\n\ndevice Test {\n    net V24 24V\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n        main: BenchSupply\n        main.P -- V24\n        main.N -- GND\n"
    text += "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n\n"
    text += "scenario conducts for %sms {\n    set main.volts 24V\n" % plain(max(slots + 5, 30)) + "".join("    %s\n" % line for line in steps + expects) + "}\n"
    return {"main.nhl": text, "wrong/too-much-voltage.nhl": too_much(names[0][0], names[0][1])}


def too_much(name, group):
    part, t = group[0], group[0].told[0]
    c, b, e = t["names"]
    nets, device, harness, sets = stacked(1.1 * number(part.atoms["volts"]))
    high, low = (nets[-1], "GND") if t["kind"] == "npn" else ("GND", nets[-1])
    rest = "".join("    q.%s -- GND\n" % one for one in sorted({line[1] for line in part.table if line[2] != "no-connect"} - {c, b, e}))
    return """// S003
// A tenth more than it holds, while it is off.
use passive
use %s
use world/bench-supply

device Wrong {
%s    net GND ground
    q: %s
    q.%s -- up: Res(1k) -- %s
    q.%s -- %s
    q.%s -- %s
%s    harness {
%s    }
    board { test-points none }
}

scenario holds for 10ms {
%s}
""" % (part.path, device, call(name, group, part), c, high, b, low, e, low, rest, harness, sets)
