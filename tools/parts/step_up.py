"""Step-up converters whose loop lies inside, with both switches in the part or with a diode on the board."""

import math
from case import case_name
from linear_regulator import in_shares, level_words, levels
from package import Part, call, derived_watts, lockout, words, assumed_theta
from sheet import Missing, Product, number, plain, si

GROUP = "power"
TITLE = "Step-up converter"
# The names that model/step-down/names.h knows.
NAMES = {"vin": ("VIN", "IN", "VCC", "PVIN", "VBAT"), "sw": ("SW", "LX", "VSW"), "vout": ("VOUT", "OUT", "VO"), "fb": ("FB", "VFB", "FEEDBACK"),
         "en": ("EN", "CE", "RUN", "SHDN", "EN_UVLO", "ON_OFF"), "pg": ("PG", "PGOOD"), "comp": ("COMP", "VC", "ITH"),
         "mode": ("MODE", "PS", "PS_SYNC", "SYNC", "MODE_SYNC", "PFM_PWM", "SKIP"), "l1": ("L1", "LX1", "SW1"), "l2": ("L2", "LX2", "SW2"),
         "ss": ("SS",), "rt": ("FREQ", "FSW", "FREQ_SYNC", "RT"), "bound": ("ILIM", "ILIMIT"), "boot": ("BOOT", "BST", "CB"), "inner": ("VCC",)}
# An enable by another name, high for on in all of them.
ENABLES = ("EN_UV", "UVLO", "ON_nOFF", "nSHDN", "SHDN_N", "CTRL")
# What the maker's example is taken for where the table does not say, the usual ones first.
AIMS = (5.0, 3.3, 12.0, 24.0)


def named(pins):
    found = {what: next((name for name, _, _ in pins if name in names), None) for what, names in NAMES.items()}
    if found["vin"] == "VCC":
        # Beside an input of its own that is an inner supply.
        found["vin"] = next((name for name, _, _ in pins if name in NAMES["vin"] and name != "VCC"), "VCC")
    return found


def steady(p):
    """The frequency, if no resistor sets it."""
    line = (p.lines("frequency") or [None])[0]
    if not line and p.value("ripple_current"):
        aim = outputs(p, AIMS, 0)[0]
        return aim / 4 / (p.need("inductor", ("typical", "least", "most")) * p.value("ripple_current"))
    if not line:
        raise Missing("frequency")
    if line.condition.get("rt", "-") not in ("-", "open"):
        raise Missing("a model for a frequency that a resistor sets")
    return number(line.typical or line.most or line.least)


def times(p, has):
    """Where a resistor sets the frequency: what the period is without it, and how much it grows with each ohm, from two lines of the table."""
    lines = [line for line in p.lines("frequency") if line.condition.get("rt", "-") not in ("-", "open") and line.typical]
    if len(lines) < 2 or not has["rt"]:
        raise Missing("frequency, a second line with another rt, and a pin for that resistor")
    # The one in the middle of what such converters do goes with the coil of the maker's example.
    lines = sorted(((number(line.condition["rt"]), 1 / number(line.typical)) for line in lines), key=lambda one: abs(math.log(one[1] * 6e5)))
    (r1, t1), (r2, t2) = lines[0], max(lines[1:], key=lambda one: abs(math.log(one[0] / lines[0][0])))
    slope = (t2 - t1) / (r2 - r1)
    ends = (p.lines("frequency_range") or [None])[0]
    if not ends or not ends.least or not ends.most:
        raise Missing("frequency_range")
    return dict(ohms=r1, hertz=1 / t1, slope=slope, delay=t1 - slope * r1, least=number(ends.least), most=number(ends.most), to_sw=has["rt"] == "FSW", other=(r2, 1 / t2))


def around(part, pins, has, strong, moves, volts, most, clock, henries, skips):
    """The network at COMP and the resistors and capacitors of the other pins, for model/step-up-comp."""
    p = part.product
    gnd, low, none = ground(pins), 0.04 * most if skips else 0.0, 1.0
    ohms = 10e3 / strong
    values = [("comp_gain number", "10000"), ("comp_ohms resistance", si(ohms, "ohm")), ("comp_hurry voltage", si(0.1 * volts, "V")), ("comp_low voltage", si(none + low / moves, "V", 5)),
              ("comp_none voltage", si(none, "V")), ("comp_amps number", plain(moves, 4))]
    part.estimate("Its amplifier gives %s for a volt and its switch %s for a volt at %s, as the document has them. Estimates: that the first amplifies 10000 times without a network, that it gives no more from a tenth of its voltage missing on, "
                  "that no current is asked for with 1 V at %s%s." % (words(si(strong, "A")), words(si(moves, "A")), has["comp"], has["comp"], ", and that it stays so high that a pulse has a twenty-fifth of the limit" if skips else ""))
    part.notes.append("The network at %s decides how quickly it answers and whether it holds still: the model takes the one that is on the board. %s" % (
        has["comp"], "The ramp that its document adds to the current is in it." if p.lines("ramp_set") else "Left out: the ramp that its document adds to the current."))
    if p.lines("ramp_set"):
        # The model has it with the resistor of its own frequency, the document with one that it chose.
        ramp = p.lines("ramp_set")[0]
        share = number(ramp.condition["rt"]) / clock["ohms"] if clock else 1
        values += [("ramp_set number", plain(number(ramp.typical) * share, 5)), ("ramp_fixed number", plain(p.value("ramp_fixed"), 5))]
    part.model.append("supply amplifier %s %s volts 0V ohms %s" % (has["comp"], gnd, si(ohms, "ohm")))
    if clock:
        values += [("set_ohms resistance", si(clock["ohms"], "ohm", 4)), ("set_delay time", si(clock["delay"], "s", 4)), ("set_slope number", plain(clock["slope"], 4)), ("set_to_sw number", "1" if clock["to_sw"] else "0"),
                   ("slowest frequency", si(clock["least"], "Hz")), ("fastest frequency", si(clock["most"], "Hz"))]
        part.model.append("supply timer %s %s volts %s ohms 1Gohm" % (has["rt"], gnd, "0V" if clock["to_sw"] else "0.5V"))
        part.notes.append("A resistor from %s to %s sets the frequency: %s with %s, %s with %s, and by the line through these two periods with others. It is measured once, when the part is switched on; the voltage at %s then is not that of the chip." % (
            has["rt"], has["sw"] if clock["to_sw"] else "ground", words(si(clock["hertz"], "Hz", 4)), words(si(clock["ohms"], "ohm", 4)), words(si(clock["other"][1], "Hz", 4)), words(si(clock["other"][0], "ohm", 4)), has["rt"]))
        if clock["to_sw"]:
            part.notes.append("Left out: that the period also grows a little with output over input; the numbers are those for the two voltages of the table.")
    bound = number(p.lines("switch_limit")[0].condition["rset"]) if p.text("limit_by_resistor") == "yes" else None
    if bound:
        values.append(("bound_ohms resistance", si(bound, "ohm", 4)))
        part.model.append("supply bound %s %s volts 0.5V ohms %s" % (has["bound"], gnd, si(bound, "ohm", 4)))
        part.notes.append("A resistor from %s to ground sets its limit: %s with %s, and with others as its inverse goes, up to twice that. It is measured once, when the part is switched on; the voltage at %s then is not that of the chip." % (
            has["bound"], words(si(most, "A")), words(si(bound, "ohm", 4)), has["bound"]))
    current, full = p.value("softstart_current"), None
    if has["ss"] and not current:
        raise Missing("softstart_current")
    if has["ss"]:
        full = p.value("softstart_clamp")
        values += [("slow current", si(current, "A")), ("slow_volts voltage", si(full or volts, "V", 5)), ("slow_clamps number", "1" if full else "0")]
        part.model += ["load slow %s %s amps 0A volts_min 1V" % (has["vin"], has["ss"]), "resistor slow_drain %s %s ohms 5kohm" % (has["ss"], gnd)]
        part.notes.append("The capacitor at %s sets its soft start: %s." % (has["ss"], "its voltage is the highest that %s may have, until it is %s" % (has["comp"], words(si(full, "V"))) if full else "until its voltage is that of the reference, it is the reference"))
    inner = next((kind for name, kind, _ in pins if name == has["inner"]), None) == "power-out"
    if inner:
        own = p.value("inner_voltage")
        if not own:
            raise Missing("inner_voltage")
        # Its example has no load there but the gates, which are counted at the input.
        part.model.append("ldo inner %s %s %s %s volts %s dropout_ohms 20ohm limit 40mA iq 0A en_volts 1V out_ohms 1ohm" % (has["vin"], has["inner"], gnd, has["vin"], si(own, "V")))
        part.estimate("How much its inner supply at %s gives, 40 mA, and that it lacks 20 mV for each mA, are estimates." % has["inner"])
        part.needs.append("need decoupling %s %s within 4mm" % (has["inner"], si(p.value("inner_capacitor", default=1e-6), "F")))
    if has["boot"]:
        part.needs.append("need decoupling %s to %s %s within 5mm" % (has["boot"], has["sw"], si(p.value("boot_capacitor") or 100e-9, "F")))
        part.model.append("resistor boot %s %s ohms 1Mohm" % (has["boot"], has["sw"]))
    return values, bound, current and dict(amps=current, volts=full or volts)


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
    example = p.value("network_volts")
    aim = next((one for one in ([example] if example else usual) if max(low, lowest) <= one <= high), None)
    if not aim:
        raise Missing("a bench for outputs of %s to %s" % (words(si(low, "V")), words(si(high, "V"))))
    return aim, volts, False


def behind(part, has, farads, aim):
    """The capacitor beside the output: the largest that is made in one piece, up to what the maker's example has in all."""
    size = next((one for one in ((22e-6, 10e-6) if aim <= 12 else (10e-6,)) if one <= farads), farads)
    part.needs.append("need decoupling %s %s within 5mm" % (has["vout"], si(size, "F")))
    part.notes.append("The maker's example has %s at its output and a coil of %s." % (words(si(farads, "F")), words(si(part.product.value("inductor", ("typical", "least", "most")), "H"))))


def place(part, pins, has, coil, fixed, outside=False):
    """The lines of all pins. `coil` are those at the coil."""
    p = part.product
    low_in, top_in, page = p.limit("operating", has["vin"])
    if not low_in or not top_in:
        raise Missing("limits operating " + has["vin"])
    high, low = levels(p, has["en"], number(top_in))
    if p.text("enable_active", default="high") != "high":
        raise Missing("a model for an enable pin that switches on when it is low")
    pulled = p.value("enable_ohms") or p.text("enable_open")
    set_by = [has["comp"], has["rt"], has["ss"], has["bound"]] if outside else []
    chosen = p.text("light_load") == "pin"
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if outside and name == has["boot"]:
            text = "supply %s %s required" % (has["sw"], text)
        elif outside and name == has["inner"] and kind == "power-out":
            own = p.value("inner_voltage") or 5.0
            bears = part.product.limit("absolute", name)[1]
            text = "operating %s..%s %s" % (si(0.9 * min(own, number(low_in)), "V", 4), si(min(1.1 * own, number(bears) if bears else 1.1 * own), "V", 4), text)
            part.limits.append(("operating", name, "", "", "-"))
        elif outside and name == has["mode"] and chosen:
            if not p.value("mode_high") or not p.value("mode_low"):
                raise Missing("mode_high and mode_low, the levels of " + name)
            text = "vih %s vil %s %s optional" % (si(p.value("mode_high"), "V"), si(p.value("mode_low"), "V"), text)
            part.notes.append("Left out: that %s at ground makes it switch in every period; the model leaves pulses out with little load, as with an open %s." % (name, name))
        elif "over-supply" in text:
            text = "supply %s %s" % (has["vin"], text)
        if outside and (name == has["boot"] or name == has["inner"] and kind == "power-out" or name == has["mode"] and chosen):
            pass
        elif name == has["vin"]:
            text = "operating %s..%s %s" % (low_in, top_in, text)
            part.limits.append(("operating", name, low_in, top_in, page))
        elif name in (has["en"], has["mode"]):
            text = "%s %s" % (level_words(p, has["en"], has["vin"]), text.replace("supply %s " % has["vin"], "") if in_shares(p) else text) + ("" if pulled and name == has["en"] else " required")
            if name == has["mode"]:
                part.notes.append("Left out: what %s changes; the levels named for it are those of %s." % (name, has["en"]))
        elif name in coil + (has["fb"], has["vout"]) or name in set_by and name:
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
    assumed_theta(part)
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
    if quiet is None and own is None and p.value("switching_current"):
        quiet = p.value("switching_current")
        part.notes.append("Its document has only what it takes while it switches without a load, %s; here it takes that whenever it is on." % words(si(quiet, "A")))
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
    pins, called = p.called(p.pins(), EN=ENABLES, SW=("L",))
    has = named(pins)
    diode = p.text("rectifier") == "diode"
    for what in ("vin", "sw", "en") + (() if diode else ("vout",)):
        if not has[what]:
            raise Missing("a model for a converter without a pin %s, or with another name for it" % what.upper())
    outside = bool(has["comp"]) or p.text("compensation") == "outside"
    strong, moves = p.value("amplifier_gm"), p.value("power_gm")
    if outside and (not has["comp"] or not strong or not moves):
        raise Missing("a pin COMP, amplifier_gm and power_gm, for a network at that pin")
    if p.text("limit_by_resistor") == "yes" and not (outside and has["bound"]):
        raise Missing("a model for a current limit that a resistor sets")
    through = not diode and p.text("disconnects") == "no"
    if not diode and "high_ohms" not in {r["item"] for r in p.of("values")}:
        raise Missing("high_ohms")
    clock = times(p, has) if outside and (p.lines("frequency") or [None])[0] and p.lines("frequency")[0].condition.get("rt", "-") not in ("-", "open") else None
    hertz, gnd = clock["hertz"] if clock else steady(p), ground(pins)
    low, high = p.need("low_ohms"), None if diode else p.need("high_ohms")
    most = p.need("switch_limit", ("typical", "least", "most"))
    least_in, top_in, _ = p.limit("operating", has["vin"])
    least_in = number(least_in) if least_in else 0.0
    aim, volts, fixed = outputs(p, (12.0, 24.0, 5.0) if diode else AIMS, 1.3 * least_in)
    if not fixed and not has["fb"]:
        raise Missing("a pin FB")
    henries, farads = typical_of(p, "inductor"), typical_of(p, "output_capacitor")
    part = Part(p, "regulator", "%s, step-up, %s in its switch%s, %s" % (p.number, words(si(most, "A")), ", " + words(si(fixed and aim, "V")) if fixed else "", case_name(p)))
    model = "model/step-up-comp" if outside else "model/step-up"
    part.uses = ["passive", model, "model/step-down", "model/boost"]
    part.notes += called
    least_in, top_in, on = place(part, pins, has, (has["sw"],), fixed, outside)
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
    rises = soft(part) if not (outside and has["ss"]) else 0.0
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
    if outside:
        part.estimate("What each edge costs is an estimate, 10 ns times output voltage and current%s." % ("" if diode else " and %s" % words(plain(charge * 1e9, 3) + "nC")))
    else:
        part.estimate("Estimates: how strongly it answers (one volt missing at %s asks for %s, which makes the loop cross at %s with the coil and the capacitor of the maker's "
                  "example), and what each edge costs (10 ns times output voltage and current%s)." % (
                      has["fb"] or has["vout"], words(si(gain, "A")), words(si(cross, "Hz", 2)), "" if diode else ", and %s" % words(plain(charge * 1e9, 3) + "nC")))
    skips = p.text("light_load") != "fixed"
    if not p.lines("frequency") and not clock:
        part.notes.append("It has no clock: it keeps the ripple of its coil at %s, whatever the voltages are. The model has the frequency with which that holds for an input of half the output and %s, where it is highest; with other inputs its ripple is smaller than that of the chip and its pulses are more." % (
            words(si(p.value("ripple_current"), "A")), words(si(henries, "H"))))
    if p.text("enable_dims") == "yes":
        part.notes.append("Left out: that pulses at its enable lower the voltage at FB, and that it stays on for a while after the last one. A level there switches it on and off at once.")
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
    if outside:
        drop = ("gain number", "lag time") + (("rise time",) if has["ss"] else ())
        # Valley or not, COMP asks for the peak, and the limit is that of the peak.
        values = [(name, si(most, "A") if name == "most current" else value) for name, value in values if name not in drop and name != "skips number"]
        more, bound, slow = around(part, pins, has, strong, moves, volts, most, clock, henries, skips)
        values += more
    if through:
        part.model.append("diode body %s %s is 1pA n 1" % (has["sw"], has["vout"]))
        part.estimate("The diode of its upper switch leads from the input to the output while it is off; that it has 0.7 V with 1 A is an estimate.")
    part.extra += ["param %s %s" % one for one in values]
    part.model.append("load self %s %s amps %s volts_min %s" % (has["vin"], gnd, si(off, "A"), si(min(1.0, 0.3 * least_in), "V")))
    part.needs.insert(0, "need decoupling %s %s within 5mm" % (has["vin"], si(p.value("input_capacitor", ("typical", "least", "most")) or 10e-6, "F")))
    starts, ends = lockout(part, least_in, begins)
    part.behavior = ['behavior "%s/%s" { symbol step_up_model; supply %s on %s off %s }' % (model, "diode.c" if diode else "boost.c", has["vin"], si(starts, "V"), si(ends, "V"))]
    part.told = dict(aim=aim, volts=volts, fixed=fixed, supply=supply, flow=flow, henries=henries, farads=farads, rises=rises, off=off, quiet=quiet + own, diode=diode, hertz=hertz, good=on, low=low, high=high or 0.0, four=False, through=through)
    if outside:
        # As the makers compute it: the resistor makes the loop cross at `cross`, and the zero lies at a fifth of that.
        resistor = 2 * math.pi * cross * farads * aim / volts * aim / supply / strong / moves
        network = (p.value("network_ohms") or resistor, p.value("network_farads") or 5 / (2 * math.pi * cross * resistor))
        part.told.update(comp=network, fills=1.1 * network[1] / (strong * 0.1 * volts), clock=clock, bound=bound, slow=slow, rises=4.7e-9 * slow["volts"] / slow["amps"] if slow else rises, free=has["mode"] if p.text("light_load") == "pin" else None)
    finish(part, has, pins)
    return part


def board(name, group, part, n):
    """The example of the maker around one converter: (lines of the device, lines of the harness)."""
    t = part.told
    has = t["has"]
    device = ["net V%s %s" % (n, si(t["supply"], "V", 4)), "net O%s %s" % (n, si(t["aim"], "V", 5)), "net X%s" % n, "net E%s" % n, "u%s: %s" % (n, call(name, group, part))]
    device += ["u%s.%s -- V%s" % (n, one, n) for one in [has["vin"]] + t["more"]] + ["u%s.%s -- E%s" % (n, has["en"], n)] + ["u%s.%s -- GND" % (n, one) for one in t["grounds"] + [has["mode"]] if one and one != t.get("free")]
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
    if t.get("comp"):
        device += ["net C%s" % n, "net CC%s" % n, "u%s.%s -- C%s" % (n, has["comp"], n)]
        harness += ["q_%s: BenchOhms(%s)" % (n, si(t["comp"][0], "ohm", 4)), "q_%s.A -- C%s" % (n, n), "q_%s.B -- CC%s" % (n, n), "z_%s: BenchFarads(%s)" % (n, si(t["comp"][1], "F")), "z_%s.A -- CC%s" % (n, n), "z_%s.B -- GND" % n]
        if t["clock"]:
            device += ["net R%s" % n, "u%s.%s -- R%s" % (n, has["rt"], n)]
            harness += ["r_%s: BenchOhms(%s)" % (n, si(t["clock"]["ohms"], "ohm", 5)), "r_%s.A -- R%s" % (n, n), "r_%s.B -- %s" % (n, "X" + n if t["clock"]["to_sw"] else "GND")]
        if t["bound"]:
            device += ["net I%s" % n, "u%s.%s -- I%s" % (n, has["bound"], n)]
            harness += ["i_%s: BenchOhms(%s)" % (n, si(t["bound"], "ohm", 5)), "i_%s.A -- I%s" % (n, n), "i_%s.B -- GND" % n]
        if t["slow"]:
            device.append("u%s.%s -- cs%s: Cap(4.7nF) -- GND" % (n, has["ss"], n))
        if has["boot"]:
            device += ["net B%s" % n, "u%s.%s -- B%s" % (n, has["boot"], n)]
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
            leads = t["diode"] or t.get("through")
            through = max(t["supply"] - (0.45 if t["diode"] else 0.7), 0) if leads else 0
            line = t["lines"][0]
            share = max([abs(number(end) / t["volts"] - 1) for end in (line.least, line.most) if end] + [0.02 if not (line.least or line.most) else 0.01]) + 0.012
            window = "%s..%s" % (si(t["aim"] * (1 - share), "V", 5), si(t["aim"] * (1 + share), "V", 5))
            steps += ["set s%s.volts 0V" % n, "at 0ms set s%s.volts %s over 1ms" % (n, si(t["supply"], "V", 4)), "set e%s.volts 0V" % n, "at 1.3ms set e%s.volts %s" % (n, si(on_volts(t), "V", 3)),
                      "expect volts O%s %s..%s from 1.1ms to 1.28ms" % (n, si(through * 0.95 - 0.02, "V", 4), si(t["supply"] if leads else 0.03, "V", 4))]
            now = 1.3 + 1.4e3 * t["rises"] + 2e3 * t["farads"] * t["aim"] / t["flow"] + 2 * unit + 1e3 * t.get("fills", 0)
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
            rest = through / (100e3 * t["aim"] / t["volts"]) if leads else 0
            if leads:
                steps += ["at %sms set a%s.amps 0A" % (ms(now - 0.1), n)]
            # When the load goes, the coil brings what it still carries into the capacitor, and the diode keeps it there.
            swing = 0.9 * t["flow"] * math.sqrt(t["henries"] / t["farads"])
            line = t["off_line"]
            high = max(1.02 * number(line.most) if line and line.most else 0, 1.3 * t["off"])
            if t.get("through"):
                # The capacitor still fills through that diode, ever more slowly: its current is what the voltage of its heat and the time make.
                high += 1.5 * 0.026 * t["farads"] / 0.3e-3
            steps += ["expect volts O%s %s..%s from %sms to %sms" % (n, si(through * 0.9 - 0.05, "V", 4), si(max(t["supply"], through + 0.45 + swing) if leads else 0.05 * t["aim"], "V", 4), ms(now), ms(now + 0.4)),
                      "expect current s%s %s..%s from %sms to %sms" % (n, si(0.5 * t["off"] - (2e-6 if t["diode"] and t.get("comp") else 0), "A", 4), si(max(high + 1.2 * rest, 0.8 * t["quiet"] if leads else 0), "A", 4), ms(now + 0.2), ms(now + 0.4))]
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
        # Where its upper switch leads through, such an input also has nothing before the output.
        known = "C004 C020" if t.get("through") and 1.1 * number(t["absolute"]) > t["aim"] + 0.5 else "C004"
        text = "// %s\n// A tenth more than its input bears.\n" % known + head(group[0].path) + "device Wrong {\n    net GND ground\n"
        files["wrong/too-high.nhl"] = text + "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n"
    return files
