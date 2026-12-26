"""Load switches from one input to one output, with a fixed current limit or none."""

from case import case_name
from linear_regulator import KNOWN, levels, near
from package import Part, call, derived_watts, stocked, words
from sheet import Missing, Product, ends, number, plain, si, split

GROUP = "power"
TITLE = "Load switch"
NEAR = 0.08


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    of = {kind: [name for name, k, _ in pins if k == kind] for kind in ("power-in", "power-out", "ground", "input", "analog", "open-drain", "passive")}
    if int(p.value("switches", default=1)) != 1 or len(of["power-in"]) != 1 or len(of["power-out"]) != 1 or not of["ground"] or len(of["input"]) > 1:
        raise Missing("a model for these pins: one input, one output, ground and at most one enable")
    if p.lines("limit_constant") or p.lines("limit_set"):
        raise Missing("a model for a current limit that a resistor sets")
    vin, vout, gnd = of["power-in"][0], of["power-out"][0], of["ground"][0]
    enable = (of["input"] or [None])[0]
    # `True`: it is on while its enable pin is low.
    turned = bool(enable) and p.text("enable_active", default="high") == "low"
    if turned and enable not in KNOWN:
        raise Missing("a model for an enable pin with the name " + enable)
    amps = p.limit("amps")
    if not amps[1]:
        raise Missing("limits amps")
    table = [(number(line.condition["vin"]), line) for line in p.lines("on_ohms") if line.condition.get("vin", "-") != "-" and (line.typical or line.most)]
    if not table:
        raise Missing("on_ohms with its vin")
    # The simulated switch has one resistance: that at 5 V, or at the voltage of the table that is next to it.
    at, line = min(table, key=lambda one: abs(one[0] - 5))
    ohms = number(line.typical or line.most)
    part = Part(p, "other", "%s, %s, %s, %s, %s" % (p.number, words(ends_text(p, vin)[1]), words(amps[1]), words(si(ohms, "ohm")), case_name(p)))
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
    low, top, page = ends_text(p, vin)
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
    if limit is None:
        limit = 20 * number(amps[1])
        part.notes.append("It has no current limit: here a short gets twenty times its rating, and S003 says so.")

    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if name == vin:
            text = "operating %s..%s %s" % (low or "", top, text)
            part.limits.append(("operating", vin, low or "", top, page))
        elif name == vout:
            text = "operating 0V..%s %s" % (top, text)
            part.limits.append(("operating", vout, "", "", "-"))
        elif name == enable:
            high, down = levels(p, enable)
            text = "vih %s vil %s %s" % (si(high, "V"), si(down, "V"), text) + ("" if p.value("enable_ohms") else " required")
        elif kind in ("analog", "open-drain", "passive"):
            text += " optional"
        part.pin(name, kind, pads, text.strip())
    found = p.lines("input_capacitor")
    if found and (found[0].typical or found[0].least):
        part.needs.append("need decoupling %s %s within 4mm" % (vin, part.capacitor(found[0].typical or found[0].least)))
    if enable:
        part.extra.append('param open-while-%s text "%s %s: %s"' % ("high" if turned else "low", vin, vout, enable))
    row_of = "ldo pass %s %s %s %s volts %s dropout_ohms %s limit %s%s iq %s" % (
        vin, vout, gnd, "GO" if turned else enable or vin, si(highest, "V"), part.atom("ron", si(ohms, "ohm")), part.atom("limit", si(limit, "A")),
        " short " + part.atom("short", si(foot, "A")) if foot and foot < limit else "", part.atom("iq", si(iq - rest, "A", 4)))
    if enable:
        row_of += " en_volts " + ("0.5V" if turned else si(sum(levels(p, enable)) / 2, "V"))
    part.model.append(row_of + " out_ohms 0.1mohm line 0" + (" soft_start " + si(ramp, "s") if ramp else ""))
    if p.text("reverse") != "blocked":
        part.model.append("diode back %s %s is 1e-9A rs %s" % (vout, vin, part.atom("back", si(ohms / 2, "ohm", 2))))
        part.estimate("The body diode of its transistor, from the output to the input, is an estimate.")
    if p.value("enable_ohms"):
        part.model.append("resistor en_pull %s %s ohms %s" % (enable, vin if (p.text("enable_open", default="off") == "on") != turned else gnd, si(p.value("enable_ohms"), "ohm", 4)))
    drain = p.value("discharge_ohms")
    if drain and enable in KNOWN:
        # A discharge pin of its own is joined with the output on the board, or left open.
        own = next((name for name in ("QOD",) if name in of["passive"] + of["analog"] + of["power-in"]), None)
        part.model.append("switch discharge %s %s ron %s roff 1Gohm" % (own or vout, gnd, si(drain, "ohm", 4)))
    elif drain:
        part.notes.append("Left out: that %s take the charge from its output while it is off." % words(si(drain, "ohm")))
    if turned:
        part.model.append("supply go GO %s volts 0V ohms 1kohm" % gnd)
    if turned or (drain and enable in KNOWN):
        part.behavior = ['behavior "model/ldo/%s" { symbol %s; supply %s on 0.9V off 0.8V }' % ((("low.c", "ldo_low") if turned else ("discharge.c", "ldo_discharge")) + (vin,))]
        part.uses.append("model/ldo")
    if rest:
        part.model.append("load self %s %s amps %s volts_min 0.8V" % (vin, gnd, si(rest, "A")))
    idle = [name for name in of["analog"] + of["open-drain"] + of["passive"] if name != "QOD"]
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
    part.told = dict(vin=vin, vout=vout, grounds=of["ground"], enable=enable, amps=number(amps[1]), at=at, line=line, ohms=ohms, iq=iq, rest=rest, top=number(top),
                     ramp=(ramp or 0.0) * at / highest, iq_line=p.lines("quiescent_current")[0], rest_line=(p.lines("shutdown_current") or [None])[0],
                     absolute=p.limit("absolute", vin)[1], limited=bool(p.lines("limit_current")), high=levels(p, enable)[0] if enable else 0.0, turned=turned,
                     theta=p.high("theta-ja"))
    return part


def ends_text(p, vin):
    low, top, page = p.limit("operating", vin)
    if not top:
        raise Missing("limits operating " + vin)
    return low, top, page


def bench(names):
    """It comes on with its slope, carries its current, and takes next to nothing while it is off."""
    device, harness, steps, last = [], [], [], 0.0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            up = min(t["at"], t["top"])
            device += ["net V%s %s" % (n, si(up, "V", 4)), "net O%s" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.%s -- V%s" % (n, t["vin"], n), "u%s.%s -- O%s" % (n, t["vout"], n),
                       "O%s -- c%s: Cap(1uF, volts: 50V) -- GND" % (n, n)] + ["u%s.%s -- GND" % (n, one) for one in t["grounds"]]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "a%s: BenchLoad" % n, "a%s.P -- O%s" % (n, n), "a%s.N -- GND" % n]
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
            steps.append("expect current s%s %s..%s from %sms to %sms" % (n, si(a, "A", 4), si(b + 1e-7, "A", 4), ms(now - 0.001), ms(now)))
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
                    steps.append("expect current s%s %s..%s from %sms to %sms" % (n, si(a, "A", 4), si(b * 1.001, "A", 4), ms(now - 0.002), ms(now)))
            last = max(last, now)
    text = "// It comes on with its slope, carries its rated current, and is switched off.\n"
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario switches for %sms {\n" % plain(float(int(last * 1e3) + 1), 9) + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text, "wrong/too-much-current.nhl": wrong(names[0][0], names[0][1], False)}
    if names[0][1][0].told["absolute"]:
        files["wrong/too-high.nhl"] = wrong(names[0][0], names[0][1], True)
    return files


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
         "".join("    u.%s -- GND\n" % one for one in t["grounds"]), t["vout"], "    OUT -- r: Res(100k) -- GND\n" if high else "", "" if high else load, "" if high else scenario)
