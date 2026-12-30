"""Converters that step down and up with four switches in the part."""

import math
from case import case_name
from package import Part, lockout, words
from sheet import Missing, Product, plain, number, si
from step_up import ENABLES, behind, bench, finish, ground, named, outputs, place, soft, steady, supplies, typical_of

GROUP = "power"
TITLE = "Buck-boost converter"


def build(sheet, row):
    p = Product(sheet, row)
    pins, called = p.called(p.pins(), EN=ENABLES, L1=("LX1",), L2=("LX2",))
    has = named(pins)
    for what in ("vin", "l1", "l2", "vout", "en"):
        if not has[what]:
            raise Missing("a model for a converter without a pin %s, or with another name for it" % what.upper())
    if (has["l1"], has["l2"]) != ("L1", "L2"):
        raise Missing("a model for a coil at %s and %s" % (has["l1"], has["l2"]))
    if has["comp"]:
        raise Missing("a model for a network at its COMP pin")
    hertz, gnd = steady(p), ground(pins)
    ohms = {one: p.need(one) for one in ("in_high_ohms", "in_low_ohms", "out_low_ohms", "out_high_ohms")}
    most = p.need("switch_limit", ("typical", "least", "most"))
    aim, volts, fixed = outputs(p, (3.3, 5.0, 12.0), 0)
    if not fixed and not has["fb"]:
        raise Missing("a pin FB")
    henries, farads = typical_of(p, "inductor"), typical_of(p, "output_capacitor")
    amps = p.limit("amps")[1]
    if not amps:
        raise Missing("limits amps")
    part = Part(p, "regulator", "%s, buck-boost, %s%s, %s" % (p.number, words(amps), ", " + words(si(aim, "V")) if fixed else "", case_name(p)))
    part.uses = ["passive", "model/four-switch", "model/step-down", "model/buckboost"]
    part.notes += called
    least_in, top_in, on = place(part, pins, has, (has["l1"], has["l2"]), fixed)
    supply = min(max(1.15 * least_in, 0.8 * aim), 0.95 * top_in)
    ripple = supply * (1 - supply / aim) / (henries * hertz) if supply < aim else 0
    mean = most - ripple / 2
    if mean < 0.2 * most:
        raise Missing("an inductor that fits its frequency")
    flow = min(0.7 * mean * min(supply / aim, 1), number(amps))
    zero = aim / flow * min(supply / aim, 1) ** 2 / (2 * math.pi * henries)
    cross = min(hertz / 30, zero / 6)
    gain, lag = 2 * math.pi * farads * cross * aim / volts, 10 / (2 * math.pi * cross)
    quiet, own, off = supplies(part, has)
    rises = soft(part)
    gates = 0.18e-9 * most
    top = p.limit("absolute", has["vout"])[1]
    stop = 0.98 * number(top) if top else 1.1 * aim
    part.estimate("Estimates: how strongly it answers (one volt missing at %s asks for %s, which makes the loop cross at %s with the coil and the capacitor of the maker's example), "
                  "what each edge costs (10 ns times voltage and current, and %s charged to the higher voltage in each period), its bursts with little load (0.2 to 1.2 %% above its "
                  "voltage, 0.15 of its limit), and a tenth of its limit with which it starts." % (has["fb"] or has["vout"], words(si(gain, "A")), words(si(cross, "Hz", 2)), words(si(gates, "F"))))
    part.notes.append("The %s that its document promises at the output are not watched: only the limit of its switches, %s in the coil, holds the current." % (words(amps), words(si(most, "A"))))
    part.notes.append("Left out: a mode for an input near the output, in which both ends of the coil switch.")
    if has["pg"]:
        part.estimate("From which output on %s says that all is well is an estimate, 93 %%." % has["pg"])
    values = [("feedback voltage", si(volts, "V", 5)), ("hertz frequency", si(hertz, "Hz", 4)), ("gain number", plain(gain, 3)), ("lag time", si(lag, "s")), ("coil inductance", si(henries, "H")), ("most current", si(mean, "A")),
              ("rise time", si(rises, "s")), ("stop voltage", si(stop, "V", 4)), ("skips number", "0" if p.text("light_load") == "fixed" else "1"), ("quiet current", si(quiet, "A")), ("quiet_out current", si(own, "A")),
              ("rest_amps current", si(off, "A")), ("edge time", "10ns"), ("gates capacitance", si(gates, "F"))]
    part.extra += ["param %s %s" % one for one in values]
    less = lambda one: si(max(ohms[one] - 0.001, 0.001), "ohm")
    part.model += ["bridge down %s HALF %s hertz %s ron_high %s ron_low %s vf 0.7V on 0" % (has["vin"], gnd, si(hertz, "Hz", 4), less("in_high_ohms"), less("in_low_ohms")),
                   "bridge up %s L2 %s hertz %s ron_high %s ron_low %s vf 0.7V on 0" % (has["vout"], gnd, si(hertz, "Hz", 4), si(ohms["out_high_ohms"], "ohm"), si(ohms["out_low_ohms"], "ohm")),
                   "resistor sense HALF L1 ohms 1mohm", "capacitor node1 L1 %s farads 100pF esr 50ohm" % gnd, "capacitor node2 L2 %s farads 100pF esr 50ohm" % gnd,
                   "load self %s %s amps %s volts_min %s" % (has["vin"], gnd, si(off, "A"), si(min(1.0, 0.3 * least_in), "V")), "load held %s %s amps 0A volts_min 0.5V" % (has["vout"], gnd)]
    part.needs = ["need decoupling %s %s within 5mm" % (has["vin"], part.capacitor(si(p.value("input_capacitor", ("typical", "least", "most")) or 10e-6, "F")))]
    behind(part, has, farads, aim)
    starts, ends = lockout(part, least_in, None)
    part.behavior = ['behavior "model/four-switch/four.c" { symbol four_switch_model; supply %s on %s off %s }' % (has["vin"], si(starts, "V"), si(ends, "V"))]
    part.told = dict(aim=aim, volts=volts, fixed=fixed, supply=supply, flow=flow, henries=henries, farads=farads, rises=rises, off=off, quiet=quiet + own, diode=False, hertz=hertz, good=on,
                     low=min(ohms.values()) * 2, high=min(ohms.values()) * 2, four=True)
    finish(part, has, pins)
    return part
