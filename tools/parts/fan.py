"""Fans with their electronics inside, on two wires or with one more for the speed and one that sets it."""

from package import Part, call, words
from sheet import Missing, Product, number, plain, si

GROUP = "fan"
TITLE = "Fan"
LAG = "0.5s"
PULL = "5kohm"
PULLED = 1e-3  # A, through that from 5 V


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    names = sorted(name for name, _, _ in pins)
    if names not in (["MINUS", "PLUS"], ["MINUS", "PLUS", "TACH"], ["MINUS", "PLUS", "PWM", "TACH"]):
        raise Missing("a model for these names of pins: it knows PLUS and MINUS, TACH beside them, and PWM beside that")
    nominal, speed, amps = p.need("nominal_voltage"), p.need("speed"), p.need("current")
    span = next(iter(p.lines("voltage_range")), None)
    if not span or not span.least or not span.most:
        raise Missing("voltage_range, least and most")
    most = next((number(one.most) for one in p.lines("current") if one.most), amps)
    wide, high = p.size("body_across"), p.size("height")
    if not wide or not high:
        raise Missing("body_across and height")
    part = Part(p, "other", "%s, fan of %s mm, %s, %s, %s rpm%s" % (
        p.number, plain(wide), words(si(nominal, "V")), words(si(amps, "A")), plain(speed), ", with a tachometer" + (" and PWM" if "PWM" in names else "") if "TACH" in names else ""))
    part.uses = ["model/fan"]
    # What flows out of PWM comes on top of what the model draws.
    amps, most = (one - (PULLED if "PWM" in names else 0) for one in (amps, most))
    part.extra += ["off-board", "mass " + si(p.need("mass"), "g")]
    begins = p.value("start_voltage") or number(span.least)
    params = [("nominal", "voltage", si(nominal, "V")), ("amps", "current", si(amps, "A")), ("amps_most", "current", si(most, "A")), ("rpm", "number", plain(speed)),
              ("rpm_least", "number", plain(p.need("speed_least")) if "PWM" in names else "0"), ("lag", "time", LAG)]
    if "TACH" in names:
        params.append(("pulses", "number", plain(p.need("tach_pulses"))))
    part.extra += ["param %s %s %s" % one for one in params]
    part.extra.append('stimulus held 0 0..1 "1: something holds the blades"')
    for name, kind, pads in pins:
        text = ""
        if name == "PLUS":
            text = "draws %s operating %s..%s required" % (si(most + (PULLED if "PWM" in names else 0), "A"), span.least, span.most)
            part.limits.append(("operating", name, "", "", "-"))
        elif name == "TACH":
            sinks, keeps = p.need("tach_current", ("most",)), p.need("tach_low", ("most",))
            text = "drive %s max %s absolute ..%s optional" % (si(keeps / sinks, "ohm"), si(sinks, "A"), si(p.need("tach_volts", ("most",)), "V"))
            part.limits += [("max", name, "", "", "-"), ("absolute", name, "", "", "-")]
            part.notes.append("TACH only pulls down: it needs a resistor to a supply. %s pulses are one turn." % plain(p.need("tach_pulses")))
        elif name == "PWM":
            rise, fall = next((one.least for one in p.lines("input_high") if one.least), None), next((one.most for one in p.lines("input_low") if one.most), None)
            if not rise or not fall:
                raise Missing("input_high and input_low of PWM")
            text = "vih %s vil %s optional" % (rise, fall)
            part.notes.append("PWM left open is full speed: the fan pulls it to 5 V. Between %s and %s rpm the speed goes with the duty on a straight line." % (plain(p.need("speed_least")), plain(speed)))
            part.estimate("The 5 V behind %s at PWM are an estimate from the 1 mA that the document allows for." % words(PULL))
        part.pin(name, kind, pads, text)
    part.model = ["ldo five PLUS inner MINUS PLUS volts 5V dropout_ohms 10ohm limit 10mA", "resistor pull inner PWM ohms " + PULL] if "PWM" in names else []
    part.behavior = ['behavior "model/fan/fan.c" { symbol fan_model; supply PLUS on %s off %s }' % (si(0.99 * begins, "V", 4), si(0.8 * begins, "V", 4))]
    part.estimate("That its speed goes with the voltage and its power with the third power of the speed is the rule for fans, not from the document; that it needs some %s to get up to speed, and stops a fifth below the voltage it starts at, are estimates." % words(LAG))
    if not p.value("start_voltage"):
        part.estimate("The document does not say from which voltage on it starts: the lowest that it is made for is an estimate.")
    air = ["%s %s" % (what, words(p.text(item))) for item, what in (("airflow", "moves at most"), ("pressure", "presses at most"), ("noise", "makes"), ("hole_distance", "has its screws at a distance of")) if p.text(item)]
    if air:
        part.notes.append("By its document it %s." % ", ".join(air))
    part.notes.append("Left out: the air itself, so nothing here gets cooler by it, the ripple of its current, and what its electronics do while something holds it.")
    part.rate("volts", p.limit("volts")[1], p.limit("volts")[2])
    part.rate("amps", p.limit("amps")[1], p.limit("amps")[2])
    part.rate_as_read("ambient")
    part.body, part.room, part.color = (wide, wide, high), 2.0 + 0.4 * wide / 40, "#202020"
    part.told = dict(names=names, nominal=nominal, speed=speed, slow=p.value("speed_least"), amps=amps, most=most, low=number(span.least), begins=begins, pulses=p.value("tach_pulses"), hertz=p.value("pwm_frequency"))
    return part


def bench(names):
    """Its current while it starts, at speed, at its lowest voltage and held; its pulses against the clock of a counter."""
    device, harness, runs, held, duties = [], [], [], [], []
    several = [(name, group, one) for name, group in names for one in group][:3]
    for i, (name, group, part) in enumerate(several, 1):
        t = part.told
        device += ["net P%d %s" % (i, si(t["nominal"], "V")), "u%d: %s" % (i, call(name, group, part)), "u%d.PLUS -- P%d" % (i, i), "u%d.MINUS -- GND" % i]
        harness += ["p%d: BenchSupply" % i, "p%d.P -- P%d" % (i, i), "p%d.N -- GND" % i]
        near = lambda amps: "%s..%s" % (si(0.97 * amps, "A"), si(1.03 * amps, "A"))  # noqa: E731
        slower = t["low"] / t["nominal"]
        runs += ["at 0s set p%d.volts %s" % (i, si(t["nominal"], "V")), "expect current p%d %s from 0.1s to 0.2s" % (i, near(t["most"])), "expect current p%d %s from 3.5s to 4s" % (i, near(t["amps"])),
                 # The square of the voltage: the cube of the speed, over the voltage.
                 "at 4s set p%d.volts %s" % (i, si(t["low"], "V")), "expect current p%d %s from 7.5s to 8s" % (i, near(t["amps"] * slower ** 2))]
        held += ["at 0s set p%d.volts %s" % (i, si(t["nominal"], "V")), "at 3s set u%d.held 1" % i, "expect current p%d %s from 3.1s to 4s" % (i, near(t["most"])), "at 4s set u%d.held 0" % i, "expect current p%d %s from 7.5s to 8s" % (i, near(t["amps"]))]
        if "TACH" in t["names"]:
            device += ["net T%d" % i, "u%d.TACH -- T%d -- r%d: Res(10k) -- V5" % (i, i, i)]
            # Somebody has to listen, or nobody counts.
            harness += ["c%d: BenchEdge" % i, "c%d.FROM -- T%d" % (i, i), "c%d.TO -- T%d" % (i, i), "c%d.GND -- GND" % i]
            hertz = lambda rpm: "%s..%s" % (si(0.98 * rpm * t["pulses"] / 60, "Hz"), si(1.02 * rpm * t["pulses"] / 60, "Hz"))  # noqa: E731
            runs += ["expect frequency T%d %s from 3.5s to 4s" % (i, hertz(t["speed"])), "expect frequency T%d %s from 7.5s to 8s" % (i, hertz(slower * t["speed"]))]
            held += ["expect volts T%d 4.9V.. from 3.1s to 4s" % i]
        if "PWM" in t["names"]:
            device += ["net W%d" % i, "u%d.PWM -- W%d" % (i, i)]
            harness += ["w%d: BenchPulses" % i, "w%d.VCC -- V5" % i, "w%d.GND -- GND" % i, "w%d.HI -- W%d" % (i, i)]
            begin = ["set w%d.hertz %s" % (i, si(t["hertz"], "Hz")), "set w%d.duty 100%%" % i, "set w%d.gap 0ns" % i]
            runs, held = begin + runs, begin + held
            between = lambda duty: t["slow"] + (t["speed"] - t["slow"]) * duty  # noqa: E731
            duties += ["at 0s set p%d.volts %s" % (i, si(t["nominal"], "V")), "set w%d.hertz %s" % (i, si(t["hertz"], "Hz")), "set w%d.duty 50%%" % i, "set w%d.gap 0ns" % i, "expect frequency T%d %s from 2.5s to 2.8s" % (i, hertz(between(0.5))),
                       "at 2.8s set w%d.duty 0%%" % i, "expect frequency T%d %s from 6s to 6.3s" % (i, hertz(between(0)))]
    first, t = several[0][2], several[0][2].told
    if any("TACH" in part.told["names"] for _, _, part in several):
        device, harness = ["net V5 5V"] + device, ["five: BenchSupply", "five.P -- V5", "five.N -- GND"] + harness
        runs, held, duties = (["set five.volts 5V"] + one if one else one for one in (runs, held, duties))
    text = "// What it takes while it starts, at speed, at its lowest voltage, and while something holds it; how fast it says that it turns.\nuse passive\nuse world/bench-supply\n"
    text += ("use world/bench-edges\n" if any("TACH" in part.told["names"] for _, _, part in several) else "") + "use %s\n\ndevice Test {\n    net GND ground\n" % first.path + "".join("    %s\n" % one for one in device) + "    harness {\n" + "".join("        %s\n" % one for one in harness)
    text += "    }\n    board { test-points none }\n}\n"
    for name, about, steps in (("runs for 8s", "The nominal voltage, and then the lowest", runs), ("held for 8s", "Something holds the blades for a second", held), ("duties for 6.3s", "Half of the duty, and none", duties)):
        if steps:
            text += "\n// %s.\nscenario %s {\n%s}\n" % (about, name, "".join("    %s\n" % one for one in steps))
    much = t["nominal"] * 2
    wrong = "// C003\n// Twice its voltage.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Wrong {\n    net MAIN %s\n    net GND ground\n    u: %s\n    u.PLUS -- MAIN\n    u.MINUS -- GND\n%s    harness {\n        s: BenchSupply\n        s.P -- MAIN\n        s.N -- GND\n    }\n    board { test-points none }\n}\n\nscenario on for 100ms {\n    at 0s set s.volts %s\n}\n" % (
        first.path, si(much, "V"), call(several[0][0], several[0][1], first), "    u.TACH -- t: Res(10k) -- GND\n" if "TACH" in [one[1] for one in first.table] else "", si(much, "V"))
    return {"main.nhl": text, "wrong/too-high.nhl": wrong}
