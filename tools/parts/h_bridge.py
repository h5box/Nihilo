"""Full bridges for motors with brushes, with a limit for the current or none, on the switches of motor-driver/h-bridge."""

import math
from case import case_name
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si
from transceiver import input_words

GROUP = "motor-driver"
TITLE = "Full bridge"
NEAR = 0.03
# What model/h-bridge/bridge.c knows.
KNOWN = {"VM", "VCC", "OUT1", "OUT2", "GND", "PGND", "EP", "IN1", "IN2", "PH", "EN", "NSLEEP", "MODE", "IN1_PH", "IN2_EN", "ISEN", "VREF", "ILIM", "IPROPI"}
# Which level of the phase drives from OUT1 to OUT2, and the page of the document that says so: makers have it either way.
FORWARD = {"DRV8838": ("low", 13), "DRV8212": ("high", 14)}
# Volts that the limits of the bench count from.
REFERENCE = 2.0
# Ohms of a supply of the bench.
BEHIND = 0.05


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = [name for name, kind, _ in pins if kind != "no-connect"]
    strange = [name for name in names if name.upper() not in KNOWN]
    if strange:
        raise Missing("a model for the pin " + strange[0])
    phase = "PH" in names
    mode = "MODE" in names
    ins = ["PH", "EN"] if phase else ["IN1_PH", "IN2_EN"] if mode else ["IN1", "IN2"]
    ahead = p.text("phase_forward") or next((level for name, (level, _) in FORWARD.items() if p.number.startswith(name)), None)
    if (phase or mode) and ahead not in ("low", "high"):
        raise Missing("phase_forward, the level of the phase that drives from OUT1 to OUT2")
    sleep = next((name for name in names if name.upper() == "NSLEEP"), None)
    if int(p.value("bridges", default=1)) != 1 or any(name not in names for name in ins + ["VM", "OUT1", "OUT2"]) or phase and not sleep:
        raise Missing("a model for these names of pins: it knows one bridge with IN1 and IN2, with PH, EN and nSLEEP, or with IN1/PH, IN2/EN and MODE")
    bottom = next((name for name in ("ISEN", "PGND", "GND") if name in names), None)
    grounds = [name for name, kind, _ in pins if kind == "ground"]
    if not grounds or not bottom:
        raise Missing("a ground")
    kind = "ISEN" if "ISEN" in names else "ILIM" if "ILIM" in names else "IPROPI" if "IPROPI" in names else None
    if kind in ("ISEN", "IPROPI") and "VREF" not in names or "VREF" in names and kind is None:
        raise Missing("a model for these pins of a limit of the current")
    supply = "VCC" if "VCC" in names else "VM"
    spans = {}
    for name in dict.fromkeys(("VM", supply)):
        low, top, page = p.limit("operating", name)
        if not low or not top:
            raise Missing("limits operating " + name)
        spans[name] = (low, top, page)
    peak = p.limit("peak-amps")[1] or p.limit("amps")[1]
    if not peak:
        raise Missing("limits peak-amps")
    part = Part(p, "other", "%s, full bridge for peaks of %s at %s%s, %s" % (p.number, words(peak), words(spans["VM"][1]), ", with a limit of the current" if kind else "", case_name(p)))
    part.uses = ["passive", "model/h-bridge", "model/ignored", "motor-driver/h-bridge"]

    # Heat is a promise, so the switches have the most that one piece may have.
    ohms, only = [], False
    for item in ("high_ohms", "low_ohms"):
        value = p.value(item, ("most", "typical"))
        if value is None:
            both = p.need("both_ohms", ("most", "typical"))
            value = both / 2
            only = only or not p.value("both_ohms", ("most",))
            part.estimate("The document has the resistance of both switches of a path together: that each has half of it is an estimate.")
        else:
            only = only or not p.value(item, ("most",))
        ohms.append(value)
    if only:
        part.notes.append("The document has no highest resistance of the switches: here they have the typical one, and a warm or a bad piece loses more.")
    trip = (p.lines("trip_current") or [None])[0]
    if not trip:
        raise Missing("trip_current")
    ends = [number(one) for one in (trip.least, trip.most) if one]
    level = number(trip.typical) if trip.typical else sum(ends) / len(ends)
    if not trip.typical:
        part.estimate("At which current it takes an output for shorted is an estimate, %s: the document has %s." % (
            words(si(level, "A")), "the ends" if len(ends) == 2 else "the least" if trip.least else "the most"))

    def time(item, other, what):
        found = p.value(item, ("typical", "most", "least"))
        if found is None:
            part.estimate("%s is an estimate, %s." % (what, words(si(other, "s"))))
        return other if found is None else found

    awake, asleep = p.value("supply_current", ("typical", "most")), p.value("sleep_current", ("typical", "most"))
    if awake is None or asleep is None:
        raise Missing("supply_current and sleep_current")
    if supply == "VCC":
        part.notes.append("Left out: what it draws from VCC.")
    params = [("high_ohms", "resistance", si(ohms[0], "ohm")), ("low_ohms", "resistance", si(ohms[1], "ohm")),
              ("trip", "current", si(level, "A")), ("deglitch", "time", si(time("trip_delay", 1.5e-6, "How long a short has to last"), "s")),
              ("retry", "time", si(time("retry_time", 3e-3, "How long it waits after a short"), "s")),
              ("dead", "time", si(time("dead_time", 200e-9, "How long both switches of an output are open between two states"), "s")),
              ("delay", "time", si(time("input_delay", 500e-9, "The way from an input to an output"), "s")),
              ("blank", "time", si(time("blank_time", 2e-6, "How long after a change no current is looked at"), "s")),
              ("off", "time", si(time("off_time", 25e-6, "How long the current runs down when it reaches the limit"), "s") if kind else "0s"),
              ("wake", "time", si(time("wake_time", 100e-6, "How long it takes to wake"), "s")),
              ("awake", "current", si(awake, "A")), ("asleep", "current", si(asleep, "A"))]
    if phase or mode:
        params.append(("ahead", "number", "1" if ahead == "high" else "0"))
    rests = 0.0
    if not sleep:
        rests = time("sleep_delay", 1e-3, "How long both inputs are low before it sleeps")
        params.append(("sleeps_after", "time", si(rests, "s")))
    factor = None
    if kind == "ISEN":
        factor = p.need("sense_gain")
        params.append(("sense_gain", "number", plain(factor)))
    elif kind == "ILIM":
        factor = p.need("limit_constant")
        params.append(("limit_constant", "voltage", si(factor, "V")))
        part.estimate("What stands at ILIM while its resistor is measured, 1 V behind 10 kohm, is an estimate.")
    elif kind == "IPROPI":
        factor = p.need("mirror_ratio")
        params.append(("mirror", "number", plain(factor)))
    part.extra += ["param %s %s %s" % one for one in params]

    for name, what, pads in pins:
        text = part.absolute(name)
        if "over-supply" in text:
            text = " supply VM" + text
        if name in spans:
            low, top, page = spans[name]
            part.limits.append(("operating", name, low, top, page))
            most = [number(line.most) for line in p.lines("supply_current") if line.most] if name == "VM" else []
            text = ("draws %s " % si(max(most), "A") if most else "") + "operating %s..%s" % (low, top) + text
        elif what == "input":
            del part.limits[len(part.limits) - text.count(" absolute") - text.count(" over-supply"):]
            text = input_words(p, part, name, supply, (number(spans[supply][0]), number(spans[supply][1])), {name: "down"})
            if supply == "VM":
                # Its levels are volts, and no motor supply belongs at an input.
                text = text.replace("supply VM ", "")
        elif name in ("ISEN", "VREF", "ILIM", "IPROPI"):
            text += " required"
        part.pin(name, what, pads, text)
    if phase or mode:
        part.notes.append("%s %s drives from OUT1 to OUT2, and the other level the other way round." % (ins[0], ahead))
    if mode:
        part.notes.append("Left out: two half bridges, for which MODE stays open. Low it has two inputs, high a phase and an enable.")
    if kind == "ILIM":
        part.notes.append("The resistor from ILIM to ground sets the limit: %s over its ohms." % words(si(factor, "V")))
    elif kind == "ISEN":
        part.notes.append("The current stops growing when the voltage at ISEN is VREF over %s." % plain(factor))
    elif kind:
        part.notes.append("The current stops growing when the voltage at IPROPI, %s of the current through a resistor to ground, reaches VREF." % words(si(factor, "A", 4) + "/A"))
    part.needs = ["need decoupling %s 100nF within 5mm" % name for name in spans]
    part.estimate("The capacitor of 100 nF beside each supply is an estimate; the motor asks for a larger one on the board.")

    # A diode of 1e-12 A, and what is left of the voltage of the table falls at its resistance.
    line = (p.lines("diode_voltage") or [None])[0]
    if line and (line.typical or line.most) and line.condition.get("if", "-") != "-":
        amps = number(line.condition["if"])
        series = max((number(line.typical or line.most) - 0.02585 * math.log(amps / 1e-12)) / amps, 1e-3)
    else:
        series = 0.086
        part.estimate("Its diodes, 0.8 V at 1 A, are an estimate.")
    for i in ("1", "2"):
        part.model += ["switch h%s VM OUT%s ron high_ohms roff 100Mohm" % (i, i), "switch l%s OUT%s %s ron low_ohms roff 100Mohm" % (i, i, bottom),
                       "diode dh%s OUT%s VM is 1e-12A rs %s" % (i, i, si(series, "ohm")), "diode dl%s %s OUT%s is 1e-12A rs %s" % (i, bottom, i, si(series, "ohm"))]
    if kind == "ILIM":
        part.model.append("supply ilim ILIM %s volts 1V ohms 10kohm" % grounds[0])
    if kind == "IPROPI":
        part.model.append("load mirror VM IPROPI amps 0A")
    begins, stops = p.value("lockout_rise"), p.value("lockout_fall")
    if begins is None:
        begins = p.value("lockout_rise", ("most", "least"))
    if stops is None:
        stops = p.value("lockout_fall", ("most", "least"))
    if begins is None or stops is None:
        low = number(spans[supply][0])
        begins, stops = 0.95 * low, 0.88 * low
        part.estimate("Above and below which supply it starts and stops are estimates, a twentieth and more under the lowest that it is made for.")
    part.behavior = ['behavior "model/h-bridge/bridge.c" { symbol h_bridge_model; supply %s on %s off %s }' % (supply, si(begins, "V"), si(min(stops, 0.99 * begins), "V"))]
    if p.value("shutdown_temperature", ("typical", "least", "most")):
        part.notes.append("Left out: that it switches off at %s C." % plain(p.value("shutdown_temperature", ("typical", "least", "most"))))
    part.rate_as_read("amps", "peak-amps", "theta-ja", "junction", "ambient", "esd-hbm")
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja")
    derived_watts(part)
    part.to_board("theta_jc_bottom", "theta_jb")
    part.draw([one[0] for one in part.table])
    low, top = (number(one) for one in spans["VM"][:2])
    volts = next((one for one in (12.0, 5.0, 24.0) if 1.1 * low <= one <= 0.95 * top), None)
    if volts is None:
        raise Missing("a bench for a motor supply that is not 12, 5 or 24 V")
    part.told = dict(grounds=grounds, ins=ins, phase=phase, ahead=ahead == "high", mode=mode, sleep=sleep, kind=kind, factor=factor, volts=volts, vcc=supply == "VCC", peak=number(peak), ohms=ohms, awake=awake, asleep=asleep,
                     asleep_line=p.lines("sleep_current")[0], wake=number(dict((a, c) for a, _, c in params)["wake"]), rests=rests, absolute=p.limit("absolute", "VM")[1])
    return part


def around(name, group, part, u, n, limit, winding):
    """One bridge with a winding between its outputs, and its limit at so many amperes."""
    t = part.told
    device = ["%s: %s" % (u, call(name, group, part)), "%s.VM -- MOTOR%s" % (u, n)] + ["%s.%s -- GND" % (u, one) for one in t["grounds"]] + (["%s.VCC -- V33" % u] if t["vcc"] else [])
    device += ["%s.%s -- A%s" % (u, t["ins"][0], n), "%s.%s -- B%s" % (u, t["ins"][1], n)] + (["%s.%s -- S%s" % (u, t["sleep"], n)] if t["sleep"] else [])
    device += ["net %sP" % u, "net %sN" % u, "net %sW" % u, "%s.OUT1 -- %sP" % (u, u), "%s.OUT2 -- %sN" % (u, u)]
    # A millisecond, forty times the pause of a limit, so that the current hardly falls in it.
    harness = ["coil_%s: BenchCoil(%s, ohms: 1mohm)" % (u, si(winding * 1e-3, "H")), "coil_%s.A -- %sP" % (u, u), "coil_%s.B -- %sW" % (u, u),
               "ohms_%s: BenchOhms(%s)" % (u, si(winding, "ohm", 4)), "ohms_%s.A -- %sW" % (u, u), "ohms_%s.B -- %sN" % (u, u)]
    sense = {"ISEN": REFERENCE / (t["factor"] or 1) / limit, "IPROPI": REFERENCE / (t["factor"] or 1) / limit, "ILIM": (t["factor"] or 1) / limit}.get(t["kind"])
    if sense:
        device += ["net %sR" % u, "%s.%s -- %sR" % (u, t["kind"], u)] + (["%s.VREF -- VREF" % u] if t["kind"] != "ILIM" else [])
        harness += ["sense_%s: BenchOhms(%s)" % (u, si(sense, "ohm", 4)), "sense_%s.A -- %sR" % (u, u), "sense_%s.B -- GND" % u]
    return device, harness, sense if t["kind"] == "ISEN" else 0.0


def bench(names):
    """Forward, back, braking and asleep into a winding; one more with its limit below what the winding would take."""
    device, harness, steps, last = ["net GND ground", "net V33 3.3V", "net VREF"], ["v33: BenchSupply", "v33.P -- V33", "v33.N -- GND", "vref: BenchSupply", "vref.P -- VREF", "vref.N -- GND"], [], 0.0
    ms = lambda seconds: plain(seconds * 1e3, 7)
    begin = ["set v33.volts 3.3V", "set vref.volts %s" % si(REFERENCE, "V")]
    for g, (name, group) in enumerate(names):
        # One that has both ways to be told is tried in both.
        ways = [(group[0], False), (group[0], True)] if group[0].told["mode"] else [(part, part.told["phase"]) for part in group[:2]]
        for i, (part, phase) in enumerate(ways):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            u, w, v = "u" + n, "w" + n, t["volts"]
            winding = v / (0.3 * t["peak"])
            lines, more, foot = around(name, group, part, u, n, 0.45 * t["peak"], winding)
            device += ["net MOTOR%s %s" % (n, si(v, "V")), "net A%s" % n, "net B%s" % n] + (["net S%s" % n] if t["sleep"] else []) + lines
            harness += more
            if t["mode"]:
                device.append("%s.MODE -- %s" % (u, "V33" if phase else "GND"))
            pairs = [("m", "MOTOR"), ("a", "A"), ("b", "B")] + ([("s", "S")] if t["sleep"] else [])
            harness += [line for one, net in pairs for line in ("%s%s: BenchSupply" % (one, n), "%s%s.P -- %s%s" % (one, n, net, n), "%s%s.N -- GND" % (one, n))]
            begin += ["set m%s.volts %s" % (n, si(v, "V"))] + (["set s%s.volts 3.3V" % n] if t["sleep"] else [])
            amps = v / (winding + sum(t["ohms"]) + foot + 0.001 + BEHIND)
            between = lambda net, volts: "expect volts %s %s..%s" % (net, si(volts * (1 - NEAR) - 0.005, "V", 5), si(volts * (1 + NEAR) + 0.005, "V", 5))
            span = lambda a: "from %sms to %sms" % (ms(a), ms(a + 0.5e-3))
            up, down = v - amps * (t["ohms"][0] + BEHIND), amps * (t["ohms"][1] + foot)
            # The other winding takes its current from the same supply, now and then, and twice as much for a moment while its diodes let go.
            falls = BEHIND * 0.32 * t["peak"] if t["kind"] else 0.0
            high_side = "%s..%s" % (si(up - falls - 0.005 * v, "V", 5), si(up + 0.003 * v, "V", 5))

            def put(at, first, second):
                return ["at %sms set %s%s.volts %s" % (ms(at), one, n, "3.3V" if on else "0V") for one, on in (("a", first), ("b", second))]

            now = 1e-3
            # The inputs of a phase and an enable are PH and EN.
            steps += put(now, t["ahead"] if phase else True, phase)
            seen = now + t["wake"] + 8e-3
            steps += ["expect volts %sP %s %s" % (u, high_side, span(seen)), "%s %s" % (between(u + "N", down), span(seen))]
            draws = amps + t["awake"]
            now = seen + 1e-3
            if t["kind"]:
                # The other one is held by its limit, whatever the winding would take: what stands behind its coil tells its current.
                x = "x" + n
                a, b, foot2 = around(name, group, part, x, n, 0.15 * t["peak"], winding)
                device, harness = device + a, harness + b
                held = 0.15 * t["peak"] * winding
                steps.append("expect volts %sW %s..%s %s" % (x, si(0.9 * held, "V", 4), si(1.03 * held * (1 + (t["ohms"][1] + foot2) / winding), "V", 4), span(seen)))
            else:
                steps.append("expect current m%s %s..%s %s" % (n, si(0.97 * draws, "A", 4), si(1.03 * draws, "A", 4), span(seen)))
            steps += put(now, not t["ahead"] if phase else False, True)
            seen = now + 9e-3
            steps += ["expect volts %sN %s %s" % (u, high_side, span(seen)), "%s %s" % (between(u + "P", down), span(seen))]
            now = seen + 1e-3
            # Brakes: both at ground, and the current dies.
            steps += put(now, not phase, not phase)
            seen = now + 9e-3
            steps += ["expect volts %s%s -5mV..5mV %s" % (u, one, span(seen)) for one in "PN"] if t["sleep"] or not phase else []
            now = seen + 1e-3
            steps += put(now, False, False) + (["at %sms set s%s.volts 0V" % (ms(now), n)] if t["sleep"] else [])
            seen = now + t["rests"] + 1e-3
            line, many = t["asleep_line"], 2 if t["kind"] else 1
            top = number(line.most) if line.most else 1.2 * t["asleep"]
            # Beside it what the open switches leak.
            leak = 4 * v / 100e6
            steps.append("expect current m%s %s..%s %s" % (n, si(0.8 * many * t["asleep"], "A", 4), si(many * (top * 1.02 + leak), "A", 4), span(seen)))
            last = max(last, seen + 0.5e-3)
    text = "// A winding between the outputs: forward, back, braking and asleep; and one whose current the limit holds.\nuse passive\nuse world/bench-supply\nuse world/bench-parts\nuse %s\n\n" % names[0][1][0].path
    text += "device Test {\n" + "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario drives for %sms {\n" % ms(last) + "".join("    %s\n" % line for line in begin + steps) + "}\n"
    files = {"main.nhl": text}
    name, group = names[0]
    t = group[0].told
    # The capacitor at its supply wants twice the voltage, and the registry has none above 50 V.
    if t["absolute"] and 2.2 * number(t["absolute"]) <= 50:
        high = 1.1 * number(t["absolute"])
        lines, more, _ = around(name, group, group[0], "u", "", 0.45 * t["peak"], high / (0.3 * t["peak"]))
        lines = (["u.MODE -- GND"] if t["mode"] else []) + ["net GND ground", "net MOTOR %s" % si(high, "V", 4), "net V33 3.3V", "net A", "net B", "A -- GND", "B -- GND"] + (["net S", "S -- GND"] if t["sleep"] else []) + (
            ["net VREF"] if t["kind"] else []) + lines
        more += ["m: BenchSupply", "m.P -- MOTOR", "m.N -- GND", "v33: BenchSupply", "v33.P -- V33", "v33.N -- GND"] + (["vref: BenchSupply", "vref.P -- VREF", "vref.N -- GND"] if t["kind"] else [])
        files["wrong/too-high.nhl"] = "// C004\n// A tenth more than its motor supply bears.\nuse passive\nuse world/bench-supply\nuse world/bench-parts\nuse %s\n\ndevice Wrong {\n%s    harness {\n%s    }\n    board { test-points none }\n}\n" % (
            group[0].path, "".join("    %s\n" % line for line in lines), "".join("        %s\n" % line for line in more))
    return files
