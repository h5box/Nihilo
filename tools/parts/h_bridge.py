"""Full bridges for motors with brushes, with a limit for the current or none, on the switches of motor-driver/h-bridge."""

import math
import re
from case import case_name
from package import Part, call, derived_watts, lockout, words
from sheet import Missing, Product, number, plain, si
from transceiver import input_words

GROUP = "motor-driver"
TITLE = "Full bridge"
NEAR = 0.03
# What model/h-bridge/bridge.c knows.
KNOWN = {"VM", "VBB", "VCC", "OUT1", "OUT2", "GND", "PGND", "EP", "IN1", "IN2", "PH", "EN", "NSLEEP", "MODE", "IN1_PH", "IN2_EN", "ISEN", "LSS", "RS", "VREF", "ILIM", "IPROPI", "NFAULT"}
# And model/h-bridge/pair.c, beside VM, GND, VREF, NFAULT and NSLEEP.
PAIRED = {"PGNDA", "PGNDB", "VINT"} | {side + name for side in "AB" for name in ("IN1", "IN2", "OUT1", "OUT2", "ISEN", "IPROPI")}
# Which level of the phase drives from OUT1 to OUT2, and the page of the document that says so: makers have it either way.
FORWARD = {"DRV8838": ("low", 13), "DRV8212": ("high", 14)}
# Volts that the limits of the bench count from.
REFERENCE = 2.0
# K/W from the chip to the board through the pad below, where the document has none: cases of that kind have 2 to 10.
BELOW = {"SO-8": 10.0}
# Ohms of a supply of the bench.
BEHIND = 0.05


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = [name for name, kind, _ in pins if kind != "no-connect"]
    sides = ["A", "B"] if int(p.value("bridges", default=1)) == 2 and "AIN1" in names and "BIN1" in names else [""]
    strange = [name for name in names if name.upper() not in KNOWN | (PAIRED if len(sides) == 2 else set())]
    if strange:
        raise Missing("a model for the pin " + strange[0])
    # Makers have other names for the supply of the motor and for the shunt.
    vm = next((name for name in ("VM", "VBB") if name in names), "VM")
    isen = next((name for name in (sides[0] + "ISEN", "LSS", "RS") if name in names), None)
    mirrors = sides[0] + "IPROPI" in names
    phase = "PH" in names
    mode = "MODE" in names
    ins = ["PH", "EN"] if phase else ["IN1_PH", "IN2_EN"] if mode else [sides[0] + "IN1", sides[0] + "IN2"]
    ahead = p.text("phase_forward") or next((level for name, (level, _) in FORWARD.items() if p.number.startswith(name)), None)
    if (phase or mode) and ahead not in ("low", "high"):
        raise Missing("phase_forward, the level of the phase that drives from OUT1 to OUT2")
    sleep = next((name for name in names if name.upper() == "NSLEEP"), None)
    if int(p.value("bridges", default=1)) != len(sides) or any(name not in names for name in ins + [vm] + [side + out for side in sides for out in ("OUT1", "OUT2")]) or phase and not sleep:
        raise Missing("a model for these names of pins: it knows one bridge with IN1 and IN2, with PH, EN and nSLEEP, or with IN1/PH, IN2/EN and MODE")
    bottom = next((name for name in (isen, "PGND", "GND") if name in names), None)
    grounds = [name for name, kind, _ in pins if kind == "ground"]
    if not grounds or not bottom:
        raise Missing("a ground")
    kind = "ISEN" if isen else "ILIM" if "ILIM" in names else "IPROPI" if mirrors else None
    # A shunt against a voltage inside.
    fixed = kind == "ISEN" and "VREF" not in names and p.lines("limit_constant")
    if kind in ("ISEN", "IPROPI") and "VREF" not in names and not fixed or "VREF" in names and kind is None:
        raise Missing("a model for these pins of a limit of the current")
    if len(sides) == 2 and (kind not in ("ISEN", "IPROPI") or fixed or "NFAULT" not in [name.upper() for name in names]):
        raise Missing("a model for two bridges without a limit against VREF at each, or without a pin that tells of a fault")
    supply = "VCC" if "VCC" in names else vm
    spans = {}
    for name in dict.fromkeys((vm, supply)):
        low, top, page = p.limit("operating", name)
        if not low or not top:
            raise Missing("limits operating " + name)
        spans[name] = (low, top, page)
    peak = p.limit("peak-amps")[1] or p.limit("amps")[1]
    if not peak:
        raise Missing("limits peak-amps")
    part = Part(p, "other", "%s, %s for %s%s at %s%s, %s" % (p.number, "two full bridges" if len(sides) == 2 else "full bridge", "peaks of " if p.limit("peak-amps")[1] else "", words(peak), words(spans[vm][1]), ", with a limit of the current" if kind else "", case_name(p)))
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
    if fixed:
        factor = p.need("limit_constant")
        params.append(("limit_constant", "voltage", si(factor, "V")))
    elif kind == "ISEN":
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
            text = " supply %s" % vm + text
        if name in spans:
            low, top, page = spans[name]
            part.limits.append(("operating", name, low, top, page))
            most = [number(line.most) for line in p.lines("supply_current") if line.most] if name == vm else []
            text = ("draws %s " % si(max(most), "A") if most else "") + "operating %s..%s" % (low, top) + text
        elif what == "input":
            del part.limits[len(part.limits) - text.count(" absolute") - text.count(" over-supply"):]
            text = input_words(p, part, name, supply, (number(spans[supply][0]), number(spans[supply][1])), {name: "down"})
            if supply == vm:
                # Its levels are volts, and no motor supply belongs at an input.
                text = text.replace("supply %s " % vm, "")
        elif name in ("VREF", "ILIM", isen) or name in [side + one for side in sides for one in ("ISEN", "IPROPI")]:
            text += " required"
        elif name.upper() == "NFAULT":
            line = (p.lines("fault_low") or [None])[0]
            if not line or line.condition.get("isink", "-") == "-":
                raise Missing("fault_low with its isink")
            text += " drive " + si(number(line.most or line.typical) / number(line.condition["isink"]), "ohm")
            most, page = p.limit("max", name)[1:]
            if most:
                text += " max " + most
                part.limits.append(("max", name, "", most, page))
        part.pin(name, what, pads, text)
    if phase or mode:
        part.notes.append("%s %s drives from OUT1 to OUT2, and the other level the other way round." % (ins[0], ahead))
    if mode:
        part.notes.append("Left out: two half bridges, for which MODE stays open. Low it has two inputs, high a phase and an enable.")
    if kind == "ILIM":
        part.notes.append("The resistor from ILIM to ground sets the limit: %s over its ohms." % words(si(factor, "V")))
    elif fixed:
        part.notes.append("The current stops growing when the voltage at %s is %s." % (isen, words(si(factor, "V"))))
    elif kind == "ISEN":
        part.notes.append("The current stops growing when the voltage at %s is VREF over %s." % (" or ".join(side + isen[len(sides[0]):] for side in sides), plain(factor)))
    elif kind:
        part.notes.append("The current stops growing when the voltage at %s, %s of the current through a resistor to ground, reaches VREF." % (" or ".join(side + "IPROPI" for side in sides), words(si(factor, "A", 4) + "/A")))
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
    for side in sides:
        foot = bottom if len(sides) == 1 else side + "ISEN" if kind == "ISEN" else "GND"
        for i in ("1", "2"):
            one, out = side.lower() + i, side + "OUT" + i
            part.model += ["switch h%s %s %s ron high_ohms roff 100Mohm" % (one, vm, out), "switch l%s %s %s ron low_ohms roff 100Mohm" % (one, out, foot),
                           "diode dh%s %s %s is 1e-12A rs %s" % (one, out, vm, si(series, "ohm")), "diode dl%s %s %s is 1e-12A rs %s" % (one, foot, out, si(series, "ohm"))]
    if kind == "ILIM":
        part.model.append("supply ilim ILIM %s volts 1V ohms 10kohm" % grounds[0])
    if kind == "IPROPI":
        part.model += ["load mirror%s VM %sIPROPI amps 0A" % ("_" + side.lower() if side else "", side) for side in sides]
    inside = next((name for name, what, _ in pins if what == "power-out"), None)
    if inside:
        volts = p.value("inner_voltage")
        if not volts:
            raise Missing("inner_voltage, what it makes at " + inside)
        part.extra.append("param inside voltage %s" % si(volts, "V"))
        part.model.append("supply inside %s GND volts 0V ohms 100ohm" % inside)
        part.estimate("The 100 ohm behind %s are an estimate." % inside)
        cap = p.lines("inner_capacitor")
        if not cap:
            raise Missing("inner_capacitor, what hangs at " + inside)
        part.needs.append("need decoupling %s %s within 4mm" % (inside, part.capacitor(cap[0].typical or cap[0].least)))
    begins, stops = lockout(part, number(spans[supply][0]))
    part.behavior = ['behavior "model/h-bridge/%s" { symbol %s; supply %s on %s off %s }' % (*(("pair.c", "h_bridge_pair_model") if len(sides) == 2 else ("bridge.c", "h_bridge_model")), supply, si(begins, "V"), si(min(stops, 0.99 * begins), "V"))]
    if p.value("shutdown_temperature", ("typical", "least", "most")):
        part.notes.append("Left out: that it switches off at %s C." % plain(p.value("shutdown_temperature", ("typical", "least", "most"))))
    part.rate_as_read("amps", "peak-amps", "theta-ja", "junction", "ambient", "esd-hbm")
    watts = p.high("watts")
    if "theta-ja" not in part.ratings:
        if not watts:
            raise Missing("limits theta-ja")
        # On the maker's board, at 25 C.
        part.ratings["theta-ja"] = part.atom("theta_ja", si((p.high("junction") - 25) / watts, "C/W", 3))
        part.notes.append("How warm it gets follows from the %s W that the document lets it lose at 25 C." % plain(watts))
    derived_watts(part)
    part.to_board("theta_jc_bottom", "theta_jb")
    flat = re.sub("^(SOICN?|H?SOP|ESOP)-?8.*", "SO-8", p.case_name)
    if "EP" in [one[0] for one in part.table] and "theta-jb" not in part.ratings and flat in BELOW:
        part.ratings["theta-jb"] = part.atom("theta_jb", "%sC/W" % plain(BELOW[flat]))
        part.estimate("How well the pad below takes the heat is an estimate, %s K for each watt: the document has no number for it." % plain(BELOW[flat]))
    part.draw([one[0] for one in part.table])
    low, top = (number(one) for one in spans[vm][:2])
    volts = next((one for one in (12.0, 5.0, 24.0) if 1.1 * low <= one <= 0.95 * top), None)
    if volts is None:
        raise Missing("a bench for a motor supply that is not 12, 5 or 24 V")
    fault = next((name for name in names if name.upper() == "NFAULT"), None)
    if fault:
        part.notes.append("Left out: that %s is low as well while its supply is too low or the chip too hot." % fault)
    part.told = dict(bears=bool(p.limit("peak-amps")[1]), sides=sides, inside=inside and (inside, cap[0].typical or cap[0].least), vm=vm, pin=isen if kind == "ISEN" else sides[0] + kind if kind == "IPROPI" else kind, retry=number(dict((a, c) for a, _, c in params)["retry"]), fixed=bool(fixed), fault=fault, grounds=grounds, ins=ins, phase=phase, ahead=ahead == "high", mode=mode, sleep=sleep, kind=kind, factor=factor, volts=volts, vcc=supply == "VCC", peak=number(peak), ohms=ohms, awake=awake, asleep=asleep,
                     asleep_line=p.lines("sleep_current")[0], wake=number(dict((a, c) for a, _, c in params)["wake"]), rests=rests, absolute=p.limit("absolute", vm)[1])
    return part


def around(name, group, part, u, n, limit, winding):
    """One bridge with a winding between its outputs, and its limit at so many amperes."""
    t = part.told
    a = t["sides"][0]
    device = ["%s: %s" % (u, call(name, group, part)), "%s.%s -- MOTOR%s" % (u, t["vm"], n)] + ["%s.%s -- GND" % (u, one) for one in t["grounds"]] + (["%s.VCC -- V33" % u] if t["vcc"] else [])
    device += ["%s.%s -- A%s" % (u, t["ins"][0], n), "%s.%s -- B%s" % (u, t["ins"][1], n)] + (["%s.%s -- S%s" % (u, t["sleep"], n)] if t["sleep"] else [])
    if t["fault"]:
        device += ["net %sF" % u, "%s.%s -- %sF -- up_%s: Res(10k) -- V33" % (u, t["fault"], u, u)]
    device += ["net %sP" % u, "net %sN" % u, "net %sW" % u, "%s.%sOUT1 -- %sP" % (u, a, u), "%s.%sOUT2 -- %sN" % (u, a, u)]
    if t["inside"]:
        device.append("%s.%s -- c_%s: Cap(%s) -- GND" % (u, t["inside"][0], u, t["inside"][1]))
    # A millisecond, forty times the pause of a limit, so that the current hardly falls in it.
    harness = ["coil_%s: BenchCoil(%s, ohms: 1mohm)" % (u, si(winding * 1e-3, "H")), "coil_%s.A -- %sP" % (u, u), "coil_%s.B -- %sW" % (u, u),
               "ohms_%s: BenchOhms(%s)" % (u, si(winding, "ohm", 4)), "ohms_%s.A -- %sW" % (u, u), "ohms_%s.B -- %sN" % (u, u)]
    sense = {"ISEN": t["factor"] / limit if t["fixed"] else REFERENCE / (t["factor"] or 1) / limit, "IPROPI": REFERENCE / (t["factor"] or 1) / limit, "ILIM": (t["factor"] or 1) / limit}.get(t["kind"])
    if sense:
        device += ["net %sR" % u, "%s.%s -- %sR" % (u, t["pin"], u)] + (["%s.VREF -- VREF" % u] if t["kind"] != "ILIM" and not t["fixed"] else [])
        harness += ["sense_%s: BenchOhms(%s)" % (u, si(sense, "ohm", 4)), "sense_%s.A -- %sR" % (u, u), "sense_%s.B -- GND" % u]
    return device, harness, sense if t["kind"] == "ISEN" else 0.0


def second(t, u):
    """The other bridge of a pair, which has nothing to do."""
    return ["%s.%s%s -- GND" % (u, side, one) for side in t["sides"][1:] for one in ("IN1", "IN2", t["kind"])]


def beside(t, u, x, n, limit, winding):
    """The other bridge of a pair at the same inputs, with a winding and a limit of its own."""
    b, sense = t["sides"][1], REFERENCE / t["factor"] / limit
    device = ["net %s%s" % (x, one) for one in "PNWR"] + ["%s.%sIN1 -- A%s" % (u, b, n), "%s.%sIN2 -- B%s" % (u, b, n), "%s.%sOUT1 -- %sP" % (u, b, x), "%s.%sOUT2 -- %sN" % (u, b, x), "%s.%s%s -- %sR" % (u, b, t["kind"], x)]
    harness = ["coil_%s: BenchCoil(%s, ohms: 1mohm)" % (x, si(winding * 1e-3, "H")), "coil_%s.A -- %sP" % (x, x), "coil_%s.B -- %sW" % (x, x), "ohms_%s: BenchOhms(%s)" % (x, si(winding, "ohm", 4)), "ohms_%s.A -- %sW" % (x, x),
               "ohms_%s.B -- %sN" % (x, x), "sense_%s: BenchOhms(%s)" % (x, si(sense, "ohm", 4)), "sense_%s.A -- %sR" % (x, x), "sense_%s.B -- GND" % x]
    return device, harness, sense if t["kind"] == "ISEN" else 0.0


def shorted(name, group):
    """Its first output meets ground for longer than it bears: both let go, and the pin says so until it tries again."""
    t = group[0].told
    lines, more, _ = around(name, group, group[0], "u", "", 0.45 * t["peak"], t["volts"] / (0.3 * t["peak"]))
    lines += second(t, "u")
    nets = {"MOTOR": si(t["volts"], "V"), "V33": "3.3V", "A": "", "B": "", **({"S": ""} if t["sleep"] else {}), **({"VREF": ""} if t["kind"] and not t["fixed"] else {})}
    device = ["net GND ground"] + [("net %s %s" % one).strip() for one in nets.items()] + lines
    harness = more + [line for net in nets for line in ("s%s: BenchSupply" % net, "s%s.P -- %s" % (net, net), "s%s.N -- GND" % net)]
    harness += ["short: BenchLoad", "short.P -- uP", "short.N -- GND"]
    levels = {"MOTOR": t["volts"], "V33": 3.3, "S": 3.3, "VREF": REFERENCE, "A": 3.3 if t["ahead"] or not t["phase"] else 0.0, "B": 3.3 if t["phase"] else 0.0}
    hurt = t["wake"] + 2e-3
    ms = lambda seconds: plain(seconds * 1e3, 7)
    steps = ["set s%s.volts %s" % (net, si(levels[net], "V")) for net in nets]
    steps += ["at %sms set short.shorted 1" % ms(hurt), "at %sms set short.shorted 0" % ms(hurt + 0.2e-3), "expect volts uF 3.2V.. from 1ms to %sms" % ms(hurt),
              "expect volts uF ..200mV from %sms to %sms" % (ms(hurt + 0.05e-3), ms(hurt + 0.9 * t["retry"])), "expect volts uF 3.2V.. from %sms" % ms(hurt + 1.2 * t["retry"] + 0.2e-3)]
    return "// S003\n// A short to ground takes more than the bridge may carry. It lets go, and its pin is low until it tries again.\nuse passive\nuse world/bench-load\nuse world/bench-supply\nuse world/bench-parts\nuse %s\n\ndevice Wrong {\n%s    harness {\n%s    }\n    board { test-points none }\n}\n\nscenario shorted for %sms {\n%s}\n" % (
        group[0].path, "".join("    %s\n" % line for line in device), "".join("        %s\n" % line for line in harness), ms(hurt + 2 * t["retry"] + 0.5e-3), "".join("    %s\n" % line for line in steps))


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
                a, b, foot2 = beside(t, u, x, n, 0.15 * t["peak"], winding) if len(t["sides"]) == 2 else around(name, group, part, x, n, 0.15 * t["peak"], winding)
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
            line, many = t["asleep_line"], 2 if t["kind"] and len(t["sides"]) == 1 else 1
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
        lines += second(t, "u")
        lines = (["u.MODE -- GND"] if t["mode"] else []) + ["net GND ground", "net MOTOR %s" % si(high, "V", 4), "net V33 3.3V", "net A", "net B", "A -- GND", "B -- GND"] + (["net S", "S -- GND"] if t["sleep"] else []) + (
            ["net VREF"] if t["kind"] else []) + lines
        more += ["m: BenchSupply", "m.P -- MOTOR", "m.N -- GND", "v33: BenchSupply", "v33.P -- V33", "v33.N -- GND"] + (["vref: BenchSupply", "vref.P -- VREF", "vref.N -- GND"] if t["kind"] else [])
        files["wrong/too-high.nhl"] = "// C004\n// A tenth more than its motor supply bears.\nuse passive\nuse world/bench-supply\nuse world/bench-parts\nuse %s\n\ndevice Wrong {\n%s    harness {\n%s    }\n    board { test-points none }\n}\n" % (
            group[0].path, "".join("    %s\n" % line for line in lines), "".join("        %s\n" % line for line in more))
    if t["fault"] and not t["mode"] and t["bears"]:
        files["wrong/shorted.nhl"] = shorted(name, group)
    return files
