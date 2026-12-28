"""Transceivers for RS-232: a charge pump makes the volts of the line, and every way is upside down."""

from case import case_name
from package import Part, call, words
from sheet import Missing, Product, number, plain, si
from transceiver import Of, input_words, nominal, starts, supply_of

GROUP = "comms"
TITLE = "RS-232 transceiver"
LINE = 3e3  # ohm: the heaviest load that the standard has, and that of the tables
# What a pull-down may take from a pump capacitor within the 100 us until the model looks: a tenth.
LOOKS = 100e-6 / 0.1
SIGNALS = (("T1IN", "T1OUT", "R1IN", "R1OUT"), ("T2IN", "T2OUT", "R2IN", "R2OUT")), (("DIN1", "DOUT1", "RIN1", "ROUT1"), ("DIN2", "DOUT2", "RIN2", "ROUT2")), (("DIN", "DOUT", "RIN", "ROUT"),)
SLEEPS = ("nEN", "FORCEON", "nFORCEOFF", "nINVALID")


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = [name for name, _, _ in pins]
    ways = next((ways for ways in SIGNALS if ways[0][0] in names), None)
    if not ways or any(name not in names for way in ways for name in way):
        raise Missing("a model for these names of pins: it knows T1IN T1OUT R1IN R1OUT, DIN1 DOUT1 RIN1 ROUT1, and the same with 2, or DIN DOUT RIN ROUT")
    if p.need("drivers") != len(ways) or p.need("receivers") != len(ways):
        raise Missing("as many drivers and receivers as pins.csv has")
    sleeps = [name for name in SLEEPS if name in names]
    if sleeps and len(sleeps) < len(SLEEPS):
        raise Missing("a model for %s alone: it knows %s together" % (" and ".join(sleeps), ", ".join(SLEEPS)))
    up, down = next(((a, b) for a, b in (("VP", "VN"), ("VSP", "VSN")) if a in names and b in names), (None, None))
    strange = set(names) - {name for way in ways for name in way} - set(SLEEPS) - {"C1P", "C1N", "C2P", "C2N", up, down, "VCC", "GND"}
    if strange or not up:
        raise Missing("a model for the pin " + (sorted(strange)[0] if strange else "of the volts that the pump makes"))
    least, top, page, span = supply_of(p, "VCC")
    volts, rate, swing = nominal(span), p.need("data_rate"), p.need("driver_swing")
    part = Part(p, "logic", "%s, RS-232, %s, up to %s kbit/s, %s to %s, %s" % (
        p.number, "one driver and one receiver" if len(ways) == 1 else "%s drivers and %s receivers" % (("two",) * 2), plain(rate / 1e3), words(least), words(top), case_name(p)))
    part.uses = ["passive", "model/rs232"]
    pumped = p.value("pump_volts")
    if not pumped:
        pumped = swing + 0.1
        part.estimate("What its pump makes, 0.1 V more than a driver leaves at 3 kohm, is an estimate.")
    inside, most = LINE * (pumped / swing - 1), p.need("driver_short")
    slew = p.value("driver_slew")
    if not slew:
        slew = 30e6
        part.notes.append("An edge on the line has the 30 V/us that the standard allows at most.")
    receive = p.value("delay_receive")
    if not receive:
        raise Missing("delay_receive")
    rests = p.need("supply_current")
    part.estimate("That a driver takes 1 us and the pump 100 us until the line has its volts, and the 100 ohm of the outputs to the controller, are estimates.")
    flies = p.need("pump_capacitor")
    middle = (p.need("receiver_rise") + p.need("receiver_fall")) / 2
    params = [("send", "time", "1us"), ("receive", "time", si(receive, "s")), ("quiet", "current", si(rests, "A")), ("pumped", "voltage", si(pumped, "V")),
              ("middle", "voltage", si(middle, "V")), ("flies", "capacitance", si(flies, "F"))]
    if sleeps:
        params.append(("sleeps", "current", si(p.need("shutdown_current"), "A")))
    part.extra += ["param %s %s %s" % one for one in params]
    lines = {way[2] for way in ways}
    for name, kind, pads in pins:
        if name == "VCC":
            current = next((number(one.most) for one in p.lines("supply_current") if one.most), rests)
            part.limits.append(("operating", name, least, top, page))
            text = "draws %s operating %s..%s" % (si(current, "A"), least, top) + part.absolute(name)
        elif name in lines:
            rise, fall = next((one.most for one in p.lines("receiver_rise") if one.most), None), next((one.least for one in p.lines("receiver_fall") if one.least), None)
            if not rise or not fall:
                raise Missing("the highest receiver_rise and the lowest receiver_fall")
            text = "supply VCC vih %s vil %s" % (rise, fall) + part.absolute(name)
        elif kind == "input":
            text = input_words(p, part, name, "VCC", span, {name: Of(p, name).text("input_pull")})
        elif kind == "output":
            text = "supply VCC drive 100ohm" + (" max " + p.limit("max", name)[1] if p.limit("max", name)[1] else "") + part.absolute(name)
            if p.limit("max", name)[1]:
                part.limits.append(("max", name, "", p.limit("max", name)[1], p.limit("max", name)[2]))
        elif kind == "ground":
            text = ""
        elif name in {way[1] for way in ways} and Of(p, name).text("counts_from", default="-") != "-":
            # So far beyond what the pump makes, for which the document has a limit of its own.
            beyond, low, high = p.limit("over-supply", name, top=True)[1], p.limit("absolute", down)[0], p.limit("absolute", up)[1]
            if not beyond or not low or not high:
                raise Missing("limits over-supply %s, and absolute of %s and %s" % (name, up, down))
            text = "absolute %s..%s" % (si(number(low) - number(beyond), "V", 4), si(number(high) + number(beyond), "V", 4))
            part.limits.append(("absolute", name, "", "", "-"))
        elif name == down and p.limit("absolute", down)[1] and number(p.limit("absolute", down)[1]) < 0:
            low, high, at = p.limit("absolute", down)
            part.limits.append(("absolute", name, low, "", at))
            text = "absolute %s.." % low
            part.notes.append("%s may have %s at most, which only a pump that runs keeps: without a supply it is at 0 V, so that end stands here alone." % (name, words(high)))
        else:
            text = part.absolute(name)
        part.pin(name, "ground" if kind == "ground" else kind, pads, text.strip())
    farads = si(flies, "F")
    part.needs = ["need decoupling VCC 100nF within 5mm"] + ["need decoupling %s %s within 5mm" % (name, farads) for name in (up, down, "C1P to C1N", "C2P to C2N")]
    held = next((one.condition.get("vcc") for one in p.lines("pump_capacitor") if one.condition.get("vcc", "-") != "-"), None)
    if held and number(held.split("..")[-1]) < span[1]:
        part.notes.append("Its document has the capacitors of the pump, %s each, for a supply of %s. For a higher one it wants others: read them there." % (words(farads), words(held.replace("..", " to "))))
    part.extra += ["port %s uart { tx %s; rx %s }" % (port, way[0], way[3]) for port, way in zip(("one", "two"), ways[:1])]
    part.model = ["supply up %s GND volts 0V ohms 1ohm" % up, "supply down %s GND volts 0V ohms 1ohm" % down]
    for i, way in enumerate(ways, 1):
        part.model += ["supply want%d w%d GND volts 0V ohms 100ohm" % (i, i),
                       "opamp send%d w%d %s %s %s %s gbw 100MHz slew %s ohms %s amps %s" % (i, i, way[1], way[1], up, down, plain(slew), si(inside, "ohm"), si(most, "A")),
                       "resistor in%d %s GND ohms %s" % (i, way[2], si(p.need("receiver_ohms"), "ohm"))]
    pull = si(LOOKS / flies, "ohm")
    part.model += ["supply push1 C1P GND volts 0V ohms 10ohm", "supply push2 C2P GND volts 0V ohms 10ohm", "resistor pull1 C1N GND ohms " + pull, "resistor pull2 C2N GND ohms " + pull]
    part.behavior = ['behavior "model/rs232/rs232.c" { symbol rs232_model; %s }' % starts(p, part, "VCC", span)]
    part.notes.append("The volts of its pump do not follow the supply. Left out: their ripple, and that a driver without supply%s lets go of its line: here it holds it at ground." % (" or asleep" if sleeps else ""))
    if sleeps:
        part.notes.append("With FORCEON low it sleeps once no line has had more than 0.3 V for 30 us, and wakes at 2.7 V, both within 10 us; nFORCEOFF low sends it to sleep at once.")
    part.rate_as_read("watts", "theta-ja", "junction", "ambient", "esd-hbm", "esd-bus")
    part.to_board("theta_jb")
    part.draw([one[0] for one in part.table])
    part.told = dict(ways=ways, volts=volts, rate=int(min(rate, 115200)), swing=swing, sleeps=bool(sleeps), pumps=(up, down), flies=farads, rests=rests, off=p.value("shutdown_current"), inside=inside, pumped=pumped, ohms=p.need("receiver_ohms"))
    return part


def frame(first, volts, device, harness):
    return "use passive\nuse world/bench-supply\nuse world/serial-node\nuse %s\n\ndevice %%s {\n    net V%s %s\n    net GND ground\n" % (first.path, plain(volts).replace(".", ""), si(volts, "V")) + "".join(
        "    %s\n" % one for one in device) + "    harness {\n" + "".join("        %s\n" % one for one in harness) + "    }\n    board { test-points none }\n}\n"


def bench(names):
    """Each driver into its own receiver at the load of the standard: characters, levels, and the sleep of those that have one."""
    first = names[0][1][0]
    t = first.told
    rail = "V" + plain(t["volts"]).replace(".", "")
    device, harness, talks, rest = [], ["s: BenchSupply", "s.P -- " + rail, "s.N -- GND"], ["at 0s set s.volts " + si(t["volts"], "V")], []
    # The load beside the resistance of the receiver.
    beside = 1 / (1 / LINE - 1 / t["ohms"])
    low = "%s..%s" % (si(-1.02 * t["swing"], "V", 4), si(-0.98 * t["swing"], "V", 4))
    count = 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            n = "%d%d" % (g + 1, i + 1)
            device += ["u%s: %s" % (n, call(name, group, part)), "u%s.VCC -- %s" % (n, rail), "u%s.GND -- GND" % n]
            for k, way in enumerate(t["ways"], 1):
                line, node = "LINE%s%d" % (n, k), "n%s%d" % (n, k)
                device += ["net " + line, "u%s.%s -- %s" % (n, way[1], line), "u%s.%s -- %s" % (n, way[2], line), "%s -- load%s%d: Res(%s) -- GND" % (line, n, k, si(beside, "ohm"))]
                harness += ["%s: SerialNode(%dbaud, volts: %s)" % (node, t["rate"], si(t["volts"], "V")), node + ".GND -- GND", "u%s.%s -- %s.TX" % (n, way[0], node), "u%s.%s -- %s.RX" % (n, way[3], node)]
                talks += ['at 2ms send %s "over%d"' % (node, k), 'expect %s "over%d" by 4ms' % (node, k), 'expect %s never "?"' % node, "expect volts %s %s from 1ms to 1.9ms" % (line, low)]
                count += 1
            if t["sleeps"]:
                for pin, net in (("nEN", "EN"), ("FORCEON", "ON"), ("nFORCEOFF", "OFF"), ("nINVALID", "INVALID")):
                    device += ["net %s%s" % (net, n), "u%s.%s -- %s%s" % (n, pin, net, n)]
                    if net != "INVALID":
                        harness += ["%s%s: BenchSupply" % (net.lower(), n), "%s%s.P -- %s%s" % (net.lower(), n, net, n), "%s%s.N -- GND" % (net.lower(), n)]
                high, line = si(t["volts"], "V"), "LINE%s1" % n
                talks += ["set en%s.volts 0V" % n, "set on%s.volts %s" % (n, high), "set off%s.volts %s" % (n, high)]
                rest += ["set en%s.volts 0V" % n, "set on%s.volts %s" % (n, high), "set off%s.volts %s" % (n, high),
                         # Its own line keeps it awake.
                         "at 1ms set on%s.volts 0V" % n, "expect volts %s %s from 1ms to 1.99ms" % (line, low), "expect volts INVALID%s %s.. from 1ms to 1.99ms" % (n, si(0.95 * t["volts"], "V")),
                         "at 2ms set off%s.volts 0V" % n, "expect volts %s -0.1V..0.1V from 2.2ms to 3.99ms" % line, "expect volts INVALID%s ..0.1V from 2.2ms to 3.99ms" % n,
                         # Nothing on the line wakes it any more.
                         "at 3ms set off%s.volts %s" % (n, high),
                         "at 4ms set on%s.volts %s" % (n, high), "expect volts %s %s from 4.3ms to 5ms" % (line, low)]
    text = "// Each driver into its own receiver, at the 3 kohm that the standard allows at most: characters, and the volts at rest.\n" + frame(first, t["volts"], device, harness) % "Test"
    text += "\nscenario talks for 5ms {\n" + "".join("    %s\n" % one for one in talks) + "}\n"
    if rest:
        rest.append("expect current s ..%s from 2.5ms to 2.99ms" % si(count * (2 * t["off"] + 2e-6) + 1e-4, "A"))
        text += "\n// Asleep and awake again.\nscenario sleeps for 5ms {\n    at 0s set s.volts %s\n" % si(t["volts"], "V") + "".join("    %s\n" % one for one in rest) + "}\n"
    device, harness = ["net LINE", "u: " + call(names[0][0], names[0][1], first), "u.VCC -- " + rail, "u.GND -- GND", "u.C2N -- GND"], ["s: BenchSupply", "s.P -- " + rail, "s.N -- GND"]
    for k, way in enumerate(t["ways"]):
        device += ["u.%s -- GND" % way[0], "u.%s -- %s" % (way[1], "LINE" if k == 0 else "LINE2")] + (["u.%s -- LINE" % way[2]] if k == 0 else ["net LINE2", "u.%s -- LINE2" % way[2]]) + ["u.%s -- tp%d: TestPoint" % (way[3], k)]
    if t["sleeps"]:
        device += ["u.nEN -- GND", "u.FORCEON -- " + rail, "u.nFORCEOFF -- " + rail, "u.nINVALID -- tpi: TestPoint"]
    wrong = "// S002\n// C2N is taken for a pin of ground: the pump makes nothing, and the line stays at 0 V.\n" + frame(first, t["volts"], device, harness) % "Wrong"
    return {"main.nhl": text, "wrong/pump-at-ground.nhl": wrong + "\nscenario on for 5ms {\n    at 0s set s.volts %s\n}\n" % si(t["volts"], "V")}
