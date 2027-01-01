"""Linear regulators with a fixed output or one that two resistors at FB set, with and without an enable pin."""

import re
from case import case_name
from package import Part, call, derived_theta, derived_watts, no_lockout, words, capacitor_above
from sheet import Missing, Product, ends, number, plain, si, split

GROUP = "power"
TITLE = "Linear regulator"
# Names of enable pins that model/ldo/discharge.c knows.
KNOWN = ("EN", "CE", "VEN", "ON", "SHDN", "NSHDN", "STBY", "ON_OFF")
# The resistor from FB to ground on the bench, and those from the output to FB of which one is taken, ohm.
RISE = 1e-3  # s, the start of one with FB whose document has no time for it
FOOT, UPPER = 10e3, (4700.0, 10e3, 18e3, 22e3, 30e3, 47e3)
# A digit in the last place that a current of the bench may be off, besides its limits.
NEAR = 0.1


def slope(p, item, volts, by, span=None):
    """A regulation as it is printed, in volts at the output for each volt or ampere of `by`; `span` is taken where the document names
    no range."""
    lines = p.lines(item)
    text = lines and (lines[0].typical or lines[0].most)
    if not text:
        return None
    value, unit = number(text), split(text)[1]
    if "/" in unit and unit.split("/")[1] not in ("V", "A", "mA"):
        raise Missing("%s in %s" % (item, unit))
    if "/" not in unit:
        told = lines[0].condition.get(by, "-")
        span = told if told != "-" else span or "-"
        if span == "-":
            raise Missing("%s: over which %s" % (item, by))
        low, high = [offset(end, volts) for end in span.split("..")] if ".." in span else (None, None)
        if low is None or high is None:
            raise Missing("%s: over which %s" % (item, by))
        value /= high - low
    return abs(value * (volts if unit.startswith("%") else 1e-6 * volts if unit.startswith("ppm") else 1))


def offset(text, volts):
    """`vout+1V` and `5.5V`."""
    if text.startswith("vout"):
        return volts + (number(text[4:]) if text[4:] else 0)
    return number(text) if split(text) else None


# Of the least voltage that switches on: where a document has no threshold for the way down.
SURELY_LOW = 0.8


def in_shares(p):
    """Whether the levels of its enable pin are shares of its supply."""
    return any("xVCC" in (line.least or "") + (line.most or "") for item in ("enable_high", "enable_low") for line in p.lines(item))


def level_words(p, pin, supply):
    """`vih` and `vil` as a package has them; `supply` is the pin of which they are shares."""
    if not in_shares(p):
        return "vih %s vil %s" % tuple(si(one, "V") for one in levels(p, pin))
    return "supply %s vih %s vil %s" % ((supply,) + tuple(plain(one) for one in levels(p, pin, 1.0)))


def levels(p, pin, at=None):
    """`vih` and `vil`: what surely switches on and off. Shares of the supply are taken from `at` volts."""
    high = p.value("enable_high", ("least", "typical", "most")) or p.value("enable_rise", ("most", "typical", "least"))
    low = p.value("enable_low", ("most", "typical", "least")) or p.value("enable_fall", ("least", "typical", "most"))
    if low is None and p.lines("enable_rise"):
        low = SURELY_LOW * p.value("enable_rise", ("least", "typical", "most"))
    if high is None or low is None:
        raise Missing("levels of " + pin)
    if not in_shares(p):
        return high, low
    if at is None:
        raise Missing("enable_high and enable_low in volts")
    if any("xVCC" not in (line.least or line.most or "") for item in ("enable_high", "enable_low") for line in p.lines(item)):
        raise Missing("enable_high and enable_low both in volts or both as shares of the supply")
    return high * at, low * at


def build(sheet, row):
    return make(Product(sheet, row))


def make(p, reference=False):
    """`reference`: a precise one, whose document need not ask for capacitors."""
    pins = p.pins()
    of = {kind: [name for name, k, _ in pins if k == kind] for kind in ("power-in", "power-out", "ground", "input", "analog", "open-drain")}
    volts, held, set_by = p.value("output_voltage"), None, None
    if volts is None:
        # Two resistors at FB: all that depends on the output counts from what the bench has.
        held, set_low, set_high = p.value("reference_voltage"), p.value("adjust_range", ("least",)), p.value("adjust_range", ("most",))
        if "FB" not in of["analog"] or held is None or set_high is None:
            raise Missing("output_voltage, or a pin FB with reference_voltage and adjust_range")
        set_low = max(set_low or held, held)
        top = min(set_high, ends(p.limit("operating", of["power-in"][0])[1] or "0V")[1] - 1)
        set_by = min((one for one in UPPER if set_low <= held * (1 + one / FOOT) <= top), key=lambda one: abs(held * (1 + one / FOOT) - 3.3), default=None)
        if set_by is None:
            raise Missing("adjust_range that the bench can set")
        volts = held * (1 + set_by / FOOT)
    others = [name for name in of["input"] if name not in KNOWN] if held else []
    of["input"] = [name for name in of["input"] if name not in others]
    if len(of["power-in"]) != 1 or len(of["power-out"]) != 1 or not of["ground"] or len(of["input"]) > 1:
        raise Missing("a model for these pins: one input, one output, ground and at most one enable")
    vin, vout, gnd = of["power-in"][0], of["power-out"][0], of["ground"][0]
    enable = (of["input"] or [None])[0]
    if enable and p.text("enable_active", default="high") != "high":
        raise Missing("a model for an enable pin that switches on when it is low")
    amps, amps_text = p.high("amps"), p.limit("amps")[1]
    if amps is None:
        raise Missing("limits amps")
    told = words(p.text("output_voltage")) if not held else "%s to %s" % (words(si(set_low, "V")), words(si(set_high, "V")))
    part = Part(p, "regulator", "%s, %s, %s, %s" % (p.number, told, words(amps_text), case_name(p)))
    part.uses = ["passive"]
    shown = part.atom("output", si(volts, "V", 5))
    part.params = [("output", "voltage")] if not held else []

    # What it takes.
    iq = p.value("quiescent_current") or 0.0
    if not iq:
        raise Missing("quiescent_current")
    rest = p.value("shutdown_current") if enable else None
    rest = min(rest or 0.0, iq / 2)
    lines = p.lines("dropout")
    if not lines:
        raise Missing("dropout")
    drops = [(number(line.condition["iout"]), line.typical, line.most) for line in lines if line.condition.get("iout", "-") != "-"]
    drops = [one for one in drops if one[0] > 0]
    if not drops:
        raise Missing("dropout with its current")
    drop_amps, typical, most = max(drops, key=lambda one: one[0])
    drop = number(typical or most)
    if not typical:
        part.notes.append("At %s the document has the highest dropout only, and so has the model." % words(si(drop_amps, "A")))
    limit = p.value("current_limit", ("typical", "least", "most"))
    if limit is None:
        limit = 1.5 * amps
        part.estimate("The document names no current limit: one and a half times the rated current is an estimate.")
    limit = max(limit, 1.02 * amps)
    foot = p.value("short_current")
    # The model lets the limit fall in a straight line with the output, and a regulator in dropout has a lower one.
    sagged = 1 - drop / drop_amps * amps / volts
    if foot and foot < limit and foot + (limit - foot) * sagged < 1.1 * amps:
        least = min((1.1 * amps - limit * sagged) / (1 - sagged), 0.99 * limit)
        part.notes.append("Its limit falls to %s in a short; here only to %s, for in a straight line it would not leave its rated current in dropout." % (words(si(foot, "A")), words(si(least, "A"))))
        foot = least
    out = slope(p, "load_regulation", volts, "iout") if not held else 0.0
    if out is None:
        out = 0.005 * volts / amps
        part.estimate("The document has no load regulation: 0.5 % at full load is an estimate.")
    line = slope(p, "line_regulation", volts, "vin", "vout+0.5V.." + p.limit("operating", vin)[1] if p.limit("operating", vin)[1] else None) if not held else 0.0
    if line and p.lines("line_regulation")[0].condition.get("vin", "-") == "-" and "/" not in (p.lines("line_regulation")[0].typical or p.lines("line_regulation")[0].most):
        part.estimate("The document does not say over which input its line regulation holds: all that it takes is an estimate.")
    if line is None:
        line = 0.001 * volts
        part.estimate("The document has no line regulation: 0.1 % for a volt is an estimate.")
    start = p.value("startup_time")
    words_of = "volts %s dropout_ohms %s limit %s" % (shown, part.atom("drop", si(drop / drop_amps, "ohm")), part.atom("limit", si(limit, "A")))
    words_of += (" short " + part.atom("short", si(foot, "A")) if foot and foot < limit else "") + " iq " + part.atom("iq", si(iq - rest, "A", 4))

    # Pins and what hangs at them.
    own, ohms = "", None
    goes = bool(enable) and in_shares(p)
    if held and enable and enable not in ADJUSTED:
        raise Missing("a model for an enable pin with the name %s beside FB" % enable)
    if goes and (enable not in KNOWN or p.text("enable_active", default="high") != "high"):
        raise Missing("a model for an enable pin with the name %s whose levels are shares of the supply" % enable)
    if enable:
        high, low = levels(p, enable, 1.0)
        ohms = p.value("enable_ohms")
        words_of += " en_volts %s" % ("0.5V" if goes else si((high + low) / 2, "V"))
        own = level_words(p, enable, vin) + part.absolute(enable)
        own += " required" if not ohms else ""
    vary = p.lines("output_tolerance")
    given = p.lines("output_voltage" if not held else "reference_voltage")[0]
    if held and given.least and given.most:
        low_out, high_out, tol_page = volts * number(given.least) / held, volts * number(given.most) / held, given.page
    elif given.least and given.most:
        low_out, high_out, tol_page = number(given.least), number(given.most), given.page
    elif vary and vary[0].most and split(vary[0].most):
        share = number(vary[0].most)
        low_out, high_out, tol_page = volts * (1 + (number(vary[0].least) if vary[0].least else -share)), volts * (1 + share), vary[0].page
    else:
        raise Missing("output_tolerance")
    # Some makers count the accuracy without a load.
    sagged = min(low_out, volts - 1.02 * out * amps)
    if sagged < low_out:
        part.notes.append("Its accuracy is promised with little load: at %s it loses %s more." % (words(amps_text), words(si(out * amps, "V", 2))))
    for name, kind, pads in pins:
        if name == vin:
            low, top, page = p.limit("operating", vin)
            if not top:
                raise Missing("limits operating " + vin)
            # A maker who names no lowest voltage means that it has to be above the output.
            text = "operating %s" % part.atom("takes", "%s..%s" % (low or si(volts, "V", 5), top)) + part.absolute(vin)
            part.limits.append(("operating", vin, low or "-", top, page))
        elif name == vout:
            window = "%s..%s" % (si(sagged, "V", 5), si(high_out, "V", 5))
            text = "operating %s" % part.atom("window", window) if not held else ""
            text += part.absolute(vout).replace(" over-supply", " supply %s over-supply" % vin)
            if not held:
                part.limits.append(("operating", vout, "", "", "-"))
        elif name == enable:
            text = own
        elif held and name in ["FB"] + others:
            # What another input chooses is not here; it is for whoever draws the board to say where it goes.
            text = part.absolute(name).strip() + " required"
            kind = "analog"
        elif kind in ("analog", "open-drain"):
            text = part.absolute(name).strip() + " optional"
        else:
            text = ""
        part.pin(name, kind, pads, text)
    for item, pin in (("input_capacitor", vin), ("output_capacitor", vout)):
        found = p.lines(item)
        if not found:
            if item == "output_capacitor" and not reference:
                raise Missing(item)
            if item == "input_capacitor" and reference:
                part.needs.append("need decoupling %s 100nF within 4mm" % vin)
                part.estimate("The capacitor of 100 nF at its input is an estimate.")
            continue
        if split(found[0].typical or found[0].least or "") is None:
            raise Missing(item)
        if not number(found[0].typical or found[0].least):
            part.notes.append("It needs no capacitor at %s." % pin)
            continue
        farads = found[0].typical or found[0].least
        if abs(number(farads) / 330e-9 - 1) < 0.01 and not found[0].most:
            part.notes.append("The document has %s at %s; no such capacitor is in the registry: 1 uF is the next for which there are some that bear enough volts." % (words(farads), pin))
            farads = "1uF"
        elif not found[0].typical and capacitor_above(number(farads)) and capacitor_above(number(farads)) > 1.01 * number(farads):
            more = si(capacitor_above(number(farads)), "F")
            if not found[0].most or number(more) <= number(found[0].most):
                part.notes.append("The document wants at least %s at %s; no such capacitor is in the registry, and %s is the next." % (words(farads), pin, words(more)))
                farads = more
        text = "decoupling %s %s within 4mm" % (pin, farads)
        if found[0].most and item == "output_capacitor":
            text += " at-most " + found[0].most
        esr = p.lines("output_esr")
        if item == "output_capacitor" and esr and esr[0].most:
            text += " esr %s..%s" % (esr[0].least or "0ohm", esr[0].most)
        part.needs.append("need " + text)

    if held:
        adjusted(part, p, (vin, vout, gnd, enable), held, start, (iq, rest), "dropout_ohms %s limit %s" % (si(drop / drop_amps, "ohm"), si(limit, "A")), told)
        if foot and foot < limit:
            part.notes.append("Left out: that its limit falls to %s in a short." % words(si(foot, "A")))
    else:
        part.model.append("ldo reg %s %s %s %s %s out_ohms %s line %s%s" % (
        vin, vout, gnd, "GO" if goes else enable or vin, words_of, part.atom("out", si(out, "ohm")), part.atom("line", plain(line, 3)), " soft_start " + si(start, "s") if start else ""))
    if p.text("reverse") != "blocked":
        part.model.append("diode back %s %s is 1e-12A rs %s" % (vout, vin, part.atom("back", si(0.7 * drop / drop_amps, "ohm", 2))))
        part.estimate("From output to input when the input collapses first: the diode of the pass transistor, whose resistance is an estimate.")
    if ohms:
        part.model.append("resistor en_pull %s %s ohms %s" % (enable, gnd if p.text("enable_open", default="off") == "off" else vin, si(ohms, "ohm", 4)))
    drain = p.value("discharge_ohms")
    if drain and held and enable:
        part.model.append("switch discharge %s %s ron %s roff 1Gohm" % (vout, gnd, si(drain, "ohm", 4)))
    elif drain and enable in KNOWN:
        part.model.append("switch discharge %s %s ron %s roff 1Gohm" % (vout, gnd, si(drain, "ohm", 4)))
        part.behavior = ['behavior "model/ldo/discharge.c" { symbol ldo_discharge; supply %s on 1.3V off 1.2V }' % vin]
        part.uses.append("model/ldo")
    elif drain:
        part.notes.append("Left out: that %s take the charge from its output while it is off." % words(si(drain, "ohm")))
    if goes and not held:
        # The regulator of the circuit has one level in volts; shares of the supply are for the C to compare.
        part.model.append("supply go GO %s volts 0V ohms 1kohm" % gnd)
        part.extra.append("param on_level number 1")
        part.behavior = ['behavior "model/ldo/low.c" { symbol ldo_low; supply %s on 1.3V off 1.2V }' % vin]
        part.uses += ["model/ldo"] * ("model/ldo" not in part.uses)
    if rest and not held:
        part.model.append("load self %s %s amps %s volts_min 1V" % (vin, gnd, si(rest, "A")))
    mute = [name for name in of["analog"] if not held or name != "FB"] + others + of["open-drain"]
    if mute:
        part.notes.append("Left out: what happens at %s." % ", ".join(mute))
    loaded = p.value("loaded_current")
    if loaded and loaded > 1.5 * iq:
        part.notes.append("Left out: that it takes %s itself at full load." % words(si(loaded, "A")))
    no_lockout(part)
    if p.value("shutdown_temperature"):
        part.notes.append("Left out: that it switches off at %s C." % plain(p.value("shutdown_temperature")))

    part.rate_as_read("amps", "theta-ja", "junction", "ambient", "esd-hbm")
    derived_theta(part)
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja or watts")
    derived_watts(part)
    part.to_board("theta_jc_bottom", "theta_jb")
    part.draw([line[0] for line in part.table])
    top_volts = ends(p.limit("operating", vin)[1])[1]
    window = (low_out, high_out, sagged)
    out, esr = p.lines("output_capacitor"), p.lines("output_esr")
    # 100 uF with 320 mohm, capacitor/vzh; what a ceramic one has is less than 10.
    wet = bool(out and esr and esr[0].least and esr[0].most and number(esr[0].least) > 0.01)
    if wet and not (number(esr[0].least) <= 0.32 <= number(esr[0].most) and number(out[0].typical or out[0].least) <= 100e-6):
        raise Missing("a capacitor for its bench with so much in series")
    part.told = dict(wet=wet, set_by=set_by, others=others, vin=vin, vout=vout, gnd=gnd, grounds=of["ground"], enable=enable, shares=goes, high=number(si(high, "V")) if enable else 0.0, volts=volts, amps=amps, window=window, drop=(drop_amps, typical, most),
                     iq=iq, rest=rest, top=top_volts, start=start or 0.0, least=number(p.limit("operating", vin)[0] or "0V"),
                     absolute=p.limit("absolute", vin)[1], iq_line=p.lines("quiescent_current")[0], rest_line=(p.lines("shutdown_current") or [None])[0])
    return part


# Those that model/ldo/adjust.c knows.
ADJUSTED = ("EN", "CE", "SHDN", "NSHDN")


def adjusted(part, p, pins, held, start, takes, words_of, told):
    """The circuit of one that holds FB: the pass transistor follows an amplifier, HELD, which model/ldo/adjust.c gives its reference."""
    vin, vout, gnd, enable = pins
    part.extra += ["param reference voltage " + si(held, "V", 5), "param rise time " + si(start or RISE, "s"), "param quiet current " + si(takes[0], "A", 4), "param rest current " + si(takes[1], "A", 4)]
    bias = p.value("adjust_current")
    part.notes.append("The resistors at FB make its output, FB times one and their ratio; the document has it for %s." % told)
    part.model += [
        "ldo reg %s MADE HELD GO volts 1mV %s out_ohms 10mohm line 0 en_volts 0.5V" % (vin, words_of),
        # A node of its own, for the check takes `volts` for what the pin delivers.
        "resistor lead MADE %s ohms 1mohm" % vout,
        "supply ref WANTED %s volts 0V ohms 1ohm" % gnd,
        # Counted from the output: what is missing at FB is a current then, and nothing goes on rising in a short or in dropout.
        "sense follow WANTED FB HELD MADE %s %s gain 10 gbw 10MHz ohms 100ohm%s" % (vin, gnd, " ib " + si(bias, "A") if bias else ""),
        "supply go GO HELD volts 0V ohms 1kohm",
        "load self %s %s amps %s volts_min 1V" % (vin, gnd, si(takes[1], "A", 4))]
    part.behavior = ['behavior "model/ldo/adjust.c" { symbol ldo_adjust; supply %s on 1.3V off 1.2V }' % vin]
    part.uses.append("model/ldo")
    part.estimate("How it answers is an estimate: 1 mV less at FB for each ampere, and that within a microsecond.")
    if not start:
        part.estimate("The document has no time for the start: %s is an estimate." % words(si(RISE, "s")))
    if p.lines("load_regulation") or p.lines("line_regulation"):
        part.notes.append("Left out: what the output loses with load and input, %s." % " and ".join(
            words(p.lines(item)[0].typical or p.lines(item)[0].most) + " " + name for item, name in (("load_regulation", "at the output"), ("line_regulation", "at the input")) if p.lines(item)))


def near(line, value):
    """The window of a number: its ends in the table, and a tenth around the typical one."""
    low = number(line.least) if line.least else value * (1 - NEAR)
    high = number(line.most) if line.most and not line.typical else value * (1 + NEAR)
    return min(low, value * (1 - NEAR)), high


def bench(names):
    """Each version at no load, at full load, with too little at its input, and switched off."""
    device, harness, sets, first, last, beside = [], [], [], [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, u = part.told, "u%d%d" % (g + 1, i + 1)
            vin, vout = "IN_" + u.upper(), "OUT_" + u.upper()
            # Enough for its whole load, where the document has the dropout at a part of it.
            needs = number(t["drop"][1] or t["drop"][2])
            up = min(max(t["volts"] + 1, t["volts"] + 1.5 * needs, t["volts"] + 1.2 * needs * t["amps"] / t["drop"][0], t["least"]), t["top"])
            device += ["net %s %s" % (vin, si(up, "V", 4)), "net %s %s" % (vout, si(t["volts"], "V", 5)), "%s: %s" % (u, call(name, group, part)),
                       "%s.%s -- %s" % (u, t["vin"], vin), "%s.%s -- %s" % (u, t["vout"], vout)] + ["%s.%s -- GND" % (u, one) for one in t["grounds"]]
            if t["wet"]:
                # A ceramic one has too little in series.
                device += ["%s -- w_%s: Vzh(100uF) -- GND" % (vout, u)]
                beside.append((u, t["vout"]))
            if t["set_by"]:
                device += ["%s -- a_%s: Res(%s) -- %s.FB -- b_%s: Res(%s) -- GND" % (vout, u, si(t["set_by"], "ohm"), u, u, si(FOOT, "ohm"))] + ["%s.%s -- GND" % (u, one) for one in t["others"]]
            harness += ["s_%s: BenchSupply" % u, "s_%s.P -- %s" % (u, vin), "s_%s.N -- GND" % u, "l_%s: BenchLoad" % u, "l_%s.P -- %s" % (u, vout), "l_%s.N -- GND" % u]
            sets.append("set s_%s.volts %s" % (u, si(up, "V", 4)))
            if t["enable"]:
                device += ["net ON_%s 3.3V" % u.upper(), "%s.%s -- ON_%s" % (u, t["enable"], u.upper())]
                harness += ["e_%s: BenchSupply" % u, "e_%s.P -- ON_%s" % (u, u.upper()), "e_%s.N -- GND" % u]
                high = t["high"] * (up if t["shares"] else 1)
                # Levels that are shares go down with the supply below, and so does what the pin bears.
                sets.append("set e_%s.volts %s" % (u, si(max(high * 1.03, max(t["volts"] * 0.97, t["least"])) if t["shares"] else max(high * 1.1, min(up, 3.3)), "V", 4)))
            low, top, sagged = t["window"]
            at, typical, most = t["drop"]
            drop = number(typical or most)
            load = min(t["amps"], at)
            # It lasts a third of the time; no more than its case then takes the heat of.
            full = min(t["amps"], 0.9 * 3 * number(part.atoms["watts"]) / (up - t["volts"]))
            first += ["at 20ms set l_%s.amps %s" % (u, si(full, "A", 4)), "expect volts %s %s..%s from 12ms to 19ms" % (vout, si(low, "V", 5), si(top, "V", 5)),
                      "expect volts %s %s..%s from 19ms" % (vout, si(sagged, "V", 5), si(top, "V", 5))]
            # Its own current while nothing is taken from it.
            a, b = near(t["iq_line"], t["iq"])
            through = t["volts"] / (t["set_by"] + FOOT) if t["set_by"] else 0.0
            first.append("expect current s_%s %s..%s from 15ms to 19ms" % (u, si(a + through, "A", 4), si(b + through + (1e-8 if t["set_by"] else 1e-3 * b), "A", 4 if t["set_by"] else 5)))
            short = max(t["volts"] * 0.97, t["least"])
            if short < t["volts"]:
                last += ["at 5ms set l_%s.amps %s" % (u, si(load, "A", 4)), "set s_%s.volts %s" % (u, si(short, "V", 4)),
                         "expect volts %s %s..%s from 12ms to 14ms" % (vout, si(short - 0.05 * load - drop * load / at * (1 + NEAR if typical else 1.01), "V", 5),
                                                                       si(short - 0.05 * load - drop * load / at * (1 - NEAR), "V", 5))]
            if t["enable"] and t["rest"]:
                a, b = near(t["rest_line"], t["rest"])
                # One that takes the most of its table takes the leaks of its pins besides, a thousandth at most.
                b = max(b, 1.001 * t["rest"])
                last += ["at 15ms set l_%s.amps 0A" % u, "at 15ms set e_%s.volts 0V" % u, "at 15ms set s_%s.volts %s" % (u, si(up, "V", 4)),
                         "expect current s_%s %s..%s from 35ms" % (u, si(a, "A", 4), si(b + (1e-8 if t["set_by"] else 0.0), "A", 4))]
    wet = "use capacitor/vzh\n" if any(part.told["wet"] for _, group in names for part in group[:3]) else ""
    text = "// At rest, at full load and back to what the maker allows at both.\nuse passive\n" + wet + "use world/bench-supply\nuse world/bench-load\nuse %s\n\n" % names[0][1][0].path
    text += "device Test {\n    net GND ground\n" + "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    places = "".join("place w_%s near %s.%s; " % (u, u, pin) for u, pin in beside)
    text += "    }\n    board { %stest-points none }\n}\n\n" % places
    text += "scenario loaded for 30ms {\n" + "".join("    %s\n" % line for line in sets + first) + "}\n"
    if last:
        text += "\n// Too little at the input: the output follows it, less the dropout. Then off.\n"
        keep = [line for line in sets if not any(line.split(" ")[1] == other.split(" ")[1] for other in last if other.startswith("set "))]
        text += "scenario dropout-and-off for 40ms {\n" + "".join("    %s\n" % line for line in keep + last) + "}\n"
    name, group = names[0]
    files = {"main.nhl": text, "wrong/too-much-current.nhl": too_much(name, group)}
    if group[0].told["absolute"]:
        files["wrong/too-high.nhl"] = too_high(name, group)
    return files


def device_of(name, group, vin, scenario, load, code, why):
    part, t = group[0], group[0].told
    enable = "    u.%s -- MAIN\n" % t["enable"] if t["enable"] else ""
    return """// %s
// %s
use passive
%suse %s
use world/bench-supply
use world/bench-load

device Wrong {
    net MAIN %s
    net OUT %s
    net GND ground
    u: %s
    u.%s -- MAIN
%s%s    u.%s -- OUT
%s%s%s    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
%s    }
    board { %stest-points none }
}
%s""" % (code, why, "use capacitor/vzh\n" if t["wet"] else "", part.path, vin, si(t["volts"], "V", 5), call(name, group, part), t["vin"], enable, "".join("    u.%s -- GND\n" % g for g in t["grounds"]),
         t["vout"], "    OUT -- a: Res(%s) -- u.FB -- b: Res(%s) -- GND\n" % (si(t["set_by"], "ohm"), si(FOOT, "ohm")) + "".join("    u.%s -- GND\n" % one for one in t["others"]) if t["set_by"] else "", "" if load else "    OUT -- r: Res(10k) -- GND\n", "    OUT -- w: Vzh(100uF) -- GND\n" if t["wet"] else "",
         "        load: BenchLoad\n        load.P -- OUT\n        load.N -- GND\n" if load else "", "place w near u.%s; " % t["vout"] if t["wet"] else "", scenario)


def too_high(name, group):
    volts = 1.1 * number(group[0].told["absolute"])
    t, farads = group[0].told, group[0].product.value("input_capacitor", ("typical", "least")) or 0
    bears, up = group[0].product.limit("absolute", t["vout"])[1], max(t["volts"] + 1, t["least"])
    bears = bears and number(bears)
    if (not bears or 2.2 * bears > 50) and group[0].product.limit("over-supply", t["vout"], top=True)[1]:
        bears = up + number(group[0].product.limit("over-supply", t["vout"], top=True)[1])
    if farads > 2.2e-6 and 2 * volts > 50 and bears:
        # The capacitor at its input would have to bear twice as much, and there is none so large: its output is held too high instead.
        text = device_of(name, group, si(up, "V", 4), "", False, "C004" if t["set_by"] else "C004 C024", "Something holds its output a tenth above what that bears.")
        text = re.sub("net OUT [^\\n]*", "net OUT " + si(1.1 * bears, "V", 4), text)
        return text.replace("main.N -- GND\n", "main.N -- GND\n        other: BenchSupply\n        other.P -- OUT\n        other.N -- GND\n")
    return device_of(name, group, si(volts, "V", 4), "", False, "C004", "A tenth more than its input bears.")


def too_much(name, group):
    t = group[0].told
    up = min(max(t["volts"] + 1, t["least"]), t["top"])
    scenario = "\nscenario carries for 1200ms {\n    set main.volts %s\n    at 5ms set load.amps %s\n}\n" % (si(up, "V", 4), si(1.1 * t["amps"], "A", 4))
    return device_of(name, group, si(up, "V", 4), scenario, True, 'S003 "average current"', "A tenth more than its rating, for as long as it takes to get hot.")
