"""Oscillators with a logic output, with and without an enable, on model/oscillator."""

from case import case_name
from linear_regulator import in_shares, level_words, levels
from package import Part, call, derived_watts, words
from sheet import Missing, Product, number, plain, si

GROUP = "clock"
TITLE = "Oscillator"
ENABLES = ("Standby", "STANDBY", "ST", "EN", "E_D", "ENABLE", "nST", "nSTANDBY", "Tri_State", "TRI_STATE", "OE_ST")
HOLD = 100e3  # ohm, what holds an open enable


def build(sheet, row):
    p = Product(sheet, row)
    if p.text("waveform") != "cmos":
        raise Missing("a model for the waveform `%s`: it knows cmos" % p.text("waveform"))
    pins = p.pins(("OE",))
    pins, called = p.called(pins, OUT=("Output", "OUTPUT", "CLK_Out", "CLK_OUT", "CLK"), VCC=("Vdd", "VDD"), OE=ENABLES)
    kinds = {name: kind for name, kind, _ in pins}
    if kinds.get("OUT") != "output" or kinds.get("VCC") != "power-in" or [name for name, kind in kinds.items() if name not in ("OUT", "VCC", "OE") and kind not in ("ground", "no-connect")]:
        raise Missing("a model for its pins: it knows OUT, VCC, OE and ground")
    hertz, starts = p.need("frequency"), p.need("startup_time", ("most", "typical"))
    edge = next((one for one in p.lines("edge") if one.most or one.typical), None)
    if not edge or edge.condition.get("cl", "-") == "-":
        raise Missing("edge with its cl")
    farads = number(edge.condition["cl"])
    ohms = number(edge.most or edge.typical) / (2.2 * farads)
    steady, ages = (p.lines("stability") or [None])[0], (p.lines("aging") or [None])[0]
    if not steady or not steady.most:
        raise Missing("stability")
    ppm = number(steady.most) + (number(ages.most) if ages and ages.most else 0.0)
    line = (p.lines("supply_current") or [None])[0]
    if not line:
        raise Missing("supply_current")
    quiet, draws = number(line.typical or line.most), number(line.most or line.typical)
    duty = p.value("duty") or 0.5
    if p.lines("duty") and p.lines("duty")[0].least and p.lines("duty")[0].most and not p.lines("duty")[0].typical:
        duty = (number(p.lines("duty")[0].least) + number(p.lines("duty")[0].most)) / 2
    least, top, page = p.limit("operating", "VCC")
    if not least or not top:
        raise Missing("limits operating of its supply")
    shown = words(si(hertz, "Hz", 6))
    part = Part(p, "other", "%s, %s, CMOS output, %s to %s, %s" % (p.number, shown, words(least), words(top), case_name(p)))
    part.uses, part.color = ["model/oscillator"], "#c8c8cc"
    part.notes += called
    part.extra += ["param hertz frequency " + si(hertz, "Hz", 9), "param duty number " + plain(duty, 3), "param starts time " + si(starts, "s"), "param quiet current " + si(quiet, "A")]
    enable = "OE" in kinds
    if enable:
        active = p.text("enable_active")
        if active not in ("high", "low"):
            raise Missing("enable_active")
        idle = p.value("standby_current", ("typical", "most"))
        if idle is None:
            idle = quiet
            part.estimate("What it takes while OE holds it the document does not say: as much as while it runs is an estimate.")
        part.extra += ["param idle current " + si(idle, "A"), "param enable number %d" % (active == "high")]
        high, low = levels(p, "OE", number(least))
    else:
        part.extra.append("param idle current 0A")
    part.extra.append('stimulus off 0 -%s..%s bench -%s..%s "how far its frequency is off, in millionths"' % ((plain(ppm, 4),) * 4))
    opened = p.text("enable_open") if enable else None
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if name == "VCC":
            text = "draws %s operating %s..%s %s" % (si(draws, "A"), least, top, text)
            part.limits.append(("operating", "VCC", least, top, page))
        elif name == "OUT":
            text = "supply VCC drive %s %s" % (si(ohms, "ohm"), text)
        elif name == "OE":
            words_ = level_words(p, "OE", "VCC")
            text = "%s %s %s" % (words_ if in_shares(p) else "supply VCC " + words_, text, "optional" if opened else "required")
        part.pin(name, kind, pads, text)
    part.needs.append("need decoupling VCC 100nF within 3mm")
    if opened:
        up = (opened == "on") == (active == "high")
        ohms_ = p.value("enable_ohms") or HOLD
        part.model.append("resistor hold %s ohms %s" % ("VCC OE" if up else "OE GND", si(ohms_, "ohm")))
        if not p.value("enable_ohms"):
            part.estimate("How strongly an open OE is held is an estimate, %s." % words(si(HOLD, "ohm")))
    part.behavior = ['behavior "model/oscillator/oscillator.c" { symbol oscillator_model; supply VCC on %s off %s }' % (si(0.95 * number(least), "V"), si(0.9 * number(least), "V"))]
    part.notes.append("The resistance of its output is what makes an edge of %s with %s, 2.2 R C." % (words(edge.most or edge.typical), words(edge.condition["cl"])))
    part.notes.append("A piece may be off by %s millionths, its first year included; `off` turns that. Left out: its jitter." % plain(ppm, 4))
    part.estimate("The voltage from which on it works, a twentieth below the lowest supply, is an estimate.")
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    if "theta-ja" in part.ratings:
        derived_watts(part)
    part.draw([one[0] for one in part.table])
    part.told = dict(hertz=hertz, starts=starts, quiet=quiet, ppm=ppm, enable=enable, active=p.text("enable_active"), opened=opened, volts=number(least) if number(least) >= 1.65 else max(number(least), 1.8),
                     top=number(top), levels=levels(p, "OE", 1.0) if enable and in_shares(p) else (high, low) if enable else None, shares=enable and in_shares(p), absolute=p.limit("absolute", "VCC")[1],
                     grounds=[name for name, kind, _ in pins if kind == "ground"])
    return part


def board(name, group, part, volts, title):
    t = part.told
    out = "use passive\nuse logic/sn74lvc1g34\nuse world/bench-supply\nuse %s\n\ndevice %s {\n    net GND ground\n    net V %s\n    net CLOCK\n    net TWICE\n" % (part.path, title, si(volts, "V"))
    out += "    x: %s\n    x.VCC -- V\n%s    x.OUT -- CLOCK\n    // Somebody has to hear it.\n    g: Sn74lvc1g34\n    g.VCC -- V\n    g.GND -- GND\n    g.A -- CLOCK\n    g.Y -- TWICE -- t: TestPoint\n" % (
        call(name, group, part), "".join("    x.%s -- GND\n" % one for one in t["grounds"]))
    out += "    net E\n    x.OE -- E\n" if t["enable"] else ""
    out += "    harness {\n        s: BenchSupply\n        s.P -- V\n        s.N -- GND\n" + ("        e: BenchSupply\n        e.P -- E\n        e.N -- GND\n" if t["enable"] else "")
    return out + "    }\n    board { test-points none }\n}\n"


def bench(names):
    """It is there after its time, at its frequency and as far off as it may be, and gone while its enable holds it."""
    name, group = names[0]
    part = group[0]
    t = part.told
    volts = t["volts"]
    ms = lambda v: plain(v, 8)
    starts = 1e3 * t["starts"]
    # Long enough for a thousand periods, or for thirty of a slow one.
    look = max(0.05, 3e4 / t["hertz"])
    near = lambda off: "%s..%s" % tuple(si(t["hertz"] * (1 + side * (30 / (t["hertz"] * look)) + 1e-6 * off), "Hz", 9) for side in (-1, 1))
    begin = starts + 0.2
    steps = ["set s.volts %s" % si(volts, "V"), "expect pulses CLOCK 0 from 0ms to %sms" % ms(0.95 * starts), "expect frequency CLOCK %s from %sms to %sms" % (near(0), ms(begin), ms(begin + look)),
             "expect current s %s.. from %sms to %sms" % (si(0.9 * t["quiet"], "A"), ms(begin), ms(begin + look))]
    now = begin + look
    if t["enable"]:
        scale = volts if t["shares"] else 1.0
        high, low = (one * scale for one in t["levels"])
        on, off = (high * 1.01, low * 0.99) if t["active"] == "high" else (low * 0.99, high * 1.01)
        steps += ["set e.volts %s" % si(on, "V", 4), "at %sms set e.volts %s" % (ms(now), si(off, "V", 4)), "expect pulses CLOCK 0 from %sms to %sms" % (ms(now + 0.01), ms(now + 0.1 + 0.95 * starts)),
                  "at %sms set e.volts %s" % (ms(now + 0.1), si(on, "V", 4)), "expect frequency CLOCK %s from %sms to %sms" % (near(0), ms(now + 0.3 + starts), ms(now + 0.3 + starts + look))]
        now += 0.3 + starts + look
    text = "// Nothing before its time; then its frequency%s.\n" % (", nothing while OE holds it, and its frequency again" if t["enable"] else "") + board(name, group, part, volts, "Test")
    text += "\nscenario runs for %sms {\n" % ms(now) + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    # The gate beside it bears 6.5 V.
    high = 1.1 * t["top"]
    files["wrong/too-high.nhl"] = "// %s\n// A tenth more than the highest supply that it is made for.\n" % ("C004" if t["absolute"] and high > number(t["absolute"]) else "C003") + board(name, group, part, high, "Wrong")
    return files
