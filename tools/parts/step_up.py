"""Step-up converters whose loop lies inside, with both switches in the part or with a diode on the board."""

import math
from case import case_name
from linear_regulator import in_shares, level_words, levels
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si

GROUP = "power"
TITLE = "Step-up converter"
# The names that model/step-down/names.h knows.
NAMES = {"vin": ("VIN", "IN", "VCC", "PVIN", "VBAT"), "sw": ("SW", "LX", "VSW"), "vout": ("VOUT", "OUT", "VO"), "fb": ("FB", "VFB", "FEEDBACK"),
         "en": ("EN", "CE", "RUN", "SHDN", "EN_UVLO", "ON_OFF"), "pg": ("PG", "PGOOD"), "comp": ("COMP", "VC", "ITH"),
         "mode": ("MODE", "PS", "PS_SYNC", "SYNC", "MODE_SYNC", "PFM_PWM", "SKIP"), "l1": ("L1", "LX1", "SW1"), "l2": ("L2", "LX2", "SW2")}
# What the maker's example is taken for where the table does not say, the usual ones first.
AIMS = (5.0, 3.3, 12.0, 24.0)


def named(pins):
    return {what: next((name for name, _, _ in pins if name in names), None) for what, names in NAMES.items()}


def steady(p):
    """The frequency, if no resistor sets it."""
    line = (p.lines("frequency") or [None])[0]
    if not line:
        raise Missing("frequency")
    if line.condition.get("rt", "-") not in ("-", "open"):
        raise Missing("a model for a frequency that a resistor sets")
    return number(line.typical or line.most or line.least)


def typical_of(p, item):
    found = p.value(item, ("typical", "least", "most"))
    if not found:
        raise Missing(item + ", the maker's example")
    return found


def outputs(p, usual, lowest):
    """What the example makes: the fixed voltage, or the first usual one within the range that can be set."""
    fixed = p.value("output_voltage")
    if fixed:
        return fixed, fixed, True
    volts = p.value("feedback_voltage")
    if not volts:
        raise Missing("feedback_voltage")
    line = (p.lines("output_range") or [None])[0]
    if not line or not line.most:
        raise Missing("output_range")
    low, high = number(line.least) if line.least else 0.0, number(line.most)
    aim = next((one for one in usual if max(low, lowest) <= one <= high), None)
    if not aim:
        raise Missing("a bench for outputs of %s to %s" % (words(si(low, "V")), words(si(high, "V"))))
    return aim, volts, False


def behind(part, has, farads, aim):
    """The capacitor beside the output: the largest that is made in one piece, up to what the maker's example has in all."""
    size = next((one for one in ((22e-6, 10e-6) if aim <= 12 else (10e-6,)) if one <= farads), farads)
    part.needs.append("need decoupling %s %s within 5mm" % (has["vout"], si(size, "F")))
    part.notes.append("The maker's example has %s at its output and a coil of %s." % (words(si(farads, "F")), words(si(part.product.value("inductor", ("typical", "least", "most")), "H"))))


def lockout(part, least, start):
    p = part.product
    begins, ends = p.value("lockout_rise"), p.value("lockout_fall")
    if begins and not ends:
        ends = begins - (p.value("lockout_hysteresis") or 0.05 * begins)
    if not begins:
        begins, ends = 0.95 * (start or least), 0.88 * least
        part.estimate("At which input it starts is an estimate, a twentieth below the lowest.")
    return begins, min(ends, 0.98 * begins)


def place(part, pins, has, coil, fixed):
    """The lines of all pins. `coil` are those at the coil."""
    p = part.product
    low_in, top_in, page = p.limit("operating", has["vin"])
    if not low_in or not top_in:
        raise Missing("limits operating " + has["vin"])
    high, low = levels(p, has["en"], number(top_in))
    if p.text("enable_active", default="high") != "high":
        raise Missing("a model for an enable pin that switches on when it is low")
    pulled = p.value("enable_ohms") or p.text("enable_open")
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if "over-supply" in text:
            text = "supply %s %s" % (has["vin"], text)
        if name == has["vin"]:
            text = "operating %s..%s %s" % (low_in, top_in, text)
            part.limits.append(("operating", name, low_in, top_in, page))
        elif name in (has["en"], has["mode"]):
            text = "%s %s" % (level_words(p, has["en"], has["vin"]), text.replace("supply %s " % has["vin"], "") if in_shares(p) else text) + ("" if pulled and name == has["en"] else " required")
            if name == has["mode"]:
                part.notes.append("Left out: what %s changes; the levels named for it are those of %s." % (name, has["en"]))
        elif name in coil + (has["fb"], has["vout"]):
            text += " required"
        elif name == has["pg"]:
            text += " optional"
        elif kind == "power-in":
            text += " required"
            part.notes.append("What %s takes is counted at %s." % (name, has["vin"]))
        elif kind == "input":
            raise Missing("a model for the pin " + p.raw[name])
        elif kind not in ("ground", "no-connect"):
            text += " optional"
            part.notes.append("Left out: what happens at %s." % name)
        part.pin(name, kind, pads, text)
    if pulled:
        ohms = si(p.value("enable_ohms") or 1e6, "ohm")
        gnd = ground(pins)
        if p.text("enable_open") == "on":
            part.model.append("supply en_high %s %s volts %s ohms %s" % (has["en"], gnd, si(1.5 * high, "V"), ohms))
            part.estimate("What an open %s rises to is an estimate." % has["en"])
        else:
            part.model.append("resistor en_pull %s %s ohms %s" % (has["en"], gnd, ohms))
    return number(low_in), number(top_in), high


def ground(pins):
    return next((name for name, kind, _ in pins if kind == "ground" and name != "EP"), "EP")


def finish(part, has, pins):
    """Limits, heat and drawing, which are the same for all converters."""
    if part.product.value("shutdown_temperature"):
        part.notes.append("Left out: that it switches off at %s C." % plain(part.product.value("shutdown_temperature")))
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja")
    part.to_board("theta_jc_bottom", "theta_jb")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    part.told.update(has=has, entry=part.product.value("input_capacitor", ("typical", "least", "most")) or 10e-6, grounds=[name for name, kind, _ in pins if kind == "ground"], more=[name for name, kind, _ in pins if kind == "power-in" and name != has["vin"]],
                     bears=part.product.limit("absolute", has["en"])[1], absolute=part.product.limit("absolute", has["vin"])[1],
                     lines=part.product.lines("feedback_voltage") or part.product.lines("output_voltage"), off_line=(part.product.lines("shutdown_current") or [None])[0])


def supplies(part, has):
    p = part.product
    quiet = p.value("quiescent_current")
    own = p.value("output_current_own")
    if quiet is None and own is None:
        raise Missing("quiescent_current")
    off = p.value("shutdown_current")
    if off is None:
        off = (quiet or own) / 10
        part.estimate("What it takes while it is off is an estimate, a tenth of what it takes at rest.")
    return quiet or 0.0, own or 0.0, off


def soft(part):
    rises = part.product.value("softstart_time")
    if not rises:
        part.estimate("How long its soft start takes is an estimate, 1 ms.")
    return rises or 1e-3


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    has = named(pins)
    diode = p.text("rectifier") == "diode"
    for what in ("vin", "sw", "en") + (() if diode else ("vout",)):
        if not has[what]:
            raise Missing("a model for a converter without a pin %s, or with another name for it" % what.upper())
    if has["comp"] or p.text("compensation") == "outside":
        raise Missing("a model for a network at its COMP pin")
    if p.text("limit_by_resistor") == "yes":
        raise Missing("a model for a current limit that a resistor sets")
    if not diode and p.text("disconnects") == "no":
        raise Missing("a model for a switch to the output that lets the input through while it is off")
    if not diode and "high_ohms" not in {r["item"] for r in p.of("values")}:
        raise Missing("high_ohms")
    hertz, gnd = steady(p), ground(pins)
    low, high = p.need("low_ohms"), None if diode else p.need("high_ohms")
    most = p.need("switch_limit", ("typical", "least", "most"))
    least_in, top_in, _ = p.limit("operating", has["vin"])
    least_in = number(least_in) if least_in else 0.0
    aim, volts, fixed = outputs(p, (12.0, 24.0, 5.0) if diode else AIMS, 1.3 * least_in)
    if not fixed and not has["fb"]:
        raise Missing("a pin FB")
    henries, farads = typical_of(p, "inductor"), typical_of(p, "output_capacitor")
    part = Part(p, "regulator", "%s, step-up, %s in its switch%s, %s" % (p.number, words(si(most, "A")), ", " + words(si(fixed and aim, "V")) if fixed else "", case_name(p)))
    part.uses = ["passive", "model/step-up", "model/step-down", "model/boost"]
    least_in, top_in, on = place(part, pins, has, (has["sw"],), fixed)
    begins = p.value("start_voltage", ("most", "typical", "least"))
    supply = max(1.15 * least_in, 1.1 * (begins or 0), min(0.95 * top_in, (0.42 if diode else 0.72) * aim))
    if supply > 0.95 * top_in or supply > 0.85 * aim:
        raise Missing("a bench for %s from %s at the least" % (words(si(aim, "V")), words(si(supply, "V"))))
    ripple = supply * (1 - supply / aim) / (henries * hertz)
    valley = p.text("limit_kind") == "valley"
    mean = most + ripple / 2 if valley else most - ripple / 2
    if mean < 0.2 * most:
        raise Missing("an inductor that fits its frequency")
    # Four tenths of a period's current goes to the output at the least; the zero in the right half plane bounds what the loop may.
    flow = 0.7 * mean * supply / aim
    zero = aim / flow * (supply / aim) ** 2 / (2 * math.pi * henries)
    cross = min(hertz / 40, zero / 6)
    gain, lag = 2 * math.pi * farads * cross * aim / volts * aim / supply, 10 / (2 * math.pi * cross)
    quiet, own, off = supplies(part, has)
    rises = soft(part)
    stop = p.value("overvoltage_rise")
    back = p.value("overvoltage_hysteresis") or 0.03 * (stop or 0)
    if not stop:
        top = p.limit("absolute", has["sw"])[1]
        # Nothing looks at the output: what the switch bears is no limit of the control.
        stop, back = 100.0 * (number(top) if top else aim), 0.1
        part.notes.append("Its document names no voltage at which it stops, so an open %s lets the output rise without end." % (has["fb"] or has["vout"]))
    shortest, least_off, widest = (p.value(item, ("typical", end)) for item, end in (("on_time_least", "most"), ("off_time_least", "most"), ("duty_most", "least")))
    if not least_off:
        least_off = (1 - widest) / hertz if widest else 0.1 / hertz
    charge = 1e-9 * most
    part.estimate("Estimates: how strongly it answers (one volt missing at %s asks for %s, which makes the loop cross at %s with the coil and the capacitor of the maker's "
                  "example), and what each edge costs (10 ns times output voltage and current%s)." % (
                      has["fb"] or has["vout"], words(si(gain, "A")), words(si(cross, "Hz", 2)), "" if diode else ", and %s" % words(plain(charge * 1e9, 3) + "nC")))
    skips = p.text("light_load") != "fixed"
    shared = [("feedback voltage", si(volts, "V", 5)), ("hertz frequency", si(hertz, "Hz", 4)), ("gain number", plain(gain, 3)), ("lag time", si(lag, "s")), ("coil inductance", si(henries, "H")),
              ("rise time", si(rises, "s")), ("stop voltage", si(stop + (0.4 if diode else 0), "V", 5)), ("quiet current", si(quiet, "A")), ("rest_amps current", si(off, "A")), ("edge time", "10ns")]
    if diode:
        values = shared + [("most current", si(most, "A")), ("least current", si(0.04 * most, "A")), ("widest number", plain(min(widest or 0.9, 1 - least_off * hertz), 3))]
        part.needs.append("need diode %s" % has["sw"])
        part.estimate("The smallest pulse is an estimate, a twenty-fifth of its limit.")
        part.notes.append("It has no pin that measures the output, so every pulse is computed, which takes longer than an average.")
        part.model += ["bridge stage NOTHING HALF %s hertz %s ron_high 1Mohm ron_low %s vf 3V on 0" % (gnd, si(hertz, "Hz", 4), si(max(low - 0.005, 0.001), "ohm")), "supply apart HALF PART volts 0V ohms 1mohm",
                       "capacitor nothing NOTHING %s farads 10pF esr 1kohm" % gnd, "resistor sense %s PART ohms 5mohm" % has["sw"], "capacitor node %s %s farads 60pF esr 100ohm" % (has["sw"], gnd)]
    else:
        # Valley current is what the control compares, half a ripple below the mean.
        part.estimate("How much it lets through to an output below its input is an estimate, a tenth of its limit and a seventh more for each volt there.")
        values = shared + [("most current", si(most if valley else most - ripple, "A")), ("shortest time", si(shortest or 100e-9, "s")), ("least_off time", si(least_off, "s")),
                           ("stop_back voltage", si(back, "V")), ("lowest voltage", si(max(least_in, aim * 0.4), "V")), ("skips number", "1" if skips else "0"), ("quiet_out current", si(own, "A")), ("charge number", plain(charge, 3))]
        part.model += ["bridge stage INNER HALF %s hertz %s ron_high %s ron_low %s vf 0.7V on 0" % (gnd, si(hertz, "Hz", 4), si(max(high - 0.002, 0.001), "ohm"), si(max(low - 0.001, 0.001), "ohm")),
                       "resistor sense %s HALF ohms 1mohm" % has["sw"], "resistor pass INNER %s ohms 1000Mohm" % has["vout"], "capacitor node %s %s farads 100pF esr 50ohm" % (has["sw"], gnd),
                       "load held %s %s amps 0A volts_min 0.5V" % (has["vout"], gnd)]
        behind(part, has, farads, aim)
    part.extra += ["param %s %s" % one for one in values]
    part.model.append("load self %s %s amps %s volts_min %s" % (has["vin"], gnd, si(off, "A"), si(min(1.0, 0.3 * least_in), "V")))
    part.needs.insert(0, "need decoupling %s %s within 5mm" % (has["vin"], si(p.value("input_capacitor", ("typical", "least", "most")) or 10e-6, "F")))
    starts, ends = lockout(part, least_in, begins)
    part.behavior = ['behavior "model/step-up/%s" { symbol step_up_model; supply %s on %s off %s }' % ("diode.c" if diode else "boost.c", has["vin"], si(starts, "V"), si(ends, "V"))]
    part.told = dict(aim=aim, volts=volts, fixed=fixed, supply=supply, flow=flow, henries=henries, farads=farads, rises=rises, off=off, quiet=quiet + own, diode=diode, hertz=hertz, good=on, low=low, high=high or 0.0, four=False)
    finish(part, has, pins)
    return part


def board(name, group, part, n):
    """The example of the maker around one converter: (lines of the device, lines of the harness)."""
    t = part.told
    has = t["has"]
    device = ["net V%s %s" % (n, si(t["supply"], "V", 4)), "net O%s %s" % (n, si(t["aim"], "V", 5)), "net X%s" % n, "net E%s" % n, "u%s: %s" % (n, call(name, group, part))]
    device += ["u%s.%s -- V%s" % (n, one, n) for one in [has["vin"]] + t["more"]] + ["u%s.%s -- E%s" % (n, has["en"], n)] + ["u%s.%s -- GND" % (n, one) for one in t["grounds"] + [has["mode"]] if one]
    harness = ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "e%s: BenchSupply" % n, "e%s.P -- E%s" % (n, n), "e%s.N -- GND" % n, "l%s: BenchCoil(%s, ohms: 20mohm)" % (n, si(t["henries"], "H")),
               "c%s: BenchFarads(%s)" % (n, si(t["farads"], "F")), "c%s.A -- O%s" % (n, n), "c%s.B -- GND" % n, "a%s: BenchLoad" % n, "a%s.P -- O%s" % (n, n), "a%s.N -- GND" % n]
    if t["four"]:
        device += ["net Y%s" % n, "u%s.%s -- X%s" % (n, has["l1"], n), "u%s.%s -- Y%s" % (n, has["l2"], n)]
        harness += ["l%s.A -- X%s" % (n, n), "l%s.B -- Y%s" % (n, n)]
    else:
        device.append("u%s.%s -- X%s" % (n, has["sw"], n))
        harness += ["l%s.A -- V%s" % (n, n), "l%s.B -- X%s" % (n, n)]
    if has["vout"]:
        device.append("u%s.%s -- O%s" % (n, has["vout"], n))
    if t["fixed"] and has["fb"]:
        device.append("u%s.%s -- O%s" % (n, has["fb"], n))
    elif has["fb"]:
        device += ["net F%s" % n, "u%s.%s -- F%s" % (n, has["fb"], n)]
        harness += ["u_%s: BenchOhms(%s)" % (n, si(100e3 * (t["aim"] / t["volts"] - 1), "ohm", 5)), "u_%s.A -- O%s" % (n, n), "u_%s.B -- F%s" % (n, n), "d_%s: BenchOhms(100kohm)" % n, "d_%s.A -- F%s" % (n, n), "d_%s.B -- GND" % n]
    if t["diode"]:
        harness += ["k%s: BenchSchottky" % n, "k%s.A -- X%s" % (n, n), "k%s.K -- O%s" % (n, n)]
    return device, harness


def on_volts(t):
    """What switches it on and breaks nothing."""
    ends = [x for x in (number(t["bears"]) if t["bears"] else None, t["supply"], 5.0) if x]
    return min(max(1.3 * t["good"], min(ends) * 0.8), min(ends))


def head(path):
    return "use passive\nuse world/bench-supply\nuse world/bench-load\nuse world/bench-parts\nuse %s\n\n" % path


def bench(names):
    """Off, it lets nothing through; it comes up, carries a third and nine tenths of what the example can with little lost, and is switched off."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            a, b = board(name, group, part, n)
            device, harness = device + a, harness + b
            unit = min(1.0, max(0.3, 3e5 / t["hertz"]))
            ms = lambda v: plain(v, 7)
            through = max(t["supply"] - 0.45, 0) if t["diode"] else 0
            line = t["lines"][0]
            share = max([abs(number(end) / t["volts"] - 1) for end in (line.least, line.most) if end] + [0.02 if not (line.least or line.most) else 0.01]) + 0.012
            window = "%s..%s" % (si(t["aim"] * (1 - share), "V", 5), si(t["aim"] * (1 + share), "V", 5))
            steps += ["set s%s.volts 0V" % n, "at 0ms set s%s.volts %s over 1ms" % (n, si(t["supply"], "V", 4)), "set e%s.volts 0V" % n, "at 1.3ms set e%s.volts %s" % (n, si(on_volts(t), "V", 3)),
                      "expect volts O%s %s..%s from 1.1ms to 1.28ms" % (n, si(through * 0.95 - 0.02, "V", 4), si(t["supply"] if t["diode"] else 0.03, "V", 4))]
            now = 1.3 + 1.4e3 * t["rises"] + 2e3 * t["farads"] * t["aim"] / t["flow"] + 2 * unit
            steps.append("expect volts O%s %s..%s from %sms to %sms" % (n, si(t["aim"] * (1 - share), "V", 5), si(t["aim"] * (1 + share + 0.02), "V", 5), ms(now), ms(now + unit)))
            now += unit
            for part_of in (0.33, 0.9):
                flow = part_of * t["flow"]
                coil = flow * max(t["aim"] / t["supply"], 1.0)
                steps += ["at %sms set a%s.amps %s" % (ms(now), n, si(flow, "A", 3)), "expect volts O%s %s from %sms to %sms" % (n, window, ms(now + 2 * unit), ms(now + 3 * unit))]
                given, lost = t["aim"] * flow, (0.02 + min(t["low"], t["high"] or t["low"])) * coil * coil + (0.3 * flow if t["diode"] else 0)
                steps.append("expect current s%s %s..%s from %sms to %sms" % (n, si((given + 0.8 * lost) / t["supply"], "A", 4), si((1.1 * given + 3 * lost) / t["supply"] + 0.02, "A", 4), ms(now + 2 * unit), ms(now + 3 * unit)))
                now += 3 * unit
            steps += ["at %sms set e%s.volts 0V" % (ms(now), n)]
            now += 3e3 * t["farads"] * t["aim"] / (0.9 * t["flow"]) + 0.2
            rest = through / (100e3 * t["aim"] / t["volts"]) if t["diode"] else 0
            if t["diode"]:
                steps += ["at %sms set a%s.amps 0A" % (ms(now - 0.1), n)]
            line = t["off_line"]
            high = max(1.02 * number(line.most) if line and line.most else 0, 1.3 * t["off"])
            steps += ["expect volts O%s %s..%s from %sms to %sms" % (n, si(through * 0.9 - 0.05, "V", 4), si(t["supply"] if t["diode"] else 0.05 * t["aim"], "V", 4), ms(now), ms(now + 0.4)),
                      "expect current s%s %s..%s from %sms to %sms" % (n, si(0.5 * t["off"], "A", 4), si(max(high + 1.2 * rest, 0.8 * t["quiet"] if t["diode"] else 0), "A", 4), ms(now + 0.2), ms(now + 0.4))]
            last = max(last, now + 0.4)
    text = "// The example of the maker: it comes up, carries a third and nine tenths of what this example can, and is switched off.\n" + head(names[0][1][0].path) + "device Test {\n    net GND ground\n"
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario converts for %sms {\n" % plain(last, 7) + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    name, group = names[0]
    t = group[0].told
    # The capacitor at its input wants twice the voltage, and the registry has none above 50 V, large ones above 25.
    if t["absolute"] and 2.2 * number(t["absolute"]) <= (50 if t["entry"] <= 10e-6 else 25):
        kept, group[0].told = t, dict(t, supply=1.1 * number(t["absolute"]))
        device, harness = board(name, group, group[0], "1")
        group[0].told = kept
        text = "// C004\n// A tenth more than its input bears.\n" + head(group[0].path) + "device Wrong {\n    net GND ground\n"
        files["wrong/too-high.nhl"] = text + "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n"
    return files
