"""Field-effect transistors: one, two alike or an N and a P channel in a case."""

import math
from case import case_name
from package import Part, call, derived_watts, words
from sheet import Missing, Product, ends, number, plain, si

GROUP = "transistor"
TITLE = "Field-effect transistor"
# How far the bench may find the resistance from its typical number, and the body diode.
BENCH = 100.0  # A, the most that world/bench-fet gives
NEAR, NEAR_DIODE = 0.08, 0.08


def resistance(p):
    """[(gate voltage, ohms, amperes, typical, most)] of the table, the highest voltage first."""
    out = []
    for line in p.lines("on_ohms"):
        text = line.typical or line.most
        if text and line.condition.get("vgs", "-") != "-":
            amps = line.condition.get("id", "-")
            out.append((number(line.condition["vgs"]), number(text), number(amps) if amps != "-" else None, line.typical, line.most))
    if not out:
        raise Missing("on_ohms with vgs")
    return sorted(out, reverse=True)


def fit(p, table, threshold):
    """vto, kp and rds of R = rds + 1 / (kp (v - vto)), which is what a level-1 transistor has at a small voltage."""
    # At the current of the table half of what falls across it is missing at the gate, seen from the middle of the channel.
    lines = [(v - 0.5 * amps * r if amps and amps * r < v / 4 else v, r) for v, r, amps, _, _ in table]
    slope = p.lines("transconductance")
    kp = None
    if slope and slope[0].typical and slope[0].condition.get("id", "-") != "-":
        kp = number(slope[0].typical) ** 2 / (2 * number(slope[0].condition["id"]))
    lowest = min(v for v, _ in lines)
    best = None
    steps = [threshold * (0.7 + 0.01 * i) for i in range(91)]
    for vto in [v for v in steps if v < lowest - 0.1]:
        x = [1 / (v - vto) for v, _ in lines]
        if len(lines) > 1:
            mx, my = sum(x) / len(x), sum(r for _, r in lines) / len(lines)
            b = sum((a - mx) * (r - my) for a, (_, r) in zip(x, lines)) / sum((a - mx) ** 2 for a in x)
            a = my - b * mx
        else:
            b = 1 / kp if kp else lines[0][1] * 0.3 * (lines[0][0] - vto)
            a = lines[0][1] - b * x[0]
        if b <= 0 or a < 0:
            continue
        miss = max(abs(a + b * one / 1.0 - r) / r for one, (_, r) in zip(x, lines))
        # Where the resistances leave a choice the transconductance decides, and then the typical threshold.
        rank = (round(miss, 2), round(abs(math.log(b * kp)), 1) if kp and len(lines) > 1 else 0, abs(vto - threshold))
        if best is None or rank < best[0]:
            best = (rank, vto, 1 / b, a, miss)
    if best is None or best[4] > NEAR / 2:
        raise Missing("on_ohms: no level-1 transistor has these resistances%s" % ("" if best is None else ", the best is %.0f %% off" % (100 * best[4])))
    return best[1], best[2], best[3]


def charges(p, part):
    """cgs, cgd and cds in farads."""
    ciss, coss, crss = (p.need(item) for item in ("input_capacitance", "output_capacitance", "reverse_capacitance"))
    drain, lines = p.value("gate_drain_charge"), p.lines("gate_charge")
    cds = max(coss - crss, 0.05 * coss)
    for line in lines:
        vds = line.condition.get("vds") or "-"
        if drain and (line.typical or line.most) and "-" not in (vds, line.condition.get("vgs", "-")):
            vds, vgs, total = number(vds), ends(line.condition["vgs"])[1], number(line.typical or line.most)
            cgd = drain / vds
            cgs = (total - cgd * (vgs + vds)) / vgs
            if cgs > 0:
                part.notes.append("The capacitances of the gate take the charge that the document tells, which is what switching costs.")
                return cgs, cgd, cds
    return ciss - crss, crss, cds


def channel(p, part, tag, at, joined):
    """The element of one transistor."""
    kind = p.text("channel") or ""
    if kind not in ("n", "p"):
        raise Missing("channel")
    table = resistance(p)
    line = p.lines("gate_threshold")
    if not (line and line[0].least and line[0].most):
        raise Missing("gate_threshold, lowest and highest")
    least, most = number(line[0].least), number(line[0].most)
    typical = number(line[0].typical) if line[0].typical else (least + most) / 2
    vto, kp, rds = fit(p, table, typical)
    cgs, cgd, cds = charges(p, part)
    diode = p.lines("diode_voltage")
    if diode and diode[0].condition.get("is", "-") != "-":
        volts, amps = number(diode[0].typical or diode[0].most), number(diode[0].condition["is"])
        if not diode[0].typical:
            part.notes.append("The document has the highest voltage of its body diode only, and so has the model: it loses less there than is computed.")
    else:
        volts, amps = 0.8, 0.3 * number(p.limit("amps")[1] or "1A")
        part.estimate("What its body diode loses is an estimate, 0.8 V at a third of its current: the document does not say it.")
    ohms = min(0.05 / amps, 3 * table[0][1])
    start = amps * math.exp(-(volts - amps * ohms) / (1.2 * 0.02585))
    pick = lambda end: next((n for n in ("%s%d" % (end, at), end) if n in joined), None) or joined.get("%s%d" % (end, at))
    names = [joined.get(end + str(at)) or joined.get(end) for end in "DGS"]
    if None in names:
        raise Missing("pins.csv: gate, drain and source of transistor %d" % at)
    values = [("vto", si(vto, "V", 4)), ("kp", plain(kp, 3)), ("lambda", "0.01"), ("rds", si(rds, "ohm")), ("cgs", si(cgs, "F")), ("cgd", si(cgd, "F")),
              ("cds", si(cds, "F")), ("body_is", plain(start, 3) + "A"), ("body_n", "1.2"), ("body_rs", si(ohms, "ohm"))]
    text = " ".join("%s %s" % (name, part.atom(name + tag, value)) for name, value in values)
    part.model.append("%smos %s%d %s %s" % (kind, kind, at, " ".join(names), text))
    return kind, table, (least, most), (volts, amps, not diode or bool(diode[0].typical))


def hot(p):
    """How many times the resistance at 25 degrees it has at 125; the documents tell it for 100 to 175."""
    for line in p.lines("on_ohms_hot"):
        for cold in p.lines("on_ohms"):
            if cold.condition.get("vgs") != line.condition.get("vgs"):
                continue
            for end in ("typical", "most"):
                if getattr(line, end) and getattr(cold, end):
                    warm = number(line.condition["tj"])
                    return round(1 + (number(getattr(line, end)) / number(getattr(cold, end)) - 1) * 100 / (warm - 25), 2), end
    return None, None


def build(sheet, row):
    first = Product(sheet, row)
    mixed = any(line["part"].endswith((":n", ":p")) for line in sheet.tables["values"] if "part" in line)
    kinds = [Product(sheet, row, "n"), Product(sheet, row, "p")] if mixed else [first]
    pins = first.pins()
    joined = {}
    for name, _, _ in pins:
        for word in name.split("_"):
            joined[word] = name
    many = 2 if mixed else int(first.need("transistors"))
    if many > 2 or many == 2 and "G1" not in joined:
        raise Missing("a model for %d transistors" % many)
    part = Part(first, "transistor", "")
    part.uses = ["model/gate"]
    for name, kind, pads in pins:
        part.pin(name, kind, pads, "required" if kind == "passive" else "")
    part.told, said = [], []
    for i in range(many):
        p = kinds[i if mixed else 0]
        kind, table, limits, diode = channel(p, part, "" if not i else "_2", i + 1, joined)
        part.told.append((kind, i + 1, table, diode, p))
        prefix = "p_" if mixed and kind == "p" else ""
        if not i or mixed:
            for name, value in zip(("least", "most"), limits):
                part.extra.append("param %s%s voltage %s" % (prefix.replace("_", "-"), name, si(value, "V", 4)))
        low = table[-1]
        said.append("%s-channel, %s, %s at %s" % (kind.upper(), words(p.limit("volts")[1] or "-"), words(si(low[1], "ohm")), words(si(low[0], "V"))))
    part.behavior = ['behavior "model/gate/gate.c" { symbol gate_model }']
    part.brief = "%s, %s, %s" % (first.number, "; ".join(said if mixed else said[:1]) if not many == 2 or mixed else "two " + said[0], case_name(first))
    part.estimate("The slope of the current with the voltage (`lambda`) and that of the body diode (`body_n`, `body_rs`) are estimates; the diode goes "
                  "through the voltage of the table.")
    worst = kinds[-1]
    if mixed:
        part.notes.append("Ratings are those of the transistor that bears less.")
    ratings(part, kinds)
    amps = words(part.atoms["amps"])
    part.brief = part.brief.replace(" V, ", " V, %s, " % amps, 1)
    part.draw([line[0] for line in part.table])
    return part


def ratings(part, kinds):
    p = kinds[0]

    def least(what):
        """Of two transistors with ratings of their own the one that bears less."""
        found = [(number(q.limit(what)[1]), q.limit(what)) for q in kinds if q.limit(what)[1]]
        return min(found, key=lambda one: one[0])[1] if found else (None, None, "-")

    for what in ("volts", "gate"):
        if least(what)[1] is None:
            raise Missing("limits " + what)
        part.rate(what, least(what)[1], least(what)[2])
    if p.high("theta-ja") is None:
        raise Missing("limits theta-ja")
    part.rate("theta-ja", p.limit("theta-ja")[1], p.limit("theta-ja")[2])
    if not p.limit("junction")[1]:
        raise Missing("limits junction")
    part.rate_as_read("junction")
    part.rate("ambient", part.atoms["junction"], None)
    derived_watts(part)
    warm, end = hot(p)
    if warm:
        part.ratings["hot"] = part.atom("hot", plain(warm))
    else:
        part.ratings["hot"] = part.atom("hot", "1.7")
        part.estimate("That its resistance is 1.7 times as high at 125 C is an estimate: no table of the document tells it, and a curve, if there is one, was not read.")
    if least("amps")[1]:
        part.rate("amps", least("amps")[1], least("amps")[2])
    else:
        watts = number(part.atoms["watts"])
        amps = min(math.sqrt(watts / (resistance(q)[0][1] * (warm or 1.7))) for q in kinds)
        part.rate("amps", si(amps, "A", 2), None)
        part.notes.append("The document rates the lasting current for a cooled case alone: `amps` is what the dissipation in still air allows at a warm resistance.")
    if least("peak-amps")[1]:
        part.rate("peak-amps", least("peak-amps")[1], least("peak-amps")[2])
    else:
        part.rate("peak-amps", si(4 * number(part.atoms["amps"]), "A"), None)
        part.estimate("The document has no current for pulses: four times the lasting one is an estimate.")
    part.to_board("theta_jc", "theta_jl")
    esd = p.limit("esd-hbm")
    if esd[1]:
        part.rate("esd-hbm", esd[1], esd[2])


def bench(names):
    """Every transistor at each line of its table, forwards and then backwards through its body diode."""
    device, harness, scenarios, uses = [], [], [], {"passive", "world/bench-supply", "world/bench-fet"}
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            q = "q%d%d" % (g + 1, i + 1)
            device.append("%s: %s" % (q, call(name, group, part)))
            joined = {word: line[1] for line in part.table for word in line[1].split("_")}
            for kind, at, table, (volts, amps, typical), p in part.told:
                gate, drain, source = (joined.get(end + str(at)) or joined[end] for end in "GDS")
                t = "%st%d" % (q, at)
                harness += ["%s: Bench%sFet" % (t, kind.upper()), "%s.V -- V24" % t, "%s.GND -- GND" % t, "%s.G -- %s.%s" % (t, q, gate),
                            "%s.X -- %s.%s" % (t, q, drain if kind == "n" else source)]
                device.append("%s.%s -- GND" % (q, source if kind == "n" else drain))
                scenarios.append((q, t, drain if kind == "n" else source, kind, table, volts, amps, typical, part))
    steps, expects, now = [], [], 1.0
    slots = max(len(s[4]) for s in scenarios)
    for slot in range(slots):
        for q, t, pin, kind, table, volts, amps, typical, part in scenarios:
            if slot >= len(table):
                continue
            # The lowest gate voltage first, and no more current than it bears for good.
            vgs, ohms, at_amps, typ, most = table[::-1][slot]
            flow = min(x for x in (at_amps, number(part.atoms["amps"]), BENCH) if x)
            steps += ["at %sms set %s.gate %s" % (plain(now), t, si(vgs, "V", 4)), "at %sms set %s.amps %s" % (plain(now), t, si(flow, "A", 4))]
            low, high = (ohms * (1 - NEAR), ohms * (1 + NEAR)) if typ else (0.3 * ohms, ohms)
            high = min(high, number(most)) if most else high
            expects.append("expect volts %s.%s %s..%s from %sms to %sms" % (q, pin, si(low * flow, "V", 4), si(high * flow, "V", 4), plain(now + 0.5), plain(now + 1)))
        now += 1
    for q, t, pin, kind, table, volts, amps, typical, part in scenarios:
        steps += ["at %sms set %s.gate 0V" % (plain(now), t), "at %sms set %s.amps 0A" % (plain(now), t), "at %sms set %s.back %s" % (plain(now + 0.1), t, si(min(amps, BENCH), "A", 4))]
        low, high = (volts * (1 - NEAR_DIODE), volts * (1 + NEAR_DIODE)) if typical and amps <= BENCH else (0.5 * volts, volts * 1.01)
        expects.append("expect volts %s.%s -%s..-%s from %sms to %sms" % (q, pin, si(high, "V", 4), si(low, "V", 4), plain(now + 0.6), plain(now + 1)))
    # Heat is an average over a second: whoever gets as warm as that rests for the remainder of it.
    warm = max(number(part.atoms["amps"]) ** 2 * table[-1][1] * slots / (slots + 2) / number(part.atoms["watts"]) + volts * amps / (slots + 2) / number(part.atoms["watts"])
               for _, _, _, _, table, volts, amps, _, part in scenarios)
    steps += ["at %sms set %s.back 0A" % (plain(now + 1), s[1]) for s in scenarios]
    head = "// Each gate voltage of the table with its current, the resistance within %d %% of the typical one and never above the highest;\n" % (100 * NEAR)
    head += "// then backwards through the body diode.\n"
    main = head + "\n".join("use " + u for u in sorted(uses | {names[0][1][0].path})) + "\n\ndevice Test {\n    net V24 24V\n    net GND ground\n"
    main += "".join("    %s\n" % line for line in device) + "    harness {\n        main: BenchSupply\n        main.P -- V24\n        main.N -- GND\n"
    main += "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n\n"
    main += "scenario conducts for %sms {\n    set main.volts 24V\n" % (plain(now + 2) if warm < 0.7 else "1000") + "".join("    %s\n" % line for line in steps + expects) + "}\n"
    return {"main.nhl": main, "wrong/gate-too-high.nhl": gate_too_high(call(names[0][0], names[0][1], names[0][1][0]), names[0][1][0])}


def gate_too_high(name, part):
    limit = number(part.atoms["gate"])
    kind, at, _, _, _ = part.told[0]
    joined = {word: line[1] for line in part.table for word in line[1].split("_")}
    gate, drain, source = (joined.get(end + str(at)) or joined[end] for end in "GDS")
    high, low = ("V", "GND") if kind == "n" else ("GND", "V")
    rest = sorted({line[1] for line in part.table if line[2] != "no-connect"} - {gate, drain, source})
    return """// C073
// A fifth more between gate and source than it bears.
use passive
use %s
use world/bench-supply

device Wrong {
    net V %s
    net GND ground
    q: %s
    q.%s -- %s
    %s -- load: Res(10k) -- q.%s
    %s -- up: Res(1k) -- q.%s
%s    harness {
        main: BenchSupply
        main.P -- V
        main.N -- GND
    }
    board { test-points none }
}
""" % (part.path, si(1.2 * limit, "V"), name, source, low, high, drain, high, gate, "".join("    q.%s -- GND\n" % r for r in rest))
