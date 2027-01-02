"""Transceivers for CAN and RS-485 with the pins and the C of comms/can and comms/rs485."""

from case import case_name
from logic import level, line_through, points
from package import Part, call, derived_watts, words, assumed_theta
from sheet import Missing, Product, number, plain, si

GROUP = "comms"
NEAR = 0.1
# Which way the model holds an open pin.
CAN_PULLS = {"TXD": "up", "D": "up", "STB": "up", "S": "down", "SHDN": "down"}
CAN_MODES = ("STB", "S", "SHDN", "RS")
PAIR_PULLS = {"DE": "down", "RE": "up"}
# The pins that the C knows.
CAN_NAMES = ("TXD", "RXD", "D", "R", "VCC", "VIO", "CANH", "CANL", "STB", "S", "SHDN", "RS")
PAIR_NAMES = ("DI", "RO", "D", "R", "RE", "DE", "A", "B", "VCC")


def own_numbers(p, *items):
    """One that is faster or slower than the first of its table, or rests in another way, has other delays or currents as well.
    Readers who saw them wrote lines for its number; without any the numbers of the first would stand for it."""
    for item in items:
        if item in p.differs and not any(row["part"] == p.number and row["item"] != item for row in p.of("values")):
            raise Missing("numbers of its own for %s, which has %s=%s" % (p.number, item, p.differs[item]))


def middle(p, item):
    """The typical number, else half way between its ends; None if the document has one end or none."""
    line = (p.lines(item) or [None])[0]
    if not line:
        return None
    return number(line.typical) if line.typical else (number(line.least) + number(line.most)) / 2 if line.least and line.most else None


def expected(p, part, item, what, scale="s"):
    """The same; the highest number, and a sentence about it, where the document has no other."""
    value = middle(p, item)
    if value is None:
        line = (p.lines(item) or [None])[0]
        if not line:
            return None
        value = number(line.most or line.least)
        part.notes.append("The document has the %s %s only, and so has the model: %s." % ("highest" if line.most else "lowest", what, words(si(value, scale))))
    return value


class Of(Product):
    """The lines of an item that hold for one pin."""

    def __init__(self, p, pin):
        self.p, self.pin = p, pin

    def lines(self, item):
        found = self.p.lines(item)
        wanted = {self.pin, self.p.named(self.p.raw.get(self.pin, self.pin))}
        own = [one for one in found if wanted & {self.p.named(name) for name in [one.condition.get("pin", "-")] + one.condition.get("pin", "-").split("/")}]
        return own or [one for one in found if one.condition.get("pin", "-") == "-"]


def input_words(p, part, name, supply, span, pulls):
    own = Of(p, name)
    high = points(own, ["input_high"], "least", span) or points(own, ["input_rise"], "most", span)
    low = points(own, ["input_low"], "most", span) or points(own, ["input_fall"], "least", span)
    if not high or not low:
        raise Missing("input_high and input_low of " + name)
    text = "supply %s %s %s" % (supply, level("vih", line_through(high, True)), level("vil", line_through(low, False)))
    ohms, way = own.value("input_ohms"), own.text("input_pull")
    if way and name in pulls and way != pulls[name]:
        raise Missing("a model whose pin %s is pulled %s" % (name, way))
    if way and not ohms:
        # The current of the source inside, at half of the supply.
        amps = own.value("input_current", ("typical", "most"))
        ohms = span[1] / 2 / amps if amps else None
    text += " pull " + si(ohms, "ohm") if way and ohms else " required"
    return text + part.absolute(name)


def supply_of(p, name):
    least, top, page = p.limit("operating", name)
    if not least or not top:
        raise Missing("limits operating " + name)
    return least, top, page, (number(least), number(top))


def nominal(span):
    """What a board gives a supply with this range."""
    found = [volts for volts in (5.0, 3.3) if span[0] <= volts <= span[1]]
    if not found:
        raise Missing("a bench for a supply that takes neither 5 V nor 3.3 V")
    return found[0]


def starts(p, part, vcc, span):
    off = middle(p, "lockout")
    if off is None:
        off = 0.85 * span[0]
        part.estimate("Below which supply it stops is an estimate, 15 % under the lowest that it is made for.")
    return "supply %s on %s off %s" % (vcc, si(min(1.04 * off, 0.99 * span[0]), "V"), si(off, "V"))


def finish(p, part, pins, told):
    derived_watts(part)
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm", "esd-bus")
    assumed_theta(part)
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja")
    part.to_board("theta_jc_bottom", "theta_jb")
    part.draw([line[0] for line in part.table])
    part.told = told
    return part


def carried(p, part, name):
    _, high, page = p.limit("max", name)
    if high:
        part.limits.append(("max", name, "", high, page))
    return " max " + high if high else ""


def build_can(sheet, row):
    p = Product(sheet, row)
    pins, called = p.called(p.pins(CAN_NAMES), VCC=("VDD",), RS=("Rs",), STB=("STBY",))
    names = [name for name, kind, _ in pins if kind != "no-connect"]
    tx, rx = ("TXD", "RXD") if "TXD" in names else ("D", "R")
    ground = [name for name, kind, _ in pins if kind == "ground"]
    if any(name not in names for name in (tx, rx, "VCC", "CANH", "CANL")) or not ground:
        raise Missing("a model for these names of pins: it knows TXD RXD or D R, VCC, VIO, CANH, CANL, STB, S, SHDN, RS")
    modes = [name for name in names if name in CAN_MODES]
    beside = [name for name, kind, _ in pins if kind == "analog" and name not in ("CANH", "CANL") or name == "VREF"]
    # The pins decide which modes it has; where the table names one, there has to be a pin for it.
    if p.text("modes", default="none") != "none" and not modes:
        raise Missing("the pin by which it goes to its mode " + p.text("modes"))
    strange = set(names) - {tx, rx, "VCC", "VIO", "VRXD", "FAULT", "CANH", "CANL"} - set(modes) - set(ground) - set(beside)
    if strange:
        raise Missing("a model for the pin " + sorted(strange)[0])
    least, top, page, span = supply_of(p, "VCC")
    io, io_span = ("VIO", supply_of(p, "VIO")[3]) if "VIO" in names else ("VCC", span)
    volts, gnd = nominal(span), ground[0]
    own_numbers(p, "data_rate", "modes")
    rate = p.need("data_rate")
    part = Part(p, "logic", "%s, CAN%s up to %s Mbit/s, %s to %s%s, %s" % (
        p.number, " FD" if rate > 1e6 else "", plain(rate / 1e6), words(least), words(top), ", VIO" if io == "VIO" else "", case_name(p)))
    part.uses = ["passive", "comms/can"]
    part.notes += called

    def delay(ends, half):
        found = [expected(p, part, item, "delay") for item in ends if p.lines(item)]
        if found:
            return sum(found) / len(found)
        loop = expected(p, part, "loop_delay", "delay from TXD to RXD")
        if loop is None:
            raise Missing("%s or loop_delay" % ends[0])
        part.estimate("The document has the way from TXD to RXD alone: half of it for either direction is an estimate.")
        return loop / 2

    send = delay(("delay_dominant", "delay_recessive"), True)
    receive = delay(("delay_receive_dominant", "delay_receive_recessive"), True)
    limit = expected(p, part, "dominant_timeout", "time after which it lets go of a bus that TXD holds")
    if limit is None:
        limit = 0
        part.notes.append("The document promises no time after which it lets go of a bus that TXD holds.")
    rests, waits = expected(p, part, "current_recessive", "current with a bus at rest", "A"), expected(p, part, "current_standby", "current in standby", "A")
    if rests is None:
        raise Missing("current_recessive")
    if waits is None:
        waits = rests
        if modes:
            part.estimate("What it draws in its other mode is an estimate, as much as in normal mode.")
    asleep = min(waits, 5e-6)
    params = [("send", "time", si(send, "s")), ("receive", "time", si(receive, "s")), ("timeout", "time", si(limit, "s")), ("turn", "time", "10us"),
              ("amps_off", "current", si(asleep, "A")), ("amps_standby", "current", si(waits, "A")), ("amps_silent", "current", si(waits if "S" in modes else rests, "A")),
              ("amps_normal", "current", si(rests, "A"))]
    part.estimate("That it takes 10 us to change its mode, and that it draws %s while it is off, are estimates." % words(si(asleep, "A")))
    apart = p.limit("over-supply", "CANH", top=True)[1]
    if apart:
        params.append(("apart", "voltage", apart))
    if io == "VIO":
        params += [("io_on", "voltage", si(0.8 * io_span[0], "V")), ("io_standby", "current", "0uA"), ("io_normal", "current", si(p.value("io_current") or 0.0, "A"))]
        part.estimate("Below which VIO it stops is an estimate, a fifth under the lowest that it is made for.")
    part.extra += ["param %s %s %s" % one for one in params]
    farads = p.value("bus_capacitance")
    if not farads:
        farads = 20e-12
        part.estimate("The capacitance of its bus pins, 20 pF, is an estimate.")
    # A part has one of the two, or both as usual.
    otherwise = [name for name in ("STB", "S") if name in names and (Of(p, name).text("input_pull") or CAN_PULLS[name]) != CAN_PULLS[name]]
    if otherwise and len({"STB", "S"} & set(names)) > 1:
        raise Missing("a model whose pin %s is pulled the other way beside another one" % otherwise[0])
    if otherwise:
        part.extra.append("param rests_otherwise number 1")
    pulls = dict(CAN_PULLS, **{name: {"up": "down", "down": "up"}[CAN_PULLS[name]] for name in otherwise})
    for name, kind, pads in pins:
        if name in ("VCC", "VIO", "VRXD"):
            low, high, at, _ = supply_of(p, name)
            part.limits.append(("operating", name, low, high, at))
            most = [number(line.most) for line in p.lines("current_dominant" if name == "VCC" else "io_current") if line.most]
            text = ("draws %s " % si(max(most), "A") if most else "") + "operating %s..%s" % (low, high) + part.absolute(name)
        elif name in ("CANH", "CANL"):
            text = ("supply CANL" if name == "CANH" and apart else "") + part.absolute(name) + carried(p, part, name) + " capacitance %s required" % si(farads, "F")
        elif name == rx:
            # Some have a supply for this pin alone.
            text = "supply %s drive 100ohm%s%s" % ("VRXD" if "VRXD" in names else io, carried(p, part, name), part.absolute(name))
        elif kind == "input":
            text = input_words(p, part, name, io, io_span, pulls)
        elif name in beside or name == "FAULT":
            text = part.absolute(name) + " optional"
            part.notes.append("Left out: what happens at %s." % name)
        else:
            text = ""
        part.pin(name, kind, pads, text)
    part.estimate("The resistance of %s, 100 ohm, is an estimate." % rx)
    part.needs = ["need decoupling %s 100nF within 5mm" % name for name in ("VCC", "VIO", "VRXD") if name in names]
    part.extra += ["port can can { tx %s; rx %s }" % (tx, rx), "port bus canbus { h CANH; l CANL }"]

    # The driver: what falls at either side while the bus of 60 ohm has the voltage of the table.
    high, low, between = middle(p, "dominant_h"), middle(p, "dominant_l"), middle(p, "dominant_difference")
    if between is None and high is not None and low is not None:
        between = high - low
    if between is None:
        raise Missing("dominant_difference, typical or both ends")
    if high is None or low is None or not volts > high > low:
        high, low = (volts + between) / 2, (volts - between) / 2
    amps = (high - low) / 60
    rest = middle(p, "recessive") or volts / 2
    inside = middle(p, "bus_ohms")
    if inside is None:
        inside = 25e3
        part.estimate("The resistance of its bus pins, 25 kohm, is an estimate.")
    up, down = 20e3 * (volts - rest) / volts, 20e3 * rest / volts
    # Two of them hang on the middle, which has a resistance of its own.
    each = max(inside - up * down / (up + down), 1e3)
    part.model += ["switch dominant_h VCC CANH ron %s" % si(max((volts - high) / amps, 0.5), "ohm"), "switch dominant_l CANL %s ron %s" % (gnd, si(max(low / amps, 0.5), "ohm")),
                   "switch middle_h VCC m ron %s" % si(up, "ohm"), "switch middle_l m %s ron %s" % (gnd, si(down, "ohm")),
                   "resistor in_h m CANH ohms %s" % si(each, "ohm"), "resistor in_l m CANL ohms %s" % si(each, "ohm")]
    part.behavior = ['behavior "comms/can/can.c" { symbol can_transceiver; %s }' % starts(p, part, "VCC", span)]
    part.notes.append("Left out: the current of the bits while frames pass, and that it is woken by the bus.")
    return finish(p, part, pins, dict(tx=tx, rx=rx, vio=[name for name in ("VIO", "VRXD") if name in names], grounds=ground, modes=modes, volts=volts, logic=nominal(io_span), high=high, low=low, rest=rest, rests=rests,
                                      rate=min(rate, 1e6), limit=limit, windows=[(p.lines(item) or [None])[0] for item in ("dominant_h", "dominant_l", "recessive")]))


def window(line, value):
    """The ends of the table, and a tenth around the number of the model."""
    low, high = value * (1 - NEAR), value * (1 + NEAR)
    if line and line.least and line.most and number(line.least) <= value <= number(line.most):
        # A model whose number is itself an end of the table has a hundredth around it.
        low, high = min(max(low, number(line.least)), 0.99 * value), max(min(high, number(line.most)), 1.01 * value)
    return "%s..%s" % (si(low, "V", 4), si(high, "V", 4))


def frame(paths, device, harness, scenarios, head):
    return "// %s\nuse passive\n%s\ndevice Test {\n%s    harness {\n%s    }\n    board { test-points none }\n}\n%s" % (
        head, "".join("use %s\n" % path for path in paths), "".join("    %s\n" % line for line in device), "".join("        %s\n" % line for line in harness), scenarios)


def supplies(volts, logic):
    rails = sorted({volts, logic}, reverse=True)
    names = {one: "V%s" % plain(one).replace(".", "") for one in rails}
    device = ["net %s %s" % (names[one], si(one, "V")) for one in rails]
    harness = [line for one in rails for line in ("s%s: BenchSupply" % names[one][1:], "s%s.P -- %s" % (names[one][1:], names[one]), "s%s.N -- GND" % names[one][1:])]
    return names, device, harness, "at 0s { %s }" % "; ".join("set s%s.volts %s" % (names[one][1:], si(one, "V")) for one in rails)


def bench_can(names):
    (name, group), part = names[0], names[0][1][0]
    t = part.told
    rails, device, harness, begin = supplies(t["volts"], t["logic"])
    quiet = [mode for mode in t["modes"] if mode != "RS"]
    device += ["net GND ground", "net H", "net L", "net HELDH", "net HELDL", "net HELD"] + (["net QUIET"] if quiet else [])
    device += ["H -- end1: Res(120) -- L", "H -- end2: Res(120) -- L", "HELDH -- end3: Res(120) -- HELDL", "HELDH -- end4: Res(120) -- HELDL"]
    # Every order number once: the first and the others talk to each other, one more is held.
    talkers = [(name, group, one) for name, group in names for one in group][:3]
    talkers += talkers[:1] if len(talkers) == 1 else []
    for i, (own, its, one) in enumerate(talkers + talkers[:1]):
        held, u = i == len(talkers), "u%d" % (i + 1)
        device += ["%s: %s" % (u, call(own, its, one)), "%s.VCC -- %s" % (u, rails[t["volts"]])] + ["%s.%s -- %s" % (u, pin, rails[t["logic"]]) for pin in one.told["vio"]]
        device += ["%s.%s -- GND" % (u, gnd) for gnd in t["grounds"]]
        device += ["%s.CANH -- %s" % (u, "HELDH" if held else "H"), "%s.CANL -- %s" % (u, "HELDL" if held else "L")]
        device += ["%s.%s -- %s" % (u, mode, "QUIET" if mode in quiet and not held and i else "GND") for mode in one.told["modes"]]
        if held:
            device += ["%s.%s -- HELD" % (u, t["tx"]), "%s.%s -- r%d: TestPoint" % (u, t["rx"], i + 1)]
        else:
            device += ["net TX%d" % (i + 1), "net RX%d" % (i + 1), "%s.%s -- TX%d" % (u, t["tx"], i + 1), "%s.%s -- RX%d" % (u, t["rx"], i + 1)]
            harness += ["n%d: CanController(%dHz, volts: %s)" % (i + 1, t["rate"], si(t["logic"], "V")), "n%d.GND -- GND" % (i + 1), "n%d.TX -- TX%d" % (i + 1, i + 1), "n%d.RX -- RX%d" % (i + 1, i + 1)]
    harness += ["held: BenchSupply", "held.P -- HELD", "held.N -- GND"] + (["quiet: BenchSupply", "quiet.P -- QUIET", "quiet.N -- GND"] if quiet else [])
    begin += "\n    at 0s { set held.volts %s%s }" % (si(t["logic"], "V"), "; set quiet.volts 0V" if quiet else "")
    many = len(talkers)
    text = "\n// Each hears the others, and nobody complains.\nscenario everybody-hears for %dms {\n    %s\n" % (2 * many + 2, begin)
    for i in range(many):
        text += '    at %dms send n%d "%d#4%d\\n"\n' % (2 * i + 1, i + 1, 101 + i, i + 1)
        text += "".join('    expect n%d "%d#4%d" by %dms\n' % (j + 1, 101 + i, i + 1, 2 * i + 2) for j in range(many) if j != i)
    text += "".join('    expect n%d never "error"\n    expect n%d never "alone"\n' % (i + 1, i + 1) for i in range(many)) + "}\n"
    if quiet:
        text += '\n// Whose mode forbids it says nothing.\nscenario quiet for 4ms {\n    %s\n    at 0.5ms set quiet.volts %s\n    at 1ms send n2 "102#42\\n"\n    expect n1 never "102#42"\n    expect n2 "error" by 2ms\n}\n' % (begin, si(t["logic"], "V"))
    text += "\n// TXD that stays low, at 60 ohm, and the bus at rest before.\nscenario held for %sms {\n    %s\n    at 1ms set held.volts 0V\n" % (plain(2 + 1300 * t["limit"], 4) if t["limit"] else "2", begin)
    for net, value, line in (("HELDH", t["rest"], t["windows"][2]), ("HELDL", t["rest"], t["windows"][2])):
        text += "    expect volts %s %s from 0.5ms to 1ms\n" % (net, window(line, value))
    for net, value, line in (("HELDH", t["high"], t["windows"][0]), ("HELDL", t["low"], t["windows"][1])):
        text += "    expect volts %s %s from 1.05ms to %sms\n" % (net, window(line, value), plain(1 + min(0.9 * 1e3 * t["limit"], 0.9) if t["limit"] else 1.9, 4))
    if t["limit"]:
        text += "    expect fault u%d \"TXD has been low\"\n" % (many + 1)
        text += "    expect volts HELDH %s from %sms\n" % (window(t["windows"][2], t["rest"]), plain(1.5 + 1100 * t["limit"], 4))
    text += "}\n"
    return {"main.nhl": frame(["world/bench-supply", "world/can-node"] + sorted({part.path}), device, harness, text, "Frames from one to the others, what the bus has while TXD is held, and the mode that keeps quiet.")}


def build_pair(sheet, row):
    p = Product(sheet, row)
    pins = p.pins(PAIR_NAMES)
    names = [name for name, kind, _ in pins if kind != "no-connect"]
    tx, rx = ("DI", "RO") if "DI" in names else ("D", "R")
    ground = [name for name, kind, _ in pins if kind == "ground"]
    if p.text("duplex", default="half") != "half" or p.text("auto_direction", default="no") != "no":
        raise Missing("a model for full duplex, or for a driver that switches on by itself")
    if len(ground) != 1 or set(names) != {tx, rx, "RE", "DE", "A", "B", "VCC"} | set(ground):
        raise Missing("a model for these names of pins: it knows DI RO or D R, RE, DE, A, B, VCC and ground")
    least, top, page, span = supply_of(p, "VCC")
    volts, gnd = nominal(span), ground[0]
    own_numbers(p, "data_rate")
    rate = p.need("data_rate")
    idle = p.text("idle_high")
    part = Part(p, "logic", "%s, RS-485 up to %s Mbit/s, %s to %s%s, %s" % (p.number, plain(rate / 1e6), words(least), words(top), ", sure of an idle bus" if idle == "yes" else "", case_name(p)))
    part.uses = ["passive", "comms/rs485"]
    times = {}
    for item, what in (("driver_delay", "delay of the driver"), ("receiver_delay", "delay of the receiver"), ("driver_enable", "time to switch the driver on"),
                       ("driver_disable", "time to switch the driver off")):
        times[item] = expected(p, part, item, what)
        if times[item] is None:
            raise Missing(item)
    rises, falls, gap = middle(p, "receiver_rise"), middle(p, "receiver_fall"), middle(p, "receiver_hysteresis")
    if rises is None:
        rises = p.value("receiver_rise", ("most", "least"))
    if falls is None:
        falls = p.value("receiver_fall", ("least", "most"))
    if rises is None and falls is None:
        raise Missing("receiver_rise and receiver_fall")
    rises = falls + (gap or 0.03) if rises is None else rises
    falls = rises - (gap or 0.03) if falls is None else falls
    if falls >= rises:
        falls = rises - (gap or 0.03)
    if gap is None and (not p.lines("receiver_rise") or not p.lines("receiver_fall")):
        part.estimate("The difference between the thresholds of the receiver, 30 mV, is an estimate.")
    if idle == "yes" and rises >= 0:
        raise Missing("receiver_rise below 0 V for a receiver that is sure of an idle bus")
    both = expected(p, part, "current_both", "current with driver and receiver on", "A")
    hears, off = expected(p, part, "current_receiver", "current of the receiver", "A") or both, expected(p, part, "current_off", "current in shutdown", "A")
    if both is None:
        raise Missing("current_both")
    if off is None:
        off = hears
        part.notes.append("The document has no shutdown: with both off it draws as much as with the receiver on.")
    part.estimate("That it needs 4 us out of shutdown, and that the driver alone draws as much as both, are estimates.")
    pulled = all(Of(p, name).text("input_pull") for name in ("DE", "RE"))
    part.extra += ["param %s %s %s" % one for one in (
        ("send", "time", si(times["driver_delay"], "s")), ("receive", "time", si(times["receiver_delay"], "s")), ("on", "time", si(times["driver_enable"], "s")),
        ("off", "time", si(times["driver_disable"], "s")), ("awake", "time", "4us"), ("rises", "voltage", si(rises, "V")), ("falls", "voltage", si(falls, "V")),
        ("amps_both", "current", si(both, "A")), ("amps_driver", "current", si(both, "A")), ("amps_receiver", "current", si(hears, "A")), ("amps_off", "current", si(off, "A")),
        ("pulls", "number", "1" if pulled else "0"))]
    for name, kind, pads in pins:
        if name == "VCC":
            part.limits.append(("operating", name, least, top, page))
            most = [number(line.most) for line in p.lines("current_both") if line.most]
            text = ("draws %s " % si(max(most), "A") if most else "") + "operating %s..%s" % (least, top) + part.absolute(name)
        elif name in ("A", "B"):
            text = part.absolute(name) + carried(p, part, name) + " capacitance 15pF required"
        elif name == rx:
            text = "supply VCC drive 50ohm%s%s" % (carried(p, part, name), part.absolute(name))
        elif kind == "input":
            text = input_words(p, part, name, "VCC", span, PAIR_PULLS)
        else:
            text = ""
        part.pin(name, kind, pads, text)
    part.estimate("The capacitance of its bus pins, 15 pF, and the resistance of %s, 50 ohm, are estimates." % rx)
    part.needs = ["need decoupling VCC 100nF within 5mm"]
    part.extra += ["port line uart { tx %s; rx %s }" % (tx, rx), "port bus rs485 { a A; b B }"]
    line = (p.lines("driver_difference") or [None])[0]
    if not line:
        raise Missing("driver_difference")
    at = line.condition.get("vcc", "-")
    if at != "-" and ".." not in at:
        volts = number(at)
    drives = middle(p, "driver_difference")
    if drives is None or drives >= volts:
        drives = number(line.least or line.most)
        part.notes.append("The document has the lowest voltage of its driver only, and so has the model.")
    # The diodes in the way take 25 mV at 30 mA.
    ohms = max(((volts - drives) / 2 - 0.0137) / (drives / 54), 0.5)
    for wire in "ab":
        w = wire.upper()
        part.model += ["diode up_%s VCC UP_%s is 1uA n 0.05 tc_v 0" % (wire, w), "switch high_%s UP_%s %s ron %s" % (wire, w, w, si(ohms, "ohm")),
                       "switch low_%s %s DOWN_%s ron %s" % (wire, w, w, si(ohms, "ohm")), "diode down_%s DOWN_%s %s is 1uA n 0.05 tc_v 0" % (wire, w, gnd)]
    load = p.value("unit_load")
    if not load:
        load = 1.0
        part.estimate("The document does not tell its share of a unit load: a whole one is an estimate.")
    part.model += ["resistor in_%s %s %s ohms %s" % (wire, wire.upper(), gnd, si(12e3 / load, "ohm")) for wire in "ab"]
    part.behavior = ['behavior "comms/rs485/rs485.c" { symbol rs485_transceiver; %s }' % starts(p, part, "VCC", span)]
    part.notes.append("Left out: the current of its driver while characters pass.")
    return finish(p, part, pins, dict(tx=tx, rx=rx, gnd=gnd, volts=volts, drives=drives, rate=min(rate, 1e6), idle=idle, hears=hears, line=(p.lines("current_receiver") or [None])[0],
                                      least=line.least, pulled=pulled))


def bench_pair(names):
    (name, group), part = names[0], names[0][1][0]
    t = part.told
    rails, device, harness, begin = supplies(t["volts"], t["volts"])
    vcc, supply = rails[t["volts"]], rails[t["volts"]][1:]
    talkers = [(name, group, one) for name, group in names for one in group][:3]
    device += ["net GND ground", "net PA", "net PB", "net LA", "net LB", "net TALKS", "net IDLEA", "net IDLEB", "net HEARD"]
    device += ["PA -- end1: Res(120) -- PB", "PA -- end2: Res(120) -- PB", "%s -- up: Res(470) -- PA" % vcc, "PB -- down: Res(470) -- GND", "IDLEA -- end3: Res(120) -- IDLEB"]
    harness += ["half: BenchOhms(54ohm)", "half.A -- LA", "half.B -- LB", "pair: PairNode(%dbaud)" % t["rate"], "pair.A -- PA", "pair.B -- PB", "pair.GND -- GND"]

    def one(u, its, a, b, de, tx, rx):
        own, group_, part_ = its
        return ["%s: %s" % (u, call(own, group_, part_)), "%s.VCC -- %s" % (u, vcc), "%s.%s -- GND" % (u, t["gnd"]), "%s.A -- %s" % (u, a), "%s.B -- %s" % (u, b), "%s.RE -- GND" % u,
                "%s.DE -- %s" % (u, de), "%s.%s -- %s" % (u, t["tx"], tx), "%s.%s -- %s" % (u, t["rx"], rx)]

    text = ""
    for i, its in enumerate(talkers):
        n = str(i + 1)
        device += ["net DE" + n, "net TX" + n, "net RX" + n] + one("u" + n, its, "PA", "PB", "DE" + n, "TX" + n, "RX" + n)
        harness += ["d%s: BenchSupply" % n, "d%s.P -- DE%s" % (n, n), "d%s.N -- GND" % n, "n%s: SerialNode(%dbaud, volts: %s)" % (n, t["rate"], si(t["volts"], "V")), "n%s.GND -- GND" % n,
                    "n%s.TX -- TX%s" % (n, n), "n%s.RX -- RX%s" % (n, n)]
        begin += "\n    at 0s set d%s.volts 0V" % n
        start = 2 + 4 * i
        text += '    at %dms set d%s.volts %s\n    at %d.5ms send n%s "a%s"\n    at %dms set d%s.volts 0V\n    expect pair "a%s" by %dms\n' % (start, n, si(t["volts"], "V"), start, n, n, start + 2, n, n, start + 1)
        text += '    expect n%s "all" by 2ms\n' % n
    end = 2 + 4 * len(talkers)
    device += one("load", talkers[0], "LA", "LB", vcc, "TALKS", "tl: TestPoint") + one("idle", talkers[0], "IDLEA", "IDLEB", "GND", "GND", "HEARD")
    harness += ["talks: BenchSupply", "talks.P -- TALKS", "talks.N -- GND"]
    begin += "\n    at 0s set talks.volts " + si(t["volts"], "V")
    up, down = (t["volts"] + t["drives"]) / 2, (t["volts"] - t["drives"]) / 2
    room = 0.05 * t["drives"]
    text = "\n// Characters of the pair to everybody, and back from each that has the word.\nscenario talks for %dms {\n    %s\n    at 1ms send pair \"all\"\n%s    expect pair never \"?\"\n}\n" % (end, begin, text)
    text += "\n// The driver at 54 ohm, both ways%s.\nscenario levels for 4ms {\n    %s\n    at 2ms set talks.volts 0V\n" % (", and what a bus says that nobody drives" if t["idle"] == "yes" else "", begin)
    for net, first, then in (("LA", up, down), ("LB", down, up)):
        text += "    expect volts %s %s..%s from 1ms to 2ms\n    expect volts %s %s..%s from 2.5ms\n" % (
            net, si(first - room, "V", 4), si(first + room, "V", 4), net, si(then - room, "V", 4), si(then + room, "V", 4))
    if t["idle"] == "yes":
        text += "    expect volts HEARD %s.. from 1ms\n" % si(0.9 * t["volts"], "V")
    return {"main.nhl": frame(["world/bench-supply", "world/bench-parts", "world/serial-node", part.path], device, harness, text + "}\n", "Who has the word is heard by the others; the driver at the resistance of the standard.")}
