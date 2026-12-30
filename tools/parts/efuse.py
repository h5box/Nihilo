"""Electronic fuses: switches that hold the current at a limit and open when they are too hot, on model/efuse."""

import math
from case import case_name
from linear_regulator import levels
from package import Part, call, derived_watts, stocked, words
from sheet import Missing, Product, number, plain, si, split

GROUP = "power"
TITLE = "Electronic fuse"
# The names that model/efuse/efuse.c knows.
FROM, ENABLES, SETS = ("IN", "VIN"), ("EN", "ENUV", "EN_UVLO"), ("ILIM", "ILM", "ISET")
SLOPES, OVERS, TELLS = ("SS", "DVDT", "DV_DT"), ("OVP", "OVLO"), ("NFLT", "FLT", "NFAULT", "FAULT")
BODY = 0.5  # ohm of its body diode over that of the open switch, an estimate
# As in the model: K/W and s of a chip in 38.1 K/W, and the board.
THERE, STAGES, BOARD = 38.1, ((1.5, 0.5e-3), (4.0, 5e-3), (7.5, 60e-3), (11.3, 0.6)), 20.0


def warms(theta, seconds):
    """K for each watt after so long."""
    grows = math.sqrt(theta / THERE)
    stages = [(r * grows, t) for r, t in STAGES]
    stages.append((max(theta - sum(r for r, _ in stages), 0.0), BOARD))
    return sum(r * (1 - math.exp(-seconds / t)) for r, t in stages)


def lasts(theta, watts, degrees):
    """After how many seconds these watts have made it so much warmer; None: never."""
    if watts * warms(theta, 1e4) < degrees:
        return None
    low, high = 1e-6, 1e4
    for _ in range(80):
        middle = math.sqrt(low * high)
        low, high = (middle, high) if watts * warms(theta, middle) < degrees else (low, middle)
    return low


def one_of(names, known):
    return next((name for name in known if name in names), None)


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins(("OUT",) + FROM + ENABLES + SETS + SLOPES + OVERS + TELLS)
    of = {kind: [name for name, k, _ in pins if k == kind] for kind in ("power-in", "power-out", "ground", "input", "analog", "open-drain", "passive")}
    signals = of["input"] + of["analog"] + of["open-drain"] + of["passive"]
    vin, enable, sets, slope, over, tells = of["power-in"][0] if len(of["power-in"]) == 1 else None, one_of(signals, ENABLES), one_of(signals, SETS), one_of(signals, SLOPES), one_of(signals, OVERS), one_of(of["open-drain"], TELLS)
    if vin not in FROM or of["power-out"] != ["OUT"] or not of["ground"] or not enable or not sets:
        raise Missing("a model for its pins: it knows one input, OUT, ground, an enable pin and one that sets the limit")
    monitor = "IMON" if "IMON" in signals and p.value("monitor_gain") else None
    known = {enable, sets, slope, over, tells, monitor}
    strange = [name for name in of["input"] if name not in known]
    if strange:
        raise Missing("a model for its inputs " + ", ".join(strange))
    if p.text("enable_active", default="high") != "high":
        raise Missing("a model for one that is on while its enable pin is low")
    if p.text("overload") != "limit":
        raise Missing("a model for the overload `%s`: it knows one that holds the limit" % p.text("overload"))
    ends = p.text("after_fault")
    if ends not in ("retry", "latch"):
        raise Missing("after_fault, retry or latch: with `%s` its behaviour hangs on a pin" % ends)
    # One that waits for nothing but its chip to cool. 0 is for one that stays off.
    rest = (p.need("retry_time") or 1e-6) if ends == "retry" else 0.0
    lines = sorted((number(line.condition["rset"]), line) for line in p.lines("limit_set") if split(line.condition.get("rset", "-")) and line.typical)
    if len(lines) < 2:
        raise Missing("limit_set at two resistors")
    if len(lines) > 4:
        lines = [lines[round(i * (len(lines) - 1) / 3)] for i in range(4)]
    resistor = lambda i: number(lines[i][1].typical)
    if (resistor(1) - resistor(0)) * (resistor(-1) - resistor(0)) <= 0:
        raise Missing("limit_set that rises or falls with its resistor")
    low, top, page = p.limit("operating", vin)
    amps = p.limit("amps")
    if not low or not top or not amps[1]:
        raise Missing("limits operating %s and amps" % vin)
    held = (p.lines("on_ohms") or [None])[0]
    if not held:
        raise Missing("on_ohms")
    ohms = number(held.typical or held.most)
    iq = p.need("quiescent_current")
    idle = min(p.value("shutdown_current") or 0.0, 0.5 * iq)
    hot = p.value("shutdown_temperature")
    if not hot:
        raise Missing("shutdown_temperature")
    cool = p.value("shutdown_release") or hot - (p.value("shutdown_hysteresis") or 20.0)
    theta = p.limit("theta-ja")[1]
    if not theta:
        raise Missing("limits theta-ja")
    clamp = p.value("clamp_voltage")
    rise, fall = p.value("overvoltage_rise"), p.value("overvoltage_fall")
    # Beyond the voltage at which it holds its output there may be another at which it opens.
    opens = rise and (not clamp or rise > 1.2 * clamp)
    if opens and not fall:
        fall = 0.95 * rise
    if over and not rise:
        raise Missing("overvoltage_rise, for its pin " + over)
    part = Part(p, "other", "%s, electronic fuse, %s, %s, %s, %s%s, %s" % (p.number, words(top), words(amps[1]), words(si(ohms, "ohm")), "its output %s at the most, " % words(si(clamp, "V")) if clamp else "", "tries again" if rest else "stays off", case_name(p)))
    part.uses = ["passive", "model/efuse"]
    # The slope of its output
    quick = (p.lines("slope_open") or [None])[0]
    if not quick:
        raise Missing("slope_open")
    text = quick.typical or quick.most
    steady = number(text)
    if split(text)[1] in ("s", "ms", "us"):
        reached = min(12.0, number(top))
        steady = reached / steady
        part.estimate("The document tells how long its output takes with nothing at its slope pin: that this is meant up to %s is an estimate." % words(si(reached, "V")))
    gain, gives = p.value("slope_gain"), p.value("slope_current")
    if slope and not (gain and gives) and p.value("slope_constant"):
        gives = 2e-6
        gain = p.value("slope_constant") / gives
        part.estimate("The document has the slope times the capacitance at %s, %s: that 2 uA of it flow out of the pin is an estimate." % (slope, words(si(p.value("slope_constant"), "A"))))
    if slope and not (gain and gives):
        raise Missing("slope_gain and slope_current, for its pin " + slope)
    # The supply below which it is off
    begins = p.value("lockout_rise")
    if begins:
        ends_at = p.value("lockout_fall") or begins - (p.value("lockout_hysteresis") or 0.05 * begins)
    else:
        begins, ends_at = 0.95 * number(low), 0.9 * number(low)
        part.estimate("The supply at which it begins to work is an estimate, a twentieth below the lowest.")
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if name == vin:
            text = "operating %s..%s %s" % (low, top, text)
            part.limits.append(("operating", vin, low, top, page))
        elif name == "OUT":
            text = "operating 0V..%s %s" % (top, text)
            part.limits.append(("operating", "OUT", "", "", "-"))
        elif name == enable:
            high, down = levels(p, enable)
            text = "vih %s vil %s %s required" % (si(high, "V"), si(down, "V"), text)
        elif name == over:
            line = p.lines("overvoltage_rise")[0]
            back = (p.lines("overvoltage_fall") or [line])[0]
            text = "vih %s vil %s %s required" % (si(number(line.most or line.typical), "V"), si(number(back.least or back.typical), "V"), text)
        elif name == sets:
            text += " required"
        elif name == tells:
            pull = p.value("fault_ohms")
            if not pull:
                line = (p.lines("fault_low") or [None])[0]
                pull = number(line.typical or line.most) / number(line.condition["isink"]) if line and split(line.condition.get("isink", "-")) else None
            if not pull:
                pull = 50.0
                part.estimate("The resistance of %s, 50 ohm, is an estimate." % name)
            _, most, page_ = p.limit("max", name)
            if most:
                part.limits.append(("max", name, "", most, page_))
            text = "drive %s %s %s optional" % (si(pull, "ohm"), "max " + most if most else "", text)
        elif kind in ("analog", "open-drain", "passive"):
            text += " optional"
        part.pin(name, kind, pads, text.strip())
    target = clamp or 1.2 * number(top)
    for i in range(4):
        one = lines[i] if i < len(lines) else None
        part.extra += ["param ohms_%d resistance %s" % (i + 1, si(one[0] if one else 0.0, "ohm", 4)), "param amps_%d current %s" % (i + 1, si(number(one[1].typical) if one else 0.0, "A", 4))]
    share = [(number(line.least or line.typical) / number(line.typical), number(line.most or line.typical) / number(line.typical)) for _, line in lines]
    part.extra += ["param open_amps current " + si(p.value("limit_open") or 0.0, "A"), "param slope_open number " + plain(steady, 4), "param target voltage " + si(target, "V", 4),
                   "param over voltage " + si(rise if opens else 0.0, "V"), "param over_back voltage " + si(fall if opens else 0.0, "V"),
                   "param hot number " + plain(hot), "param cool number " + plain(cool), "param rest time " + si(rest, "s"), "param theta number " + plain(number(theta)), "param flow resistance " + si(0.5 * ohms, "ohm"), "param busy current " + si(iq - idle, "A", 4)]
    if slope:
        part.extra += ["param slope_gain number " + plain(gain), "param slope_amps current " + si(gives, "A")]
    if monitor:
        part.extra.append("param monitor number " + plain(p.value("monitor_gain")))
    part.extra.append('stimulus share 1 %s..%s bench %s..%s "how this piece keeps the limit that the resistor asks for"' % ((plain(min(a for a, _ in share), 3), plain(max(b for _, b in share), 3)) * 2))
    part.extra.append('param open-while-low text "%s OUT: %s"' % (vin, enable))
    products = [ohm * number(end) for ohm, line in lines for end in (line.least or line.typical, line.most or line.typical)]
    if max(products) < 1.6 * min(products):
        part.needs.append("need limit %s OUT by %s %s..%s" % (vin, sets, si(min(products), "V", 4), si(max(products), "V", 4)))
    found = p.lines("input_capacitor")
    part.needs.append("need decoupling %s %s within 5mm" % (vin, part.capacitor(found[0].typical or found[0].least) if found and (found[0].typical or found[0].least) else "100nF"))
    ground = of["ground"][0]
    part.model.append("ldo pass %s far %s RUN volts %s dropout_ohms %s limit 1uA iq 0A en_volts 1V out_ohms 0.1mohm line 0 soft_start 1ms" % (vin, ground, si(target, "V", 4), si(0.5 * ohms, "ohm")))
    # Half of its resistance measures what flows, as the mean of 0.1 ms.
    part.model += ["resistor flow far OUT ohms " + si(0.5 * ohms, "ohm"), "resistor slow far near ohms 1kohm", "capacitor mean near OUT farads 100nF", "resistor tap near OUT ohms 1Mohm"]
    part.model += ["supply on RUN %s volts 0V ohms 1kohm" % ground, "supply rail inner %s volts 2.5V ohms 100ohm" % ground, "load probe inner %s amps 0A volts_min 0.1V" % sets]
    if idle:
        part.model.append("load self %s %s amps %s volts_min 0.8V" % (vin, ground, si(idle, "A")))
    if slope:
        part.model += ["load charge inner %s amps 0A volts_min 0.1V" % slope, "switch empty %s %s ron 70ohm roff 1Gohm closed 1" % (slope, ground), "capacitor own %s %s farads 100pF" % (slope, ground)]
        part.estimate("The 70 ohm that empty its slope pin and the 100 pF of that pin are estimates.")
    if monitor:
        part.model.append("load monitor %s IMON amps 0A volts_min 1V" % vin)
    if p.text("reverse") == "diode":
        part.model.append("diode back OUT %s is 1e-9A rs %s" % (vin, si(BODY * ohms, "ohm", 2)))
        part.estimate("The body diode of its transistor, from the output to the input, is an estimate.")
    part.behavior = ['behavior "model/efuse/efuse.c" { symbol efuse_model; supply %s on %s off %s }' % (vin, si(begins, "V"), si(ends_at, "V"))]
    part.estimate("How fast its chip gets warm is an estimate, drawn from the curves of the TPS25940 and held against those of the TPS25921, which it meets within a third. It hangs on the copper of the board as well.")
    part.estimate("Between two resistors of its table the limit follows a power of the resistance.")
    part.notes.append("Too hot at %s C, it opens and %s." % (plain(hot), ("tries again %s after it has cooled to %s C" % (words(si(rest, "s")), plain(cool)) if rest > 1e-6 else "closes again as soon as it has cooled to %s C" % plain(cool)) if rest else "stays off until its enable pin has been low"))
    left = (["that %s of some tells of the limit as well, before it opens" % tells] if tells else []) + ["that a short goes through some microseconds longer than its limit lets it", "that the limit falls a little while it is hot"]
    if not monitor and p.value("monitor_gain"):
        left.append("that %s tells how much flows" % sets)
    unknown = [name for name in signals if name not in known]
    if unknown:
        left.append("what happens at " + ", ".join(unknown))
    part.notes.append("Left out: %s." % "; ".join(left))
    if clamp:
        part.notes.append("With a higher input its output stays at %s." % words(si(clamp, "V")))
    part.rate_as_read("amps", "theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    part.told = dict(vin=vin, enable=enable, sets=sets, slope=slope, over=over, tells=tells, grounds=of["ground"], lines=lines, low=number(low), top=number(top), amps=number(amps[1]), ohms=ohms, iq=iq, idle=idle,
                     steady=steady, gain=gain, gives=gives, rise=rise, fall=fall, clamp=clamp, hot=hot, cool=cool, rest=rest, theta=number(theta), absolute=p.limit("absolute", vin)[1],
                     high=levels(p, enable)[0], down=levels(p, enable)[1], bears=number(p.limit("absolute", enable)[1] or "5V"), told_bears=number(p.limit("absolute", tells)[1] or "99V") if tells else 0.0)
    return part


def bench(names):
    """It rises with the slope that its capacitor asks for, holds its limit into a short, opens when it is hot and does afterwards what its table says."""
    device, harness, steps, last = [], [], [], 0.0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            up = float("%.3g" % min(12.0, 0.5 * (t["low"] + t["top"]), 0.9 * (t["clamp"] or 99.0)))
            # The line of the table with the largest limit: it is hot soon, and little heat stays in it.
            ohms, line = max(t["lines"], key=lambda one: number(one[1].typical))
            limit = number(line.typical)
            slope = t["steady"]
            device += ["net V%s %s" % (n, si(up, "V", 4)), "net O%s" % n, "net E%s" % n, "net L%s" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.%s -- V%s" % (n, t["vin"], n), "u%s.OUT -- O%s" % (n, n), "u%s.%s -- E%s" % (n, t["enable"], n),
                       "u%s.%s -- L%s" % (n, t["sets"], n), "O%s -- c%s: Cap(1uF, volts: 50V) -- GND" % (n, n)] + ["u%s.%s -- GND" % (n, one) for one in t["grounds"]]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "e%s: BenchSupply" % n, "e%s.P -- E%s" % (n, n), "e%s.N -- GND" % n, "a%s: BenchLoad" % n, "a%s.P -- O%s" % (n, n), "a%s.N -- GND" % n,
                        "l%s: BenchOhms(%s)" % (n, si(ohms, "ohm", 4)), "l%s.A -- L%s" % (n, n), "l%s.B -- GND" % n]
            if t["slope"]:
                # What it takes for the 100 pF of the pin is less than the spread of the slope.
                slope = t["gain"] * t["gives"] / 10.1e-9
                device += ["net S%s" % n, "u%s.%s -- S%s -- d%s: Cap(10nF) -- GND" % (n, t["slope"], n, n)]
            told = up
            if t["tells"]:
                device += ["net F%s" % n, "V%s -- f%s: Res(10k) -- F%s -- u%s.%s" % (n, n, n, n, t["tells"])]
                if up > 0.9 * t["told_bears"]:
                    device.append("F%s -- g%s: Res(4.7k) -- GND" % (n, n))
                    told = up * 4.7 / 14.7
            opened = min(1.2 * t["high"], 0.9 * t["bears"]) if t["high"] > 0 else 3.3
            if t["over"]:
                device += ["net P%s" % n, "u%s.%s -- P%s" % (n, t["over"], n)]
                harness += ["p%s: BenchSupply" % n, "p%s.P -- P%s" % (n, n), "p%s.N -- GND" % n]
                steps.append("set p%s.volts 0V" % n)
            ms = lambda seconds: plain(round(1e3 * seconds, 4), 9)
            see = lambda net, text, a, b: "expect volts %s%s %s from %sms to %sms" % (net, n, text, ms(a), ms(b))
            begin, rises = 2e-3, up / slope
            steps += ["set s%s.volts %s" % (n, si(up, "V", 4)), "set e%s.volts 0V" % n, "at 2ms set e%s.volts %s" % (n, si(opened, "V")), see("O", "-10mV..%s" % si(0.05 * up, "V", 3), 1e-3, begin)]
            half = begin + 1e-4 + 0.5 * rises
            if rises > 1e-3:
                steps.append(see("O", "%s..%s" % (si(0.42 * up, "V", 4), si(0.58 * up, "V", 4)), half, half + 2e-5))
            now = begin + 1.1 * rises + 3e-3
            steps.append(see("O", "%s.." % si(0.995 * up, "V", 5), now, now + 2e-3))
            now += 2e-3
            if t["over"]:
                steps += ["at %sms set p%s.volts %s" % (ms(now), n, si(1.05 * t["rise"], "V")), see("O", "..%s" % si(0.05 * up, "V", 3), now + 3e-3, now + 5e-3), "at %sms set p%s.volts %s" % (ms(now + 5e-3), n, si(0.95 * t["fall"], "V"))]
                # Nothing but a small load empties its output.
                steps.append("at %sms set a%s.amps 20mA" % (ms(now), n))
                steps.append("at %sms set a%s.amps 0A" % (ms(now + 5e-3), n))
                now += 5e-3 + 1.1 * rises + 3e-3
                steps.append(see("O", "%s.." % si(0.995 * up, "V", 5), now, now + 1e-3))
                now += 1e-3
            # Into a short it has the whole supply across it, but for what the 0.1 ohm of the short and the 50 mohm of the supply take.
            degrees = t["hot"] - 25
            hot = lasts(t["theta"], limit * (up - 0.15 * limit), degrees)
            steps += ["at %sms set a%s.shorted 1" % (ms(now), n)]
            holds = min(hot or 0.02, 0.05)
            steps.append("expect current s%s %s..%s from %sms to %sms" % (n, si(0.97 * limit, "A", 4), si(1.03 * limit + t["iq"] + 2e-3, "A", 4), ms(now + 0.2 * holds), ms(now + 0.8 * holds)))
            if hot is None or hot > 0.5:
                steps.append("at %sms set a%s.shorted 0" % (ms(now + holds), n))
                now += holds + 1.1 * rises + 5e-3
            else:
                open_ = now + 1.3 * hot + 1e-3
                if t["rest"] and t["rest"] <= 1e-6:
                    # It is well again within a millisecond: it opens and closes as long as the short is there.
                    if not t["tells"]:
                        raise Missing("a bench for one that only waits until it is cool, without a pin that tells")
                    harness += ["w%s: BenchEdge" % n, "w%s.FROM -- F%s" % (n, n), "w%s.TO -- V%s" % (n, n), "w%s.GND -- GND" % n]
                    steps += [see("F", "%s.." % si(0.95 * told, "V", 4), now - 5e-4, now + 0.7 * hot), "expect pulses F%s 2.. from %sms to %sms" % (n, ms(now), ms(open_ + 5e-3)),
                              "at %sms set a%s.shorted 0" % (ms(open_ + 5e-3), n)]
                    now = open_ + 5e-3 + 0.1 + 1.1 * rises
                    steps.append(see("O", "%s.." % si(0.995 * up, "V", 5), now, now + 5e-3))
                    # The heat of the short, spread over the run, has to stay below what it bears for good.
                    last = max(last, now + 0.4)
                    continue
                steps.append("expect current s%s ..%s from %sms to %sms" % (n, si(2 * t["iq"] + 2e-3, "A", 3), ms(open_), ms(open_ + 5e-3)))
                if t["tells"]:
                    steps += [see("F", "%s.." % si(0.95 * told, "V", 4), now - 5e-4, now + 0.7 * hot), see("F", "..0.2V", open_, open_ + 5e-3)]
                steps.append("at %sms set a%s.shorted 0" % (ms(open_ + 5e-3), n))
                now = open_ + 5e-3
                if t["rest"]:
                    # Cooling takes some time as well, for which nobody has a number: only that it does not come sooner, and that it comes.
                    steps.append(see("O", "..%s" % si(0.05 * up, "V", 3), now, now + 0.8 * t["rest"]))
                    now += 1.2 * t["rest"] + 0.3 + 1.1 * rises
                else:
                    steps += [see("O", "..%s" % si(0.05 * up, "V", 3), now, now + 0.3), "at %sms set e%s.volts 0V" % (ms(now + 0.3), n), "at %sms set e%s.volts %s" % (ms(now + 0.31), n, si(opened, "V"))]
                    now += 0.31 + 1.1 * rises + 5e-3
            steps.append(see("O", "%s.." % si(0.995 * up, "V", 5), now, now + 5e-3))
            last = max(last, now + 5e-3)
    head = "use passive\nuse world/bench-supply\nuse world/bench-load\nuse world/bench-parts\n%suse %s\n\n" % ("use world/bench-edges\n" if any("BenchEdge" in line for line in harness) else "", names[0][1][0].path)
    text = "// It rises with the slope that its capacitor asks for, holds its largest limit into a short, opens when it is hot, and does\n// afterwards what its table says.\n" + head + "device Test {\n    net GND ground\n"
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario guards for %sms {\n" % plain(float(int(1e3 * last) + 1), 9) + "".join("    %s\n" % line for line in steps) + "}\n"
    files, part = {"main.nhl": text}, names[0][1][0]
    t = part.told
    if t["absolute"]:
        rest = ["u.%s -- GND" % one for one in t["grounds"]] + (["u.%s -- GND" % t["over"]] if t["over"] else []) + ["u.%s -- r: Res(%s) -- GND" % (t["sets"], si(stocked(t["lines"][0][0]), "ohm", 4)), "u.%s -- GND" % t["enable"], "u.OUT -- OUT", "OUT -- foot: Res(100k) -- GND"]
        files["wrong/too-high.nhl"] = "// C004\n// A tenth more than its input bears.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Wrong {\n    net MAIN %s\n    net OUT\n    net GND ground\n    u: %s\n    u.%s -- MAIN\n%s    harness {\n        main: BenchSupply\n        main.P -- MAIN\n        main.N -- GND\n    }\n    board { test-points none }\n}\n" % (
            part.path, si(1.1 * number(t["absolute"]), "V", 4), call(names[0][0], names[0][1], part), t["vin"], "".join("    %s\n" % line for line in rest))
    return files
