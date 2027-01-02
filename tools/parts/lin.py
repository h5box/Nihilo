"""Transceivers for the one wire of LIN, with one pin that wakes them and sends them to sleep."""

from case import case_name
from package import Part, call, words
from sheet import Missing, Product, number, plain, si
from transceiver import Of, expected, input_words, middle

GROUP = "comms"
TITLE = "LIN transceiver"
PULLED = 500.0  # ohm between LIN and the battery, with which the tables measure what stays on the wire


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = [name for name, kind, _ in pins if kind != "no-connect"]
    wakes = next((name for name in ("SLP_N", "EN") if name in names), None)
    supply = next((name for name in ("VBAT", "VSUP") if name in names), None)
    if not wakes or not supply or sorted(names) != sorted(["RXD", "TXD", "LIN", "GND", wakes, supply]):
        raise Missing("a model for these names of pins: it knows RXD, TXD, LIN, GND, SLP_N or EN, VBAT or VSUP and no other; comms/lin has one with WAKE_N and INH")
    least, top, page = p.limit("operating", supply)
    if not least or not top:
        raise Missing("limits operating " + supply)
    rate = p.need("data_rate")
    part = Part(p, "logic", "%s, LIN up to %s kbit/s, %s to %s, %s" % (p.number, plain(rate / 1e3), words(least), words(top), case_name(p)))
    part.uses = ["passive", "model/lin"]
    delay = 2 * p.need("receiver_delay", ("most",)) / 3
    part.estimate("The document has the longest delay of the receiver only: two thirds of it, both ways, are an estimate.")
    slave = p.need("slave_ohms")
    waits = p.text("start_mode")
    if waits not in ("sleep", "standby"):
        raise Missing("start_mode, sleep or standby")
    limit = expected(p, part, "dominant_timeout", "time after which it lets go of a wire that TXD holds")
    if limit is None:
        limit = 0
        part.notes.append("The document promises no time after which it lets go of a wire that TXD holds.")
    currents = {name: p.need("current_" + name) for name in ("recessive", "dominant", "standby", "sleep")}
    params = [("send", "time", si(delay, "s")), ("receive", "time", si(delay, "s")), ("timeout", "time", si(limit, "s")), ("normal_after", "time", si(middle(p, "normal_delay") or 0, "s")),
              ("sleep_after", "time", si(middle(p, "sleep_delay") or 0, "s")), ("remote", "time", si(middle(p, "wake_dominant") or 0, "s")), ("slave_awake", "resistance", si(slave, "ohm")),
              ("slave_asleep", "resistance", "1Mohm"), ("waits", "number", "1" if waits == "standby" else "0")]
    for name in ("normal_delay", "sleep_delay", "wake_dominant"):
        if not middle(p, name):
            raise Missing(name + ", typical or both ends")
    part.extra += ["param %s %s %s" % one for one in params + [("amps_" + name, "current", si(value, "A")) for name, value in currents.items()]]
    line = next((one for one in p.lines("dominant") if one.most), None)
    short = next((one.least for one in p.lines("short_current") if one.least), None)
    if not line or not short:
        raise Missing("the highest voltage `dominant` with the lowest supply that it holds for, and the least short_current")
    at = number(line.condition["vbat"].split("..")[-1])
    drives = number(line.most) / (at - number(line.most)) * PULLED / 2
    part.estimate("Its transistor at LIN, %s, is an estimate: half of what the highest voltage of the table asks for with 500 ohm at %s." % (words(si(drives, "ohm")), words(si(at, "V"))))
    pulls = {name: "down" for name in ("TXD", wakes)}
    for name, kind, pads in pins:
        if name == supply:
            most = max(number(one.most) for one in p.lines("current_dominant") if one.most)
            part.limits.append(("operating", name, least, top, page))
            text = "draws %s operating %s..%s" % (si(most, "A"), least, top) + part.absolute(name)
        elif name == "LIN":
            low, high = (next((getattr(one, end) for one in p.lines(item) if getattr(one, end)), None) for item, end in (("threshold_dominant", "most"), ("threshold_recessive", "least")))
            if not low or not high:
                raise Missing("threshold_dominant and threshold_recessive")
            part.limits.append(("max", name, "", "", "-"))
            text = "supply %s vih %s vil %s drive %s max %s capacitance 30pF" % (supply, plain(number(high.split("x")[0])), plain(number(low.split("x")[0])), si(drives, "ohm"), short) + part.absolute(name)
        elif name == "RXD":
            most = p.limit("max", name)
            if not most[1]:
                raise Missing("limits max RXD")
            part.limits.append(("max", name, "", most[1], most[2]))
            text = "vih 2V vil 0.8V drive %s max %s" % (si(0.4 / number(most[1]), "ohm"), most[1]) + part.absolute(name)
        elif kind == "input":
            # Fixed levels, for it stands on the battery and the controller does not.
            if not Of(p, name).value("input_ohms"):
                raise Missing("input_ohms of " + name)
            text = input_words(p, part, name, supply, (5.0, 5.0), pulls).replace("supply %s " % supply, "")
        else:
            text = ""
        part.pin(name, kind, pads, text.strip())
    part.estimate("The 30 pF of LIN, the 0.4 V that RXD keeps with its highest current, and the 1 Mohm at LIN while it sleeps are estimates.")
    part.needs = ["need decoupling %s 100nF within 10mm" % supply]
    # The runtime needs a port of its own for an open RXD.
    part.extra += ["port line uart { tx TXD; rx RXD }", "port bus half { data LIN }", "port tells half { data RXD }"]
    part.model = ["diode serial %s pulled is 1pA" % supply, "resistor slave pulled LIN ohms " + si(slave, "ohm")]
    on, off = middle(p, "lockout_rise"), middle(p, "lockout")
    if not on and not off:
        raise Missing("lockout or lockout_rise")
    on, off = on or 1.05 * off, off or 0.95 * on
    part.behavior = ['behavior "model/lin/lin.c" { symbol lin_model; supply %s on %s off %s }' % (supply, si(on, "V"), si(off, "V"))]
    part.notes.append("With a supply it is %s until %s is high%s and a wire that was low for %s and rises wakes it to standby, where RXD is low." % (
        "in standby" if waits == "standby" else "asleep", wakes, ", with RXD low," if waits == "standby" else "", words(si(middle(p, "wake_dominant"), "s"))))
    part.notes.append("One node of a wire, the master, has 1 kohm in series with a diode from LIN to the battery and 1 nF to ground. RXD needs a resistor to the supply of the controller. `comms/lin` has the frames in C.")
    part.notes.append("Left out: the slopes on the wire, and that it switches off when it gets too hot.")
    part.rate_as_read("watts", "theta-ja", "junction", "ambient", "esd-hbm", "esd-bus")
    if "ambient" not in part.ratings:
        part.rate("ambient", "-40C..125C", None)
        part.limits.append(("ambient", "", "", "", "-"))
        part.estimate("The document names no ambient temperature: that of the usual grade for cars is an estimate.")
    part.to_board("theta_jb")
    part.draw([one[0] for one in part.table])
    part.told = dict(wakes=wakes, supply=supply, waits=waits, limit=limit, late=1e6 * middle(p, "normal_delay"), sleeps=currents["sleep"], drives=drives)
    return part


def bench(names):
    """Nodes on one wire that talk in whole characters; one sent to sleep and woken by the wire; TXD held low."""
    first = names[0][1][0]
    t = first.told
    device = ["net BATTERY 12V", "net V3 3.3V", "net GND ground", "net WIRE", "BATTERY -- dm: Diode4148 -- rm: Res(1k) -- WIRE"]
    harness = ["battery: BenchSupply", "battery.P -- BATTERY", "battery.N -- GND", "s: BenchSupply", "s.P -- V3", "s.N -- GND", "hold: BenchLoad", "hold.P -- LONE", "hold.N -- GND"]
    device += ["net LONE", "net TX3", "net RX3", "net ON3", "BATTERY -- dl: Diode4148 -- rl: Res(1k) -- LONE", "u3: %s" % call(names[0][0], names[0][1], first), "u3.%s -- BATTERY" % t["supply"], "u3.GND -- GND",
               "u3.%s -- ON3" % t["wakes"], "u3.LIN -- LONE", "u3.TXD -- TX3", "u3.RXD -- RX3 -- r3: Res(4.7k) -- V3"]
    harness += ["tx3: BenchSupply", "tx3.P -- TX3", "tx3.N -- GND", "on3: BenchSupply", "on3.P -- ON3", "on3.N -- GND"]
    begin = "    at 0s { set battery.volts 12V; set s.volts 3.3V }\n"
    talks, lone = begin, begin + "    set tx3.volts 3.3V\n    set on3.volts 3.3V\n"
    talkers = [(name, group, one) for name, group in names for one in group][:2]
    talkers = talkers * 2 if len(talkers) == 1 else talkers
    for i, (name, group, part) in enumerate(talkers, 1):
        device += ["net TX%d" % i, "net RX%d" % i, "u%d: %s" % (i, call(name, group, part)), "u%d.%s -- BATTERY" % (i, t["supply"]), "u%d.GND -- GND" % i, "u%d.%s -- V3" % (i, t["wakes"]),
                   "u%d.LIN -- WIRE" % i, "u%d.TXD -- TX%d" % (i, i), "u%d.RXD -- RX%d -- r%d: Res(4.7k) -- V3" % (i, i, i)]
        harness += ["n%d: SerialNode(baud: 19200baud)" % i, "n%d.GND -- GND" % i, "n%d.TX -- TX%d" % (i, i), "n%d.RX -- RX%d" % (i, i)]
    talks += '    expect volts WIRE 11V..12.1V from 1ms to 1.9ms\n    at 2ms send n1 "there"\n    expect n2 "there" by 6ms\n    expect n1 "there" by 6ms\n    at 8ms send n2 "back"\n    expect n1 "back" by 12ms\n    expect n1 never "?"\n    expect n2 never "?"\n'
    # Edges at TXD go to the wire and back while it is awake. The simulator takes a low of less than 1 ms for a bit that belongs to a character.
    low = "%s..%s" % (si(0.9 * 12 * t["drives"] / 1e3, "V"), si(1.1 * 12 * t["drives"] / 1e3, "V"))
    sleeps = lone + "    at 1ms set tx3.volts 0V\n    expect volts LONE %s from 1.1ms to 2.9ms\n    expect volts RX3 ..0.4V from 1.1ms to 2.9ms\n    at 3ms set tx3.volts 3.3V\n" % low
    sleeps += "    expect volts RX3 3.2V.. from 3.1ms to 8.4ms\n    at 4ms set on3.volts 0V\n"
    sleeps += "    // Asleep it sends nothing. A wire that was low is a call when it rises.\n"
    sleeps += "    at 5ms set tx3.volts 0V\n    at 6.5ms set tx3.volts 3.3V\n    expect volts LONE 11V.. from 5.1ms to 6.9ms\n"
    sleeps += "    at 7ms set hold.shorted 1\n    at 8.5ms set hold.shorted 0\n"
    sleeps += "    expect volts RX3 ..0.4V from 8.6ms to 9.9ms\n    at 10ms set on3.volts 3.3V\n    expect volts RX3 3.2V.. from 10.2ms to 12ms\n"
    first_state = "..0.4V" if t["waits"] == "standby" else "3.2V.."
    begins = "\n// What it does with a supply until it is told to wake.\nscenario begins for 3ms {\n%s    set tx3.volts 3.3V\n    set on3.volts 0V\n    expect volts RX3 %s from 1ms to 2ms\n    at 2ms set on3.volts 3.3V\n    expect volts RX3 3.2V.. from 2.2ms to 3ms\n}\n" % (begin, first_state)
    stuck = ""
    if t["limit"]:
        late = 1e3 * t["limit"]
        stuck = "\n// TXD stays low: the wire is let go after a while.\nscenario stuck for %dms {\n%s    at 2ms set tx3.volts 0V\n" % (int(late * 1.1 + 6), lone)
        stuck += "    expect volts LONE %s from 2.1ms to %sms\n    expect volts LONE 11V.. from %sms\n}\n" % (low, plain(2 + 0.95 * late), plain(2 + 1.05 * late))
    text = "// Two nodes and the resistor of a master: characters both ways, and who sends hears himself; a third alone, asleep and called.\nuse passive\nuse diode/1n4148w\nuse world/bench-supply\nuse world/bench-load\nuse world/serial-node\nuse %s\n\ndevice Test {\n" % first.path
    text += "".join("    %s\n" % one for one in device) + "    harness {\n" + "".join("        %s\n" % one for one in harness) + "    }\n    board { test-points none }\n}\n"
    text += "\nscenario talks for 13ms {\n%s}\n\n// Asleep, and called by the wire.\nscenario sleeps for 12ms {\n%s}\n%s%s" % (talks, sleeps, begins, stuck)
    wrong = "// S001\n// Nobody has raised %s: it sleeps or waits, and nothing comes through.\nuse passive\nuse diode/1n4148w\nuse world/bench-supply\nuse world/serial-node\nuse %s\n\ndevice Wrong {\n" % (t["wakes"], first.path)
    wrong += "    net BATTERY 12V\n    net V3 3.3V\n    net GND ground\n    net WIRE\n    net TX\n    net RX\n    BATTERY -- dm: Diode4148 -- rm: Res(1k) -- WIRE\n    u: %s\n    u.%s -- BATTERY\n    u.GND -- GND\n    u.%s -- GND\n" % (call(names[0][0], names[0][1], first), t["supply"], t["wakes"])
    wrong += "    u.LIN -- WIRE\n    u.TXD -- TX\n    u.RXD -- RX -- r: Res(4.7k) -- V3\n    harness {\n        battery: BenchSupply\n        battery.P -- BATTERY\n        battery.N -- GND\n        s: BenchSupply\n        s.P -- V3\n        s.N -- GND\n"
    wrong += "        n: SerialNode(baud: 19200baud)\n        n.GND -- GND\n        n.TX -- TX\n        n.RX -- RX\n    }\n    board { test-points none }\n}\n\nscenario says for 5ms {\n" + begin + '    at 1ms send n "a"\n    expect n "a" by 4ms\n}\n'
    return {"main.nhl": text, "wrong/asleep.nhl": wrong}
