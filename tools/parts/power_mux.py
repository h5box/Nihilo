"""Two supplies for one output, of which the part takes one, on model/power-mux."""

from case import case_name
from linear_regulator import levels
from package import Part, call, derived_watts, words
from sheet import Missing, number, plain, si

PINS = {"VIN1", "VIN2", "VOUT", "ST", "GND"}
# What else a part has: two pins that choose, or one that switches both off.
RULES = ({"MODE", "PR1"}, {"ON"})
# Each of the switches is rated for that of the maker; no number in the documents says where a short ends.
SHORT = 20
# V, by which the other supply has to be higher, where the document has none.
MARGIN = 0.05
LOAD = 0.5
HIGH = 5.0
FARADS = 22e-6


def build(sheet, p):
    pins = p.pins()
    names = {name for name, _, _ in pins}
    rule = next((one for one in RULES if names == PINS | one), None)
    if not rule:
        raise Missing("a model for two supplies with these other pins")
    amps = p.limit("amps")
    if not amps[1]:
        raise Missing("limits amps")
    table = sorted((number(line.condition["vin"]), line) for line in p.lines("on_ohms") if line.typical and ".." not in line.condition.get("vin", ".."))
    if not table:
        raise Missing("on_ohms with its vin")
    at, line = min(table, key=lambda one: abs(one[0] - 5))
    ohms = number(line.typical)
    change, wait, ramp = p.need("switch_time"), p.need("on_delay"), p.need("rise_time")
    low, top, page = p.limit("operating", "VIN1")
    if not low or not top or p.limit("operating", "VIN2")[:2] != (low, top):
        raise Missing("limits operating of two equal supplies")
    quiet, rest = p.need("quiescent_current"), p.need("shutdown_current")
    part = Part(p, "other", "%s, two supplies for one output, %s, %s, %s, %s" % (p.number, words(top), words(amps[1]), words(si(ohms, "ohm")), case_name(p)))
    part.uses = ["passive", "model/power-mux"]
    others = ["%s at %s" % (words(one.typical), words(si(volts, "V"))) for volts, one in table if one is not line]
    if others:
        part.notes.append("Left out: that it has %s instead of %s." % (" and ".join(others), words(si(ohms, "ohm"))))
    status = (p.lines("status_low") or [None])[0]
    if not status:
        raise Missing("status_low")
    drive = number(status.typical or status.most) / number(status.condition["isink"])
    spans = {}
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if name in ("VIN1", "VIN2"):
            # One of the two may be missing.
            text = "operating 0V..%s %s" % (top, text)
            part.limits.append(("operating", name, "", "", "-"))
        elif name == "VOUT":
            text = "operating 0V..%s %s" % (top, text)
            part.limits.append(("operating", name, "", "", "-"))
        elif kind == "input":
            if name == "ON":
                spans[name] = levels(p, name)
            else:
                line_ = (p.lines("threshold_" + name.lower()) or [None])[0]
                if not line_ or not line_.most or not line_.least:
                    raise Missing("threshold_" + name.lower())
                spans[name] = number(line_.most), number(line_.least)
            text = "vih %s vil %s %s required" % (si(spans[name][0], "V"), si(spans[name][1], "V"), text)
        elif name == "ST":
            most, where = p.limit("max", name)[1:]
            if most:
                part.limits.append(("max", name, "", most, where))
            text = "drive %s %s %s optional" % (si(drive, "ohm"), "max " + most if most else "", text)
        part.pin(name, kind, pads, text.strip())
    found = (p.lines("input_capacitor") or [None])[0]
    if found:
        part.needs += ["need decoupling %s %s within 4mm" % (name, part.capacitor(found.typical or found.least)) for name in ("VIN1", "VIN2")]
    highest = 1.2 * number(top)
    part.extra += ["param %s %s" % one for one in (("least voltage", low), ("margin voltage", si(MARGIN, "V")), ("wait time", si(wait, "s")), ("ramp time", si(ramp / 0.8 * highest / at, "s")),
                                                  ("change time", si(change, "s")), ("quiet current", si(quiet, "A")), ("rest_amps current", si(rest, "A")))]
    limit = SHORT * number(amps[1])
    for n in "12":
        part.model += ["ldo pass_%s VIN%s VOUT GND RUN_%s volts %s dropout_ohms %s limit %s iq 0A en_volts 1V out_ohms 0.1mohm line 0 soft_start 1us" % (n, n, n, si(highest, "V"), part.atom("ron", si(ohms, "ohm")), part.atom("limit", si(limit, "A"))),
                       "supply on_%s RUN_%s GND volts 0V ohms 1kohm" % (n, n)]
    part.behavior = ['behavior "model/power-mux/mux.c" { symbol power_mux }']
    part.notes.append("It has no current limit: here a short gets twenty times its rating, and S003 says so.")
    part.notes.append("After a change the new supply is on the output at once: what its capacitors take is the most that it can be, for how quickly the gate rises stands nowhere.")
    part.notes.append("Left out: that current flows back into the supply that it has taken until there are %s; what the other supply takes, less than the one that works; and that a supply that falls faster than 1 V in 10 us may reset it." % (
        "%s across its switch" % words(si(p.value("reverse_threshold"), "V")) if p.value("reverse_threshold") else "some millivolts across its switch"))
    part.estimate("That the other supply has to be %s higher before it is taken, where the higher one counts, is an estimate." % words(si(MARGIN, "V")))
    if p.value("shutdown_temperature"):
        part.notes.append("Left out: that it switches off at %s C." % plain(p.value("shutdown_temperature")))
    part.rate_as_read("amps", "peak-amps", "theta-ja", "junction", "ambient", "esd-hbm")
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja")
    part.to_board("theta_jc_bottom", "theta_jb")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    # Pins that choose bring the higher supply to an output that has the lower one, all at once: with more between them the
    # capacitor of the bench would take more than the peak that the part bears.
    part.told = dict(low=3.3 if "ON" in names else 4.6, ohms=ohms, line=line, change=change, wait=wait, ramp=ramp, spans=spans, quiet=quiet, rest=rest, amps=number(amps[1]), absolute=p.limit("absolute", "VIN1")[1])
    return part


def board(name, group, part, n):
    """(lines of the device, lines of the harness) with one part."""
    device = ["net A%s %s" % (n, si(HIGH, "V")), "net B%s %s" % (n, si(part.told["low"], "V")), "net O%s" % n, "net S%s" % n] + ["u%s: %s" % (n, call(name, group, part))]
    device += ["u%s.%s -- %s%s" % (n, pin, net, n) for pin, net in (("VIN1", "A"), ("VIN2", "B"), ("VOUT", "O"), ("ST", "S"))] + ["u%s.GND -- GND" % n, "O%s -- r%s: Res(10k) -- S%s" % (n, n, n)]
    harness = []
    for one, net in (("a", "A"), ("b", "B")) + tuple(("e" + str(i), "E%d" % i) for i in range(len(part.told["spans"]))):
        harness += ["%s%s: BenchSupply" % (one, n), "%s%s.P -- %s%s" % (one, n, net, n), "%s%s.N -- GND" % (one, n)]
    for i, pin in enumerate(part.told["spans"]):
        device += ["net E%d%s" % (i, n), "u%s.%s -- E%d%s" % (n, pin, i, n)]
    harness += ["l%s: BenchLoad" % n, "l%s.P -- O%s" % (n, n), "l%s.N -- GND" % n, "c%s: BenchFarads(%s)" % (n, si(FARADS, "F")), "c%s.A -- O%s" % (n, n), "c%s.B -- GND" % n]
    return device, harness


def bench(names):
    """It takes the supply that it should, loses no more than its table says, and holds the output while it changes over."""
    name, group = names[0]
    part, n = group[0], "1"
    t = part.told
    device, harness = board(name, group, part, n)
    high, low = HIGH, t["low"]
    knobs = {pin: "e%d%s" % (i, n) for i, pin in enumerate(t["spans"])}
    # A little beyond the levels that surely count.
    sets = {pin: (si(1.1 * span[0], "V", 3), si(0.9 * span[1], "V", 3)) for pin, span in t["spans"].items()}
    steps, now = ["set a1.volts %s" % si(high, "V"), "set b1.volts %s" % si(low, "V")], [2.0]
    begun = now[0]

    def turn(pin, up):
        steps.append("at %sms set %s.volts %s" % (plain(now[0], 7), knobs[pin], sets[pin][0 if up else 1]))

    def sees(what, text, after, lasts=1.0):
        steps.append("expect %s %s from %sms to %sms" % (what, text, plain(now[0] + after, 7), plain(now[0] + after + lasts, 7)))

    def gets(volts, after=1.0):
        # Its own ohms and the 50 mohm of the bench, by a tenth of them to both sides.
        flat = [LOAD * (0.05 + t["ohms"] * share) for share in (0.9, 1.1)]
        sees("volts O1", "%s..%s" % (si(volts - flat[1] - 1e-3, "V", 5), si(volts - flat[0] + 1e-3, "V", 5)), after)

    off = "ON" if "ON" in knobs else "MODE"
    if off == "ON":
        steps.append("set %s.volts %s" % (knobs["ON"], sets["ON"][0]))
    else:
        steps += ["set %s.volts %s" % (knobs["MODE"], sets["MODE"][1]), "set %s.volts %s" % (knobs["PR1"], sets["PR1"][0])]
    steps += ["expect volts O1 -10mV..50mV from 1ms to 2ms", "expect current a1 0A..%s from 1ms to 2ms" % si(1.1 * t["rest"] + 1e-7, "A", 3)]
    turn(off, off != "ON")
    # Half of its slope later the output is half way up, and the slope counts from a tenth to nine tenths.
    half = 1e3 * (t["wait"] + t["ramp"] / 0.8 / 2)
    sees("volts O1", "%s..%s" % (si(0.38 * high, "V", 4), si(0.62 * high, "V", 4)), 0.98 * half, 0.04 * half)
    sees("current a1", "%s..%s" % (si(0.9 * t["quiet"], "A", 3), si(1.1 * t["quiet"] + 1e-7, "A", 3)), 4 * half, 1)
    sees("volts S1", "4.9V..", 4 * half)
    now[0] += 4 * half + 1
    steps.append("at %sms set l1.amps %s" % (plain(now[0], 7), si(LOAD, "A")))
    gets(high)
    now[0] += 3
    # What the capacitor loses while nothing holds the output, with half as much again for the time it takes to notice.
    dips = 1.5 * LOAD * t["change"] / FARADS
    if off == "MODE":
        turn("PR1", False)
        sees("volts O1", "%s.." % si(low - 0.05 - dips, "V", 4), 0)
        gets(low)
        sees("volts S1", "..0.2V", 1)
        now[0] += 3
        turn("PR1", True)
        sees("volts O1", "%s.." % si(low - 0.05 - dips, "V", 4), 0)
        gets(high)
        now[0] += 3
        # With MODE low and PR1 low the higher one counts.
        turn("PR1", False)
        now[0] += 1
        turn("MODE", False)
        gets(high)
        now[0] += 3
    steps.append("at %sms set a1.volts 0V over 1ms" % plain(now[0], 7))
    sees("volts O1", "%s.." % si(low - 0.05 - dips - 2 * MARGIN, "V", 4), 0, 3)
    gets(low, 3)
    sees("volts S1", "..0.2V", 3)
    # Nothing flows back into the supply that is gone.
    sees("current a1", "-1uA..1uA", 3)
    now[0] += 5
    steps.append("at %sms set a1.volts %s over 1ms" % (plain(now[0], 7), si(high, "V")))
    gets(high, 3)
    now[0] += 5
    turn(off, off == "ON")
    if off == "MODE":
        turn("PR1", True)
    sees("volts O1", "-50mV..50mV", 2)
    sees("current b1", "-1uA..1uA", 2)
    now[0] += 3
    text = "// Two supplies, %s and %s: it takes the one it should, and holds the output while it changes over.\n" % (words(si(high, "V")), words(si(low, "V")))
    files = {"main.nhl": text + frame("Test", part, device, harness) + "\nscenario chooses for %sms {\n" % plain(now[0], 7) + "".join("    %s\n" % line for line in steps) + "}\n"}
    if t["absolute"]:
        device = ["net A1 %s" % si(1.1 * number(t["absolute"]), "V", 4) if line.startswith("net A1 ") else line for line in device]
        files["wrong/too-high.nhl"] = "// C004\n// A tenth more than its first supply bears.\n" + frame("Wrong", part, device, harness)
    return files


def frame(name, part, device, harness):
    text = "use passive\nuse world/bench-supply\nuse world/bench-load\nuse world/bench-parts\nuse %s\n\ndevice %s {\n    net GND ground\n" % (part.path, name)
    return text + "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n"
