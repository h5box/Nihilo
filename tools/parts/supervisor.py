"""Chips that watch their own supply and hold a reset, with or without an input for a button."""

from case import case_name
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si, split

GROUP = "monitor"
TITLE = "Reset"
# Names that model/reset/reset.c knows.
OUTPUTS, BUTTONS = ("RESET", "NRESET", "RST", "NRST", "RESETB", "OUT"), ("MR", "NMR")


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    of = {kind: [name for name, k, _ in pins if k == kind] for kind in ("power-in", "ground", "output", "open-drain", "input", "analog")}
    outs = of["output"] + of["open-drain"]
    if p.text("senses", default="supply") != "supply":
        raise Missing("a model for a chip that watches a pin and not its supply")
    if p.lines("watchdog_time"):
        raise Missing("a model for its watchdog")
    if len(of["power-in"]) != 1 or not of["ground"] or len(outs) != 1 or outs[0] not in OUTPUTS or any(name not in BUTTONS for name in of["input"]):
        raise Missing("a model for these pins: a supply, ground, one output for the reset, and at most a button")
    if p.text("active", default="low") != "low":
        raise Missing("a model for a reset that is high")
    vdd, gnd, out = of["power-in"][0], of["ground"][0], outs[0]
    button = (of["input"] or [None])[0]

    line = (p.lines("threshold") or [None])[0]
    if not line:
        raise Missing("threshold")
    off = number(line.typical) if line.typical else (number(line.least) + number(line.most)) / 2 if line.least and line.most else None
    if off is None:
        raise Missing("threshold, typical or both ends")
    on, over = p.value("threshold_rise"), p.lines("hysteresis")
    delays = [one for one in p.lines("delay") if one.condition.get("ct", "-") in ("-", "open")]
    if not delays:
        raise Missing("delay without a capacitor")
    delay = delays[0]
    wait = number(delay.typical) if delay.typical else (number(delay.least) + number(delay.most)) / 2 if delay.least and delay.most else None
    if not wait:
        raise Missing("delay, typical or both ends")
    part = Part(p, "logic", "%s, %s, %s, %s" % (p.number, words(si(off, "V", 4)), "open drain" if of["open-drain"] else "push-pull", case_name(p)))
    part.uses = ["passive", "model/reset", "monitor/tps3823"]
    if on is None and over:
        text = over[0].typical or over[0].most
        on = off + number(text) * (off if text.endswith("%") else 1)
    if on is None or on <= off:
        on = off * 1.005
        part.estimate("The document does not say how far above the threshold it lets go: half a percent is an estimate.")

    supply = p.lines("supply_current")
    if not supply:
        raise Missing("supply_current")
    takes = number(supply[0].typical or supply[0].most)
    low = p.lines("output_low")
    if not low or low[0].condition.get("isink", "-") == "-":
        raise Missing("output_low with its isink")
    ron = number(low[0].most or low[0].typical) / number(low[0].condition["isink"])
    drive = ron
    high = p.lines("output_high")
    if of["output"] and high and high[0].condition.get("isource", "-") != "-" and high[0].condition.get("vcc", "-") != "-":
        text, vcc = high[0].least or high[0].typical, number(high[0].condition["vcc"].split("..")[0])
        volts = number(text) * (vcc if "xVCC" in text else 1)
        drive = max((vcc - volts) / number(high[0].condition["isource"]), 1.0)
    elif of["output"]:
        raise Missing("output_high with its isource and vcc")

    top = None
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if name == vdd:
            least, top, page = p.limit("operating", vdd)
            if not top:
                raise Missing("limits operating " + vdd)
            part.limits.append(("operating", vdd, least or "", top, page))
            text = "operating %s..%s %s" % (least or "", top, text)
            if supply[0].most:
                text = "draws %s " % supply[0].most + text
        elif name == out:
            text = "supply %s drive %s %s" % (vdd, si(drive, "ohm"), text)
        elif name == button:
            text = "supply %s vih 0.7 vil 0.3 %s" % (vdd, text) + (" required" if not p.value("manual_ohms") else "")
        elif kind in ("analog", "input"):
            text += " optional"
        part.pin(name, kind, pads, text.strip())
    part.needs.append("need decoupling %s 100nF within 4mm" % vdd)
    if of["open-drain"]:
        part.needs.append("need pull-up %s 10k" % out)
    ends = (number(delay.least) if delay.least else wait, number(delay.most) if delay.most else wait)
    ends = "%s..%s" % (si(min(ends[0], wait), "s"), si(max(ends[1], wait), "s"))
    part.extra.append('stimulus delay %s %s bench %s "how long the reset stays once all is well"' % (si(wait, "s"), ends, ends))
    part.model.append("switch low %s %s ron %s roff 1Gohm closed 1" % (out, gnd, si(ron, "ohm")))
    if button and p.value("manual_ohms"):
        part.model.append("resistor mr_pull %s %s ohms %s" % (vdd, button, si(p.value("manual_ohms"), "ohm")))
    if button:
        part.estimate("The levels of %s are an estimate, three and seven tenths of the supply." % button)
    part.model.append("load self %s %s amps %s volts_min 1V" % (vdd, gnd, si(takes, "A")))
    # Written out, so that two thresholds are two parts: a knob and the supply of a model have no parameters.
    part.behavior = ['behavior "model/reset/reset.c" { symbol supervisor_model; supply %s on %s off %s }' % (vdd, si(on, "V", 5), si(off, "V", 5))]
    first = p.value("valid_from")
    part.notes.append("Left out: %sthat a dip has to last %s to be seen." % (
        "that its output is undefined below %s, where it is low here, and " % words(si(first, "V")) if first else "", words(si(p.value("glitch"), "s")) if p.value("glitch") else "some microseconds"))
    if of["analog"]:
        part.notes.append("Left out: what the pins %s do; the delay is that with nothing at them." % ", ".join(of["analog"]))
    part.rate_as_read("junction", "ambient", "theta-ja", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    part.told = dict(vdd=vdd, grounds=of["ground"], out=out, button=button, on=on, off=off, wait=wait, top=number(top), takes=takes, supply=supply[0],
                     open=bool(of["open-drain"]), absolute=p.limit("absolute", vdd)[1], bears=p.limit("absolute", out)[1])
    return part


def bench(names):
    """The supply comes up slowly, sags to just above the threshold and to just below it; then the button."""
    device, harness, steps = [], [], []
    last = 0.0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            up = min(max(1.1 * t["on"], 1.0), t["top"])
            device += ["net V%s %s" % (n, si(up, "V", 4)), "net R%s" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.%s -- V%s" % (n, t["vdd"], n), "u%s.%s -- R%s" % (n, t["out"], n)]
            device += ["u%s.%s -- GND" % (n, one) for one in t["grounds"]]
            device.append("V%s -- up%s: Res(100k) -- R%s" % (n, n, n) if t["open"] else "R%s -- r%s: Res(1M) -- GND" % (n, n))
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n]
            wait = t["wait"] * 1e3
            here = "expect volts R%s %%s from %%sms to %%sms" % n
            good, bad = "%s..%s" % (si(0.8 * t["off"], "V", 4), si(1.01 * up, "V", 4)), "0V..%s" % si(0.12 * up, "V", 4)
            ms = lambda v: plain(v, 9)
            # The threshold is passed on the way up; what the document does not know of 1 V and less is no part of the test.
            rise = 100 * t["on"] / up + 10
            done = rise + wait
            steps += ["set s%s.volts 0V" % n, "at 10ms set s%s.volts %s over 100ms" % (n, si(up, "V", 4)),
                      here % (bad, ms(rise - 2), ms(max(done * 0.98, rise - 1))), here % (good, ms(max(done, 110) * 1.02 + 1), ms(max(done, 110) * 1.02 + 9))]
            now = max(done, 110) * 1.02 + 10
            if t["supply"].typical:
                steps.append("expect current s%s %s..%s from %sms to %sms" % (n, si(0.9 * t["takes"], "A", 4), si(1.1 * t["takes"] + (0 if t["open"] else up / 1e6) + 1e-7, "A", 4), ms(now - 5), ms(now)))
            steps += ["at %sms pulse s%s.volts %s for 1ms" % (ms(now), n, si(1.004 * t["off"], "V", 5)), here % (good.replace(si(0.8 * t["off"], "V", 4), si(0.75 * t["off"], "V", 4)), ms(now), ms(now + 4))]
            now += 5
            steps += ["at %sms pulse s%s.volts %s for 1ms" % (ms(now), n, si(0.996 * t["off"], "V", 5)), here % (bad, ms(now + 0.9), ms(now + 1 + 0.98 * wait)), here % (good, ms(now + 2 + 1.02 * wait), ms(now + 4 + 1.02 * wait))]
            now += 5 + 1.02 * wait
            if t["button"]:
                device += ["net M%s" % n, "u%s.%s -- M%s" % (n, t["button"], n)]
                harness += ["m%s: BenchSupply" % n, "m%s.P -- M%s" % (n, n), "m%s.N -- GND" % n]
                steps += ["set m%s.volts 0V" % n, "at 10ms set m%s.volts %s over 100ms" % (n, si(up, "V", 4)), "at %sms pulse m%s.volts 0V for 5ms" % (ms(now), n),
                          here % (bad, ms(now + 1), ms(now + 5 + 0.98 * wait)), here % (good, ms(now + 6 + 1.02 * wait), ms(now + 8 + 1.02 * wait))]
                now += 9 + 1.02 * wait
            last = max(last, now)
    text = "// The supply comes up slowly, dips to 0.4 % above the threshold and to 0.4 % below it.\n"
    text += "use passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario watches for %sms {\n" % plain(float(int(last) + 2), 9) + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    if names[0][1][0].told["absolute"]:
        files["wrong/too-high.nhl"] = too_high(names[0][0], names[0][1])
    return files


def too_high(name, group):
    part, t = group[0], group[0].told
    volts = 1.1 * number(t["absolute"])
    return """// C004%s
// A tenth more than its supply pin bears.
use passive
use %s
use world/bench-supply

device Wrong {
    net MAIN %s
    net R
    net GND ground
    u: %s
    u.%s -- MAIN
%s    u.%s -- R
    %s
%s    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
""" % (" C010" if t["open"] and t["bears"] and volts > number(t["bears"]) else "", part.path, si(volts, "V", 4), call(name, group, part), t["vdd"], "".join("    u.%s -- GND\n" % one for one in t["grounds"]), t["out"],
       "MAIN -- up: Res(100k) -- R" if t["open"] else "R -- r: Res(1M) -- GND", "    u.%s -- MAIN\n" % t["button"] if t["button"] else "")
