"""Load switches from one input to one output, with a fixed current limit, one that a resistor sets, or none."""

import high_side
import power_mux
from case import case_name
from linear_regulator import KNOWN, levels, near
from logic import reach
from package import Part, call, derived_watts, no_lockout, stocked, words
from sheet import Missing, Product, ends, number, plain, si, split

GROUP = "power"
TITLE = "Load switch"
NEAR = 0.08

# The names that model/limited/limited.c knows.
SETS, TELLS, SWITCHES = ("ILIM", "ISET", "ILM", "RSET", "SET"), ("FAULT", "NFAULT", "FLT", "NFLT", "OC"), ("EN", "NEN", "ENB", "ON")
# (least, most, page) of the resistor that sets the limit, where the document allows more than the ends of its table.
RANGES = {"TPS2552": (15e3, 232e3, 5), "TPS2553": (15e3, 232e3, 5)}


def within(text):
    """The supply of a line; of a range what is next to 5 V in it."""
    low, high = reach(text)
    return min(max(5.0, low), high)


def by_resistor(p, part, of, vin, enable):
    """What the resistor sets: lines of the table with their resistor, rising, and the pins."""
    pin = next((name for name in of["analog"] if name in SETS), None)
    if not pin or enable not in SWITCHES or vin != "IN":
        raise Missing("a model for a limit that a resistor sets, with these names of pins")
    lines = sorted((number(line.condition["rset"]), line) for line in p.lines("limit_set") if split(line.condition.get("rset", "-")) and line.typical)
    if not lines:
        raise Missing("limit_set with its rset")
    if len(lines) > 4:
        lines = [lines[round(i * (len(lines) - 1) / 3)] for i in range(4)]
    least, most, _ = next((found for start, found in RANGES.items() if p.number.startswith(start)), (lines[0][0], lines[-1][0], None))
    tied = next((number(line.typical) for line in p.lines("limit_set") if line.condition.get("rset", "-") == "-" and line.typical), 0.0)
    ends = [(number(line.least or line.typical) / number(line.typical), number(line.most or line.typical) / number(line.typical)) for _, line in lines]
    # Volts over ohms are amperes: the least and the most that any line promises.
    volts = [ohms * number(end) for ohms, line in lines for end in (line.least or line.typical, line.most or line.typical)]
    waits = p.value("status_delay") or 0.0
    for i in range(4):
        ohms, amps = (lines[i][0], number(lines[i][1].typical)) if i < len(lines) else (0.0, 0.0)
        part.extra += ["param ohms_%d resistance %s" % (i + 1, si(ohms, "ohm", 4)), "param amps_%d current %s" % (i + 1, si(amps, "A", 4))]
    part.extra += ["param least_ohms resistance %s" % si(least, "ohm", 4), "param most_ohms resistance %s" % si(most, "ohm", 4), "param tied current %s" % si(tied, "A"), "param tells time %s" % si(waits, "s"),
                   'stimulus share 1 %s..%s bench %s..%s "how this piece keeps the limit that the resistor asks for"' % ((plain(min(a for a, _ in ends), 3), plain(max(b for _, b in ends), 3)) * 2)]
    part.needs.append("need limit %s %s by %s %s..%s" % (vin, of["power-out"][0], pin, si(min(volts), "V", 4), si(max(volts), "V", 4)))
    if len(lines) > 1:
        part.estimate("Between two resistors of its table the limit follows a power of the resistance.")
    if p.value("reverse_threshold"):
        part.notes.append("Nothing flows back here, where it lets some through until its output is %s above its input." % words(si(p.value("reverse_threshold"), "V")))
    return dict(pin=pin, lines=lines, waits=waits, tells=next((name for name in of["open-drain"] if name in TELLS), None))


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    of = {kind: [name for name, k, _ in pins if k == kind] for kind in ("power-in", "power-out", "ground", "input", "analog", "open-drain", "passive")}
    # Some have a supply of their own for the gate, beside the input that they switch.
    bias = next((name for name in of["power-in"] if name in ("VBIAS", "BIAS")), None)
    of["power-in"] = [name for name in of["power-in"] if name != bias]
    if high_side.takes(pins):
        part = high_side.build(sheet, p)
        part.bench = high_side.bench
        return part
    if int(p.value("switches", default=1)) == 2 and len(of["power-in"]) == 2 and len(of["power-out"]) == 1:
        part = power_mux.build(sheet, p)
        part.bench = power_mux.bench
        return part
    if int(p.value("switches", default=1)) != 1 or len(of["power-in"]) != 1 or len(of["power-out"]) != 1 or not of["ground"] or len(of["input"]) > 1:
        raise Missing("a model for these pins: one input, one output, ground and at most one enable")
    if p.lines("limit_constant"):
        raise Missing("limit_set, for a current limit that a resistor sets")
    asked = bool(p.lines("limit_set"))
    vin, vout, gnd = of["power-in"][0], of["power-out"][0], of["ground"][0]
    enable = (of["input"] or [None])[0]
    # `True`: it is on while its enable pin is low.
    turned = bool(enable) and p.text("enable_active", default="high") == "low"
    if turned and not asked and enable not in KNOWN:
        raise Missing("a model for an enable pin with the name " + enable)
    if bias and (asked or enable not in KNOWN):
        raise Missing("a model for a switch with the supply %s and these other pins" % bias)
    # A gate that a model turns on: the circuit alone cannot judge the pin, or whether there is a voltage for the gate.
    driven = turned or bool(bias)
    amps = p.limit("amps")
    if not amps[1]:
        raise Missing("limits amps")
    table = [(within(line.condition["vin"]), line) for line in p.lines("on_ohms") if line.condition.get("vin", "-") != "-" and (line.typical or line.most)]
    if not table:
        raise Missing("on_ohms with its vin")
    # The simulated switch has one resistance: that at 5 V, or at the voltage of the table that is next to it.
    at, line = min(table, key=lambda one: abs(one[0] - 5))
    ohms = number(line.typical or line.most)
    part = Part(p, "other", "%s, %s, %s, %s, %s" % (p.number, words(ends_text(p, vin, bias)[1]), words(amps[1]), words(si(ohms, "ohm")), case_name(p)))
    part.uses = ["passive"]
    others = [(v, one) for v, one in table if one.typical and abs(number(one.typical) / ohms - 1) > NEAR]
    if others:
        part.notes.append("Left out: that it has %s instead of %s." % (" and ".join("%s at %s" % (words(one.typical), words(si(v, "V"))) for v, one in others), words(si(ohms, "ohm"))))
    iq = p.value("quiescent_current")
    if iq is None:
        raise Missing("quiescent_current")
    rest = min(p.value("shutdown_current") or 0.0, iq / 2) if enable else 0.0

    # The slope of its output: the table has it from a tenth to nine tenths, mostly.
    rises = p.lines("rise_time")
    bare = [one for one in rises if one.condition.get("ct", "-") in ("-", "0F")] or rises
    low, top, page = ends_text(p, vin, bias)
    highest = number(top) * 1.2
    ramp = None
    if bare:
        when = bare[0]
        supply = number(when.condition["vin"]) if when.condition.get("vin", "-") != "-" else at
        ramp = number(when.typical or when.most or when.least) / 0.8 * highest / supply
        if when.condition.get("ct", "-") not in ("-", "0F"):
            part.notes.append("The slope of its output is that with %s at its slope pin, whatever hangs there." % words(when.condition["ct"]))
    else:
        part.notes.append("The document has no slope of its output: here it comes at once.")
    if p.value("on_delay"):
        part.notes.append("Left out: that it waits %s before its output rises." % words(si(p.value("on_delay"), "s")))
    limit, foot = p.value("limit_current", ("typical", "least", "most")), p.value("short_current")
    sets = by_resistor(p, part, of, vin, enable) if asked else None
    if sets:
        limit = 1e-6
    if limit is None:
        limit = 20 * number(amps[1])
        part.notes.append("It has no current limit: here a short gets twenty times its rating, and S003 says so.")

    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if "over-supply" in text and name != enable and bias:
            text = "supply %s " % bias + text
        if name == vin:
            text = "operating %s..%s %s" % (low or "", top, text)
            part.limits.append(("operating", vin, low or "", top, page))
        elif name == bias:
            low_, top_, page_ = p.limit("operating", bias)
            if not low_ or not top_:
                raise Missing("limits operating " + bias)
            text = "draws %s operating %s..%s %s" % (si(p.value("quiescent_current", ("most", "typical")), "A"), low_, top_, text)
            part.limits.append(("operating", bias, low_, top_, page_))
        elif name == vout:
            text = "operating 0V..%s %s" % (top, text)
            part.limits.append(("operating", vout, "", "", "-"))
        elif name == enable:
            high, down = levels(p, enable)
            text = "vih %s vil %s %s" % (si(high, "V"), si(down, "V"), text) + ("" if p.value("enable_ohms") else " required")
        elif sets and name == sets["pin"]:
            text += " required"
        elif sets and name == sets["tells"]:
            line = (p.lines("status_low") or [None])[0]
            drive = number(line.typical or line.most) / number(line.condition["isink"]) if line and split(line.condition.get("isink", "-")) else 50.0
            if not line:
                part.estimate("The resistance of %s, 50 ohm, is an estimate." % name)
            _, most, page = p.limit("max", name)
            if most:
                part.limits.append(("max", name, "", most, page))
            text = "drive %s %s %s optional" % (si(drive, "ohm"), "max " + most if most else "", text)
        elif kind in ("analog", "open-drain", "passive"):
            text += " optional"
        part.pin(name, kind, pads, text.strip())
    found = p.lines("input_capacitor")
    if found and (found[0].typical or found[0].least):
        part.needs.append("need decoupling %s %s within 4mm" % (vin, part.capacitor(found[0].typical or found[0].least)))
    if enable:
        part.extra.append('param open-while-%s text "%s %s: %s"' % ("high" if turned else "low", vin, vout, enable))
    row_of = "ldo pass %s %s %s %s volts %s dropout_ohms %s limit %s%s iq %s" % (
        vin, vout, gnd, "RUN" if sets or bias else "GO" if driven else enable or vin, si(highest, "V"), part.atom("ron", si(ohms, "ohm")), part.atom("limit", si(limit, "A")),
        " short " + part.atom("short", si(foot, "A")) if foot and foot < limit else "", "0A" if sets or bias else part.atom("iq", si(iq - rest, "A", 4)))
    if sets:
        row_of += " en_volts 1V"
    elif enable:
        row_of += " en_volts " + (si(0.95 * number(p.limit("operating", bias)[0]), "V") if bias else "0.5V" if driven else si(sum(levels(p, enable)) / 2, "V"))
    part.model.append(row_of + " out_ohms 0.1mohm line 0" + (" soft_start " + si(ramp, "s") if ramp else ""))
    if p.text("reverse") != "blocked":
        part.model.append("diode back %s %s is 1e-9A rs %s" % (vout, vin, part.atom("back", si(ohms / 2, "ohm", 2))))
        part.estimate("The body diode of its transistor, from the output to the input, is an estimate.")
    if p.value("enable_ohms"):
        part.model.append("resistor en_pull %s %s ohms %s" % (enable, vin if (p.text("enable_open", default="off") == "on") != turned else gnd, si(p.value("enable_ohms"), "ohm", 4)))
    drain = p.value("discharge_ohms")
    if drain and (sets or enable in KNOWN):
        # A discharge pin of its own is joined with the output on the board, or left open.
        own = next((name for name in ("QOD",) if name in of["passive"] + of["analog"] + of["power-in"]), None)
        part.model.append("switch discharge %s %s ron %s roff 1Gohm" % (own or vout, gnd, si(drain, "ohm", 4)))
    elif drain:
        part.notes.append("Left out: that %s take the charge from its output while it is off." % words(si(drain, "ohm")))
    if sets:
        begins = p.value("lockout_rise") or 0.95 * number(low or "2V")
        part.extra += ["param on_level number %d" % (not turned), "param busy current %s" % si(iq - rest, "A", 4)]
        part.model += ["supply on RUN %s volts 0V ohms 1kohm" % gnd, "load probe %s %s amps 0A volts_min 0.5V" % (vin, sets["pin"])]
        part.behavior = ['behavior "model/limited/limited.c" { symbol limited_model; supply %s on %s off %s }' % (vin, si(begins, "V"), si(begins - (p.value("lockout_hysteresis") or 0.05 * begins), "V"))]
        part.uses.append("model/limited")
    elif driven:
        part.model.append("supply go GO %s volts 0V ohms 1kohm" % gnd)
    if sets:
        pass
    elif bias:
        begins = number(p.limit("operating", bias)[0])
        part.extra.append("param on_level number %d" % (not turned))
        # RUN has the lowest voltage of the bias, or what there is of it: a little below that the switch is open. The current of the part
        # is judged where its model has its supply, so that is the input.
        part.model += ["ldo own %s RUN %s GO volts %s dropout_ohms 100ohm limit 1mA iq %s en_volts 0.5V out_ohms 1ohm line 0" % (bias, gnd, si(begins, "V"), part.atom("iq", si(iq - rest, "A", 4))), "capacitor run RUN %s farads 1pF esr 1kohm" % gnd, "resistor empties RUN %s ohms 1Gohm" % gnd]
        if p.value("leakage"):
            part.model.append("load through %s %s amps %s volts_min 0.5V" % (vin, gnd, si(p.value("leakage"), "A")))
        part.behavior = ['behavior "model/ldo/low.c" { symbol ldo_low; supply %s on 0.5V off 0.4V }' % vin]
        part.uses.append("model/ldo")
        part.notes.append("Without %s it is open. Left out: that its input may not be above %s for good." % (bias, bias))
        part.estimate("The voltage at %s from which on it conducts, a twentieth below the lowest, is an estimate, and so is that it does nothing with less than 0.5 V at its input." % bias)
    elif turned or (drain and enable in KNOWN):
        part.behavior = ['behavior "model/ldo/%s" { symbol %s; supply %s on 0.9V off 0.8V }' % ((("low.c", "ldo_low") if turned else ("discharge.c", "ldo_discharge")) + (vin,))]
        part.uses.append("model/ldo")
    if rest:
        part.model.append("load self %s %s amps %s volts_min 0.8V" % (bias or vin, gnd, si(rest, "A")))
    idle = [name for name in of["analog"] + of["open-drain"] + of["passive"] if name != "QOD" and not (sets and name in (sets["pin"], sets["tells"]))]
    if not sets and not bias:
        no_lockout(part)
    if idle:
        part.notes.append("Left out: what happens at %s." % ", ".join(idle))
    if p.value("shutdown_temperature"):
        part.notes.append("Left out: that it switches off at %s C." % plain(p.value("shutdown_temperature")))
    part.rate_as_read("amps", "peak-amps", "theta-ja", "junction", "ambient", "esd-hbm")
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja")
    part.to_board("theta_jc_bottom", "theta_jb")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    part.told = dict(vin=vin, vout=vout, bias=bias, grounds=of["ground"], enable=enable, amps=number(amps[1]), at=at, line=line, ohms=ohms, iq=iq, rest=rest, top=number(top),
                     ramp=(ramp or 0.0) * at / highest, iq_line=p.lines("quiescent_current")[0], rest_line=(p.lines("shutdown_current") or [None])[0],
                     absolute=p.limit("absolute", vin)[1], limited=bool(p.lines("limit_current")), sets=sets, high=levels(p, enable)[0] if enable else 0.0, turned=turned,
                     theta=p.high("theta-ja"))
    return part


def ends_text(p, vin, bias=None):
    low, top, page = p.limit("operating", vin)
    if not top and bias:
        # It may be as high as the supply of the gate, whose own highest it has then.
        top = p.limit("operating", bias)[1]
    if not top:
        raise Missing("limits operating " + vin)
    return low, top, page


def bench(names):
    """It comes on with its slope, carries its current, and takes next to nothing while it is off."""
    device, harness, steps, last = [], [], [], 0.0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            # Without a slope a capacitor of a microfarad would get more than the peak that a small one bears.
            up, ramped = min(t["at"], t["top"]), t["ramp"] > 0
            device += ["net V%s %s" % (n, si(up, "V", 4)), "net O%s" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.%s -- V%s" % (n, t["vin"], n), "u%s.%s -- O%s" % (n, t["vout"], n),
                       "O%s -- c%s: Cap(%s, volts: 50V) -- GND" % (n, n, "1nF" if t["bias"] and not ramped else "1uF")] + ["u%s.%s -- GND" % (n, one) for one in t["grounds"]]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "a%s: BenchLoad" % n, "a%s.P -- O%s" % (n, n), "a%s.N -- GND" % n]
            own = "s" + n
            if t["bias"]:
                own = "q" + n
                device += ["net B%s %s" % (n, si(up, "V", 4)), "u%s.%s -- B%s" % (n, t["bias"], n)]
                harness += ["q%s: BenchSupply" % n, "q%s.P -- B%s" % (n, n), "q%s.N -- GND" % n]
                steps.append("set q%s.volts %s" % (n, si(up, "V", 4)))
            if t["sets"]:
                # The largest limit of the table, so that it carries its rated current.
                device += ["net L%s" % n, "u%s.%s -- L%s -- l%s: Res(%s) -- GND" % (n, t["sets"]["pin"], n, n, si(stocked(t["sets"]["lines"][0][0]), "ohm", 4))]
            ms, volts = lambda v: plain(v * 1e3, 9), lambda text, a, b: "expect volts O%s %s from %sms to %sms" % (n, text, ms(a), ms(b))
            start, ramp = 0.002, t["ramp"]
            if t["enable"]:
                device += ["net ON%s 3.3V" % n, "u%s.%s -- ON%s" % (n, t["enable"], n)]
                harness += ["e%s: BenchSupply" % n, "e%s.P -- ON%s" % (n, n), "e%s.N -- GND" % n]
                shut, opened = "0V", si(max(1.1 * t["high"], min(up, 3.3)), "V", 4)
                if t["turned"]:
                    shut, opened = opened, shut
                steps += ["set s%s.volts %s" % (n, si(up, "V", 4)), "set e%s.volts %s" % (n, shut), "at 2ms set e%s.volts %s" % (n, opened),
                          volts("-10mV..%s" % si(0.1 * up, "V", 4), 0.001, 0.002)]
                if ramp > 1e-4:
                    # Half of the slope later it is half way up.
                    steps.append(volts("%s..%s" % (si(0.38 * up, "V", 4), si(0.62 * up, "V", 4)), start + 0.49 * ramp, start + 0.51 * ramp))
            else:
                steps.append("set s%s.volts %s" % (n, si(up, "V", 4)))
            now = start + 1.2 * ramp + 0.005
            a, b = near(t["iq_line"], t["iq"])
            steps.append("expect current %s %s..%s from %sms to %sms" % (own, si(a, "A", 4), si(b + 1e-7, "A", 4), ms(now - 0.001), ms(now)))
            low = number(t["line"].typical) * (1 - NEAR) if t["line"].typical else 0.3 * t["ohms"]
            high = number(t["line"].typical) * (1 + NEAR) if t["line"].typical else t["ohms"] * 1.01
            flow = t["amps"]
            steps += ["at %sms set a%s.amps %s" % (ms(now), n, si(flow, "A", 4)),
                      volts("%s..%s" % (si(up - (0.05 + high) * flow - 1e-4, "V", 6), si(up - (0.05 + low) * flow + 1e-4, "V", 6)), now + 0.002, now + 0.004),
                      "at %sms set a%s.amps 0A" % (ms(now + 0.004), n)]
            now += 0.006
            if t["enable"]:
                steps.append("at %sms set e%s.volts %s" % (ms(now), n, shut))
                now += 0.02
                if t["rest"]:
                    a, b = near(t["rest_line"], t["rest"])
                    steps.append("expect current %s %s..%s from %sms to %sms" % (own, si(a, "A", 4), si(b * 1.001, "A", 4), ms(now - 0.002), ms(now)))
                if t["bias"]:
                    steps += ["at %sms set e%s.volts %s" % (ms(now), n, opened), volts("%s.." % si(0.98 * up, "V", 4), now + 1.3 * ramp + 0.002, now + 1.3 * ramp + 0.003),
                              "at %sms set q%s.volts 0V" % (ms(now + 1.3 * ramp + 0.003), n), "at %sms set a%s.amps 10mA" % (ms(now + 1.3 * ramp + 0.003), n)]
                    now += 1.3 * ramp + 0.003
                    steps.append(volts("..0.1V", now + 0.002, now + 0.003))
                    now += 0.003
            last = max(last, now)
    text = "// It comes on with its slope, carries its rated current, and is switched off.\n"
    held = holds(names)
    device, harness = device + held[0], harness + held[1]
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\n%suse %s\n\ndevice Test {\n    net GND ground\n" % ("use world/bench-parts\n" if held[2] else "", names[0][1][0].path)
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario switches for %sms {\n" % plain(float(int(last * 1e3) + 1), 9) + "".join("    %s\n" % line for line in steps) + "}\n"
    if held[2]:
        text += "\n// Twice the smallest limit of the table is asked for: it holds the current, says so, and is well again.\nscenario holds for 40ms {\n" + "".join("    %s\n" % line for line in held[2]) + "}\n"
    files = {"main.nhl": text, "wrong/too-much-current.nhl": wrong(names[0][0], names[0][1], False)}
    if names[0][1][0].told["absolute"]:
        files["wrong/too-high.nhl"] = wrong(names[0][0], names[0][1], True)
    return files


def holds(names):
    """Another one of each, with the largest resistor of its table."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%dh" % (g + 1, i + 1)
            if not t["sets"]:
                continue
            up, (ohms, line) = min(t["at"], t["top"]), t["sets"]["lines"][-1]
            amps = number(line.typical)
            device += ["net V%s %s" % (n, si(up, "V", 4)), "net O%s" % n, "net L%s" % n, "net E%s" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.%s -- V%s" % (n, t["vin"], n), "u%s.%s -- O%s" % (n, t["vout"], n),
                       "u%s.%s -- E%s" % (n, t["enable"], n), "O%s -- c%s: Cap(1uF, volts: 50V) -- GND" % (n, n), "u%s.%s -- L%s" % (n, t["sets"]["pin"], n)] + ["u%s.%s -- GND" % (n, one) for one in t["grounds"]]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "e%s: BenchSupply" % n, "e%s.P -- E%s" % (n, n), "e%s.N -- GND" % n, "a%s: BenchLoad" % n, "a%s.P -- O%s" % (n, n), "a%s.N -- GND" % n,
                        "l%s: BenchOhms(%s)" % (n, si(ohms, "ohm", 4)), "l%s.A -- L%s" % (n, n), "l%s.B -- GND" % n]
            steps += ["set s%s.volts %s" % (n, si(up, "V", 4)), "set e%s.volts %s" % (n, "0V" if t["turned"] else si(max(1.1 * t["high"], min(up, 3.3)), "V", 4)),
                      "at 10ms set a%s.amps %s" % (n, si(2 * amps, "A", 4)), "expect current s%s %s..%s from 12ms to 30ms" % (n, si(max(0.97 * amps, number(line.least or line.typical)), "A", 4), si(1.03 * amps + t["iq"], "A", 4)),
                      "expect volts O%s ..0.5V from 12ms to 30ms" % n, "at 30ms set a%s.amps 0A" % n, "expect volts O%s %s.. from 35ms" % (n, si(0.98 * up, "V", 4))]
            tells, waits = t["sets"]["tells"], t["sets"]["waits"] * 1e3
            if tells and waits < 15:
                device.append("V%s -- f%s: Res(10k) -- F%s -- u%s.%s" % (n, n, n, n, tells))
                device.insert(0, "net F%s" % n)
                steps += ["expect volts F%s %s.. from 5ms to %sms" % (n, si(0.95 * up, "V", 4), plain(10 + 0.9 * waits)), "expect volts F%s ..0.4V from %sms to 30ms" % (n, plain(12 + 1.1 * waits)), "expect volts F%s %s.. from 35ms" % (n, si(0.95 * up, "V", 4))]
    return device, harness, steps


def wrong(name, group, high):
    """A tenth more voltage than it bears, or a tenth more current than its rating for more than a second."""
    part, t = group[0], group[0].told
    volts = 1.1 * number(t["absolute"]) if high else min(t["at"], t["top"])
    load = "        a: BenchLoad\n        a.P -- OUT\n        a.N -- GND\n"
    scenario = "\nscenario carries for 1200ms {\n    set main.volts %s\n    at 50ms set a.amps %s\n}\n" % (si(volts, "V", 4), si(1.1 * t["amps"], "A", 4))
    return """// %s
// %s
use passive
use %s
use world/bench-supply
%s
device Wrong {
    net MAIN %s
    net OUT
%s    net GND ground
    u: %s
    u.%s -- MAIN
%s%s    u.%s -- OUT
%s    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
%s    }
    board { test-points none }
}
%s""" % ("C004" if high else 'S003 "average current"', "A tenth more than its input bears." if high else "A tenth more than its rating, for longer than a moment.", part.path,
         "" if high else "use world/bench-load\n", si(volts, "V", 4), "    net ON\n" if t["enable"] and not t["turned"] else "", call(name, group, part), t["vin"], "    u.%s -- GND\n" % t["enable"] if t["turned"] else "    u.%s -- ON -- top: Res(10k) -- MAIN\n    ON -- foot: Res(%s) -- GND\n" % (
             t["enable"], si(stocked(10e3 * 1.5 * t["high"] / max(volts - 1.5 * t["high"], 0.5)), "ohm", 2)) if t["enable"] else "",
         "".join("    u.%s -- GND\n" % one for one in t["grounds"]) + ("    u.%s -- MAIN\n" % t["bias"] if t["bias"] else "") + ("    u.%s -- limit: Res(%s) -- GND\n" % (t["sets"]["pin"], si(stocked(t["sets"]["lines"][0][0]), "ohm", 4)) if t["sets"] else ""), t["vout"], "    OUT -- r: Res(100k) -- GND\n" if high else "", "" if high else load, "" if high else scenario)
