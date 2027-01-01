"""Step-down converters whose loop lies inside, with both switches in the part or with a diode on the board."""

import math
import os
from case import case_name
from linear_regulator import levels
from package import Part, call, derived_watts, lockout, words
from sheet import Missing, Product, number, plain, si, table
from step_up import ENABLES

GROUP = "power"
TITLE = "Step-down converter"
# The names that model/step-down/buck.c knows.
NAMES = {"vin": ("VIN", "IN", "PVIN"), "sw": ("SW", "LX", "PH", "VSW"), "fb": ("FB", "VSENSE", "VFB", "FEEDBACK"),
         "en": ("EN", "EN_UVLO", "EN_SYNC", "CE", "RUN", "ON_OFF"), "pg": ("PG", "PGOOD", "PWRGD"), "ss": ("SS", "SS_TR"),
         "boot": ("BOOT", "BST", "BS", "CB", "CBOOT", "VBST", "BOOST"), "comp": ("COMP", "ITH", "VC"), "vcc": ("VCC", "BP", "VREG", "VREG5", "INTVCC", "VDD"), "rt": ("RT", "RT_CLK", "RT_SYNC", "FREQ", "RON", "FS")}


# Inputs that choose between frequencies, voltages or ways to go through light load. The bench ties them low.
MODES = table(os.path.join(os.path.dirname(os.path.abspath(__file__)), "modes.csv"))
CHOICES = ("MODE", "SYNC", "MODE_SYNC", "PSM", "PFM", "FSW", "DEF", "FPWM", "STOP")


def build(sheet, row):
    p = Product(sheet, row)
    pins, called = p.pins(), []
    if not any(name in NAMES["vin"] for name, _, _ in pins):
        # Some call the supply VCC, which is an inner one elsewhere.
        pins, called = p.called(pins, VIN=[name for name, kind, _ in pins if name == "VCC" and kind == "power-in"])
    pins, more = p.called(pins, EN=ENABLES, FB=("VOUT_FB",))
    called += more
    has = {what: next((name for name, _, _ in pins if name in names), None) for what, names in NAMES.items()}
    bypass = None
    if has["comp"] and dict((name, kind) for name, kind, _ in pins)[has["comp"]] == "power-out":
        # The same letters, and behind them no amplifier but the supply of its own switch.
        bypass, has["comp"] = has["comp"], None
    for what in ("vin", "sw", "fb"):
        if not has[what]:
            raise Missing("a model for a converter without a pin %s, or with another name for it" % what.upper())
    outside = bool(has["comp"]) or p.text("compensation") == "outside"
    strong, moves = p.value("amplifier_gm"), p.value("power_gm")
    if outside and (not has["comp"] or not strong or not moves):
        raise Missing("a pin COMP, amplifier_gm and power_gm, for a network at that pin")
    diode = p.text("rectifier") == "diode"
    fixed = p.value("output_voltage")
    volts = fixed or p.value("feedback_voltage")
    if not volts:
        raise Missing("feedback_voltage")
    speed = (p.lines("frequency") or [None])[0]
    if not speed:
        raise Missing("frequency")
    hertz = number(speed.typical or speed.most or speed.least)
    rt = speed.condition.get("rt", "-")
    rt = number(rt) if rt not in ("-", "open") else None
    if rt and not has["rt"]:
        raise Missing("a model for a resistor that sets the frequency at a pin of this name")
    modes = [row for row in MODES if row["sheet"] == "%s/%s" % (sheet.family, sheet.name)]
    if modes and not (has["vcc"] and any(name == "MODE" for name, _, _ in pins)):
        raise Missing("a pin MODE and an inner supply, for the divider that chooses")
    amps = p.limit("amps")
    if not amps[1]:
        raise Missing("limits amps")
    saturated = p.value("saturation_volts")
    high, low = 0.01 if saturated else p.need("high_ohms"), None if diode else p.need("low_ohms")
    most, valley = (p.value(item, ("typical", "least", "most")) for item in ("high_limit", "low_limit"))
    if not most and not valley:
        raise Missing("high_limit or low_limit")
    least_in, top_in, page = p.limit("operating", has["vin"])
    if not least_in or not top_in:
        raise Missing("limits operating " + has["vin"])
    coil, out = (p.lines("inductor") or [None])[0], (p.lines("output_capacitor") or [None])[0]
    if not coil or not out:
        raise Missing("inductor and output_capacitor, the maker's example")
    henries, farads = number(coil.typical or coil.least or coil.most), number(out.typical or out.least or out.most)
    aim = coil.condition.get("vout", "-")
    aim = fixed or (number(aim.split("..")[0] or aim.split("..")[-1]) if aim != "-" else 3.3)
    rises, current = p.value("softstart_time"), p.value("softstart_current")
    if current and has["ss"]:
        rises = 1e-3
    else:
        rises = rises or 1e-3

    part = Part(p, "regulator", "%s, step-down, %s, %s%s, %s" % (p.number, words(top_in), words(amps[1]), ", " + words(si(fixed, "V")) if fixed else "", case_name(p)))
    part.uses = ["passive", "model/step-down", "model/converter"]
    part.notes += called
    if saturated:
        part.estimate("Its switch is a bipolar one and loses %s whatever flows, as the document has it for one current; that it is no less with less is an estimate." % words(si(saturated, "V")))
    if not p.value("softstart_time") and not (current and has["ss"]):
        part.estimate("How long its soft start takes is an estimate, 1 ms.")
    # So quick that the crossing lies at a fifteenth of the frequency with the maker's example: what looks once in a period can hold no more.
    cross = hertz / 15
    gain = 2 * math.pi * farads * cross * aim / volts
    lag = 15 / (2 * math.pi * cross)
    skips = p.text("light_load") != "fixed"
    kind = p.text("overload")
    patience, rest = 0.0, 0.0
    if kind in ("hiccup", "latch"):
        patience, rest = 50e-6, p.value("hiccup_wait") or 10 * rises
        if kind == "latch":
            rest = 1000.0
        elif not p.value("hiccup_wait"):
            part.estimate("How long it rests after a short is an estimate, ten times its soft start.")
    elif kind == "foldback":
        part.notes.append("Left out: that it lowers its limit or its frequency in a short.")
    edge, charge = 10e-9, 4e-9 * number(amps[1])
    shortest = p.value("on_time_least", ("typical", "most", "least"))
    widest = p.value("duty_most", ("typical", "least", "most"))
    off_time = p.value("off_time_least", ("typical", "most", "least"))
    if not widest:
        widest = 1 - off_time * hertz if off_time else 0.98
    if outside:
        # As strong as makers name it where they do: 80 dB.
        ohms = 10e3 / strong
        # Its lowest voltage is where pulses are left out; a pulse then has a twentieth of its rating.
        low_comp, idle = 0.5, 0.05 * number(amps[1]) if skips else 0.0
        network = [("comp_gain number", "10000"), ("comp_ohms resistance", si(ohms, "ohm")), ("comp_hurry voltage", si(0.1 * volts, "V")), ("comp_low voltage", si(low_comp, "V")),
                   ("comp_none voltage", si(low_comp - idle / moves, "V", 4)), ("comp_amps number", plain(moves, 4))]
        part.estimate("Its amplifier gives %s for a volt and its switch %s for a volt at %s, as the document has them. Estimates: that the first amplifies 10000 times without a network, that it gives no more from a tenth of its voltage missing on, "
                      "that %s goes down to 0.5 V, where %s, and what each edge costs (10 ns times input voltage and current, and %s)%s." % (
                          words(si(strong, "A")), words(si(moves, "A")), has["comp"], has["comp"], "pulses with a twentieth of its rating are left out" if skips else "no current is asked for", words(plain(charge * 1e9, 3) + "nC"),
                          "" if shortest else ", and the shortest pulse, 100 ns"))
        part.notes.append("The network at %s decides how quickly it answers and whether it holds still: the model takes the one that is on the board. Left out: the ramp that its document adds to the current." % has["comp"])
    else:
        part.estimate("Estimates: how strongly it answers (one volt missing at %s asks for %s, which makes the loop cross at a fifteenth of its frequency with the coil and "
                      "the capacitor of the maker's example), and what each edge costs (10 ns times input voltage and current, and %s)%s." % (
                          has["fb"], words(si(gain, "A")), words(plain(charge * 1e9, 3) + "nC"), "" if shortest else ", and the shortest pulse, 100 ns"))
    good = (p.value("good_fall", ("typical", "least", "most")) or 0.9, p.value("good_rise", ("typical", "most", "least")) or 0.93)
    if has["pg"] and not p.lines("good_fall") and not p.lines("good_rise"):
        part.estimate("From which output on it says that all is well is an estimate, 93 %.")
    quiet = p.value("quiescent_current")
    if quiet is None:
        raise Missing("quiescent_current")
    off = p.value("shutdown_current") or quiet / 10
    values = [("feedback voltage", si(volts, "V", 5)), ("hertz frequency", si(hertz, "Hz", 4)), ("gain number", plain(gain, 3)), ("lag time", si(lag, "s")), ("coil inductance", si(henries, "H")),
              ("most current", si(most or 0, "A")), ("most_after current", si(valley or 0, "A")), ("least current", si(0.1 * number(amps[1]) if skips else 0, "A")), ("rise time", si(rises, "s")),
              ("patience time", si(patience, "s")), ("rest time", si(rest, "s", 4)), ("shortest time", si(shortest or 100e-9, "s")), ("widest number", plain(min(widest, 1.0), 3)),
              ("good_fall number", plain(min(good), 3)), ("good_rise number", plain(max(good[1], good[0] + 0.01), 3)), ("quiet current", si(quiet, "A")), ("rest_amps current", si(off, "A")),
              ("edge time", si(edge, "s")), ("charge number", plain(charge, 3)), ("high resistance", si(high, "ohm")), ("low resistance", si(low or 0.05, "ohm"))]
    low_on = has["en"] and p.text("enable_active") == "low"
    if low_on:
        values.append(("on_low number", "1"))
    if outside:
        values += network
    if current and has["ss"]:
        values += [("slow current", si(current, "A")), ("slow_share number", plain(volts / 0.8 if fixed else 1.0, 4))]
        if fixed:
            part.estimate("That %s counts up to 0.8 V, as in the versions with a divider outside, is an estimate." % has["ss"])
    if rt:
        # RON sets how long the high side is closed for a given input, so the frequency goes with the output as well.
        follows = aim if has["rt"] == "RON" else 0.0
        ends = (p.lines("frequency_range") or [None])[0]
        slowest, fastest = (number(getattr(ends, end)) if ends and getattr(ends, end) else None for end in ("least", "most"))
        if not slowest or not fastest:
            part.estimate("How %s it can be set is an estimate, %s the frequency of the table." % (
                "slow or fast" if not slowest and not fastest else "slow" if not slowest else "fast", "a third of and three times" if not slowest and not fastest else "a third of" if not slowest else "three times"))
        slowest, fastest = slowest or hertz / 3, fastest or 3 * hertz
        values += [("set_ohms resistance", si(rt, "ohm", 4)), ("set_volts voltage", si(follows, "V", 4)), ("slowest frequency", si(slowest, "Hz")), ("fastest frequency", si(fastest, "Hz"))]
        part.notes.append("A resistor from %s to ground sets the frequency: %s for %s%s, and the other way round for others." % (
            has["rt"], words(si(hertz, "Hz", 4)), words(si(rt, "ohm", 4)), " at an output of %s" % words(si(follows, "V", 4)) if follows else ""))
        part.estimate("That the frequency goes with the inverse of that resistance%s is an estimate from the one line of the table, and so is the voltage at %s." % (" and with the output" if follows else "", has["rt"]))
    part.extra += ["param %s %s" % one for one in values]

    counts = {line.condition.get("pin", "-"): line.typical for line in p.lines("counts_from")}
    vin, sw, fb, en, boot = (has[what] for what in ("vin", "sw", "fb", "en", "boot"))
    gnd = next((name for name, kind, _ in pins if kind == "ground" and name != "EP"), "EP")
    part.notes.append("The lowest voltage of %s is left out: the lower switch carries the current of the coil below ground between two pulses." % sw if not diode else
                      "The lowest voltage of %s is left out: the diode on the board carries the current of the coil below ground." % sw)
    choices = []
    for name, kind, pads in pins:
        before = len(part.limits)
        text = part.absolute(name).strip()
        over = "over-supply" in text
        if over and name != sw:
            other = counts.get(p.raw[name], "-")
            text = "supply %s " % (sw if name == boot else other if other in {n for n, _, _ in pins} else vin) + text
        if name == sw:
            top_sw = p.limit("absolute", sw)[1]
            # One number below ground is how far the pin may go down, in whichever column it stands.
            top_sw = top_sw if top_sw and number(top_sw) > 0 else None
            text = "absolute ..%s" % top_sw if top_sw else ""
            part.limits[before:] = [(what, pin, "", high, page_) for what, pin, low, high, page_ in part.limits[before:] if what == "absolute" and high and top_sw]
            if over and not top_sw:
                part.notes.append("Nor is its highest here, %s above %s." % (words(p.limit("over-supply", sw, top=True)[1]), vin))
        if name == vin:
            text = "operating %s..%s %s" % (least_in, top_in, text)
            part.limits.append(("operating", vin, least_in, top_in, page))
        elif name == en:
            h, l = levels(p, en)
            text = "vih %s vil %s %s" % (si(h, "V"), si(l, "V"), text) + ("" if p.value("enable_ohms") or p.text("enable_open") else " required")
        elif name == bypass:
            text = "required"
            part.notes.append("Left out: how far %s lies below %s, and what that takes." % (bypass, vin))
        elif name in (sw, fb) or (outside and name == has["comp"]) or (rt and name == has["rt"]):
            text += " required"
        elif name == boot:
            text = ("" if over else "supply %s " % sw) + text + " required"
        elif name == has["pg"]:
            text += " optional"
        elif name == has["vcc"] and kind == "power-out":
            inner = (p.lines("inner_voltage") or [None])[0]
            told = inner and inner.least and inner.most
            own, bears = number(inner.typical) if inner and not told else 5.0, p.limit("absolute", name)[1]
            top = min(1.1 * own, number(bears)) if bears else 1.1 * own
            text = "operating %s..%s " % ((inner.least, inner.most) if told else (si(0.9 * own, "V"), si(top, "V"))) + text
            part.limits.append(("operating", name, inner.least, inner.most, inner.page) if told else ("operating", name, "", "", "-"))
        elif name == has["ss"]:
            text += " required" if current else " optional"
        elif name == "MODE" and modes:
            text += " required"
        elif name in CHOICES and kind == "analog":
            text += " optional"
            choices.append(name)
            part.notes.append("Left out: what %s changes. With little load the model lets go when the coil is empty, as with %s at ground." % (name, name))
        elif name in CHOICES:
            h, l = levels(p, en)
            text = "vih %s vil %s %s required" % (si(h, "V"), si(l, "V"), text)
            choices.append(name)
            part.notes.append("Left out: what %s changes; the levels named for it are those of %s." % (name, en))
        elif kind == "input":
            raise Missing("a model for the pin " + p.raw[name])
        elif kind not in ("ground", "no-connect", "power-in"):
            text += " optional"
            part.notes.append("Left out: what happens at %s." % name)
        part.pin(name, kind, pads, text)
    entry = p.lines("input_capacitor")
    entry = (entry and (entry[0].typical or entry[0].least)) or "10uF"
    part.needs.append("need decoupling %s %s within 5mm" % (vin, part.capacitor(entry, min(number(top_in), 50.0) if number(top_in) > 30 else 0.0)))
    if boot:
        part.needs.append("need decoupling %s to %s %s within 5mm" % (boot, sw, si(p.value("boot_capacitor") or 100e-9, "F")))
    if has["vcc"] and any(name == has["vcc"] and kind == "power-out" for name, kind, _ in pins):
        part.needs.append("need decoupling %s %s within 4mm" % (has["vcc"], si(p.value("inner_capacitor", default=1e-6), "F")))
    if bypass:
        part.needs.append("need decoupling %s to %s %s within 5mm" % (vin, bypass, si(p.need("inner_capacitor"), "F")))
    if diode:
        part.needs.append("need diode %s to %s under %s" % (gnd, sw, vin))
    foot = "FOOT" if diode else gnd
    if saturated:
        part.model.append("supply saturation %s TOP volts %s ohms 1mohm" % (vin, si(saturated, "V")))
    part.model.append("bridge stage %s HALF %s hertz %s ron_high %s ron_low %s vf %s on 0" % ("TOP" if saturated else vin, foot, si(hertz, "Hz", 4), si(max(high - 0.005, 0.001), "ohm"), si(max((low or 0.03) - 0.005, 0.001), "ohm"), "4V" if diode else "0.8V"))
    if diode:
        part.model.append("supply catch %s FOOT volts 0.42V ohms 1mohm" % gnd)
        part.estimate("`catch` is the diode on the board as an average of pulses sees it, 0.42 V, an estimate.")
    part.model += ["resistor sense HALF %s ohms 5mohm" % sw, "capacitor node %s %s farads 100pF esr 200ohm" % (sw, gnd), "load self %s %s amps %s volts_min 1V" % (vin, gnd, si(off, "A"))]
    if rt:
        part.model.append("supply timer %s %s volts 0.5V ohms %s" % (has["rt"], gnd, si(rt, "ohm", 4)))
    if has["vcc"] and any(name == has["vcc"] and kind == "power-out" for name, kind, _ in pins):
        part.model.append("ldo inner %s %s %s %s volts %s dropout_ohms %s limit %s iq 0A en_volts %s out_ohms 1ohm" % (
            vin, has["vcc"], gnd, en if modes else vin, si(p.value("inner_voltage", default=5.0), "V"), "2ohm" if p.lines("inner_limit") else "20ohm", si(p.value("inner_limit", default=40e-3), "A"), si(levels(p, en)[1], "V") if modes else "1V"))
        if not p.lines("inner_voltage"):
            part.estimate("That its inner supply has 5 V is an estimate.")
    if outside:
        part.model.append("supply amplifier %s %s volts 0V ohms %s" % (has["comp"], gnd, si(ohms, "ohm")))
    if boot:
        part.model.append("resistor boot %s %s ohms 1Mohm" % (boot, sw))
        # What stands on the driver of the high side goes with it at once, before the capacitor beside it with its resistance does.
        part.model.append("capacitor driver %s %s farads 100pF" % (boot, sw))
        part.estimate("The 100 pF between %s and %s, those of the driver within, are an estimate." % (boot, sw))
    if current and has["ss"]:
        part.model += ["load slow %s %s amps 0A volts_min 1V" % (vin, has["ss"]), "resistor slow_drain %s %s ohms 1kohm" % (has["ss"], gnd)]
    if en and (p.value("enable_ohms") or p.text("enable_open")):
        ohms = si(p.value("enable_ohms") or 1e6, "ohm")
        part.model.append("supply en_high %s %s volts %s ohms %s" % (en, gnd, si(1.5 * levels(p, en)[0], "V"), ohms) if p.text("enable_open") == "on" and not low_on else "resistor en_pull %s %s ohms %s" % (en, gnd, ohms))
        if p.text("enable_open") == "on" and not low_on:
            part.estimate("What an open %s rises to is an estimate." % en)
    drain = p.value("discharge_ohms")
    if drain:
        # Where the output is no pin, it empties itself through the coil.
        part.model.append("switch discharge %s %s ron %s roff 1Gohm" % (sw, gnd, si(drain, "ohm")))
    if has["pg"]:
        part.notes.append("Left out: that %s also tells an output that is too high." % has["pg"])
    begins, ends = lockout(part, number(least_in))
    part.behavior = ['behavior "model/step-down/%s" { symbol step_down_model; supply %s on %s off %s }' % ("diode.c" if diode else "buck.c", vin, si(begins, "V"), si(ends, "V"))]
    if modes:
        part.behavior = [part.behavior[0].replace("model/step-down/buck.c", "modes.c")]
        part.files["modes.c"] = chooses(p, modes, has["vcc"], begins)
        part.notes.append("The divider from %s to MODE and ground chooses frequency and limit, read once when the supply comes, as on page %s: %s." % (has["vcc"], modes[0]["page"], "; ".join(
            "%s and %s kohm: %s, %s" % (row["above"], row["below"], words(row["frequency"]), words(row["limit"])) for row in modes)))
        part.notes.append("Left out: that the coil runs backwards with little load in the first half of these choices; the model lets go when the coil is empty in all of them.")
        part.estimate("That a voltage at MODE counts for the choice that lies closest is an estimate.")
    if p.value("shutdown_temperature"):
        part.notes.append("Left out: that it switches off at %s C." % plain(p.value("shutdown_temperature")))
    part.rate_as_read("amps", "theta-ja", "junction", "ambient", "esd-hbm")
    if "theta-ja" not in part.ratings:
        raise Missing("limits theta-ja")
    part.to_board("theta_jc_bottom", "theta_jb")
    part.guess_board()
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    top, bottom = number(top_in), number(least_in)
    supply = min(max(12.0 if top >= 14 else 2.0 * aim, 1.6 * aim, 1.15 * bottom), 0.95 * top)
    if supply < 1.15 * aim:
        raise Missing("a bench for %s from at most %s" % (words(si(aim, "V")), words(top_in)))
    # The mean current of the coil at which one of its two limits steps in. While the output is still low the coil hardly
    # lets go between two periods, and the lower limit counts without half a ripple.
    half = aim * (1 - aim / supply) / (henries * hertz) / 2
    if en:
        wakes = levels(p, en)
    bound = min(most - half if most else math.inf, valley or math.inf)
    part.told = dict(boot=p.value("boot_capacitor") or 100e-9, comp=outside and compensate(strong, moves, volts, aim, farads, number(amps[1]), hertz), more=[name for name, kind, _ in pins if kind == "power-in" and name != vin], has=has, choices=choices, limit=bound, entry=entry, grounds=[name for name, kind, _ in pins if kind == "ground"], volts=volts, aim=aim, fixed=bool(fixed), supply=supply, amps=number(amps[1]), henries=henries, farads=farads, rises=rises,
                     current=current if has["ss"] else None, off=off, off_line=(p.lines("shutdown_current") or [None])[0], diode=diode, rt=rt, absolute=p.limit("absolute", vin)[1], hertz=hertz, modes=modes,
                     good=wakes[0] if en else None, low_on=low_on, lost=saturated or 0, bears=p.limit("absolute", en)[1] if en else None, over=p.limit("over-supply", en, top=True)[1] if en else None, lines=p.lines("feedback_voltage") or p.lines("output_voltage"),
                     low=low or 0.05, high=high)
    return part


def chooses(p, modes, supply, begins):
    """The C file of a converter with a divider at MODE."""
    share = lambda row: number(row["below"]) / (number(row["below"]) + number(row["above"]))
    lines = ["    {%s, %s, %s}, \\" % (plain(share(row), 4), plain(number(row["frequency"]), 7), plain(number(row["limit"]))) for row in sorted(modes, key=share)]
    width = max(len(line) for line in lines)
    return """/* What a divider from %s to MODE and ground chooses: the share of %s at MODE, hertz, and the amperes of the lower switch
 * above which no new pulse begins. Written by tools/parts from page %s of the datasheet. */
#define STEP_DOWN_SUPPLY PIN_%s
#define STEP_DOWN_READY %s /* volts there */
#define STEP_DOWN_WAITS %s /* seconds until it has read them */
// clang-format off
#define STEP_DOWN_MODES { \\
%s
}
// clang-format on
#include "model/step-down/buck.c"
""" % (supply, supply, modes[0]["page"], supply, plain(begins), plain(p.need("mode_wait")), "\n".join(line[:-2].ljust(width - 2) + " \\" for line in lines))


def compensate(strong, moves, volts, aim, farads, amps, hertz):
    """Resistor and capacitor in series at COMP, and where the loop crosses: the loop crosses at a twenty-fifth of its frequency, and the zero lies at a fifth of that."""
    cross = hertz / 25
    ohms = 2 * math.pi * cross * farads * aim / volts / strong / moves
    return ohms, 5 / (2 * math.pi * cross * ohms), cross


def board(name, group, part, n, loads, mode=1, coil=1.0):
    """The example of the maker around one converter: (lines of the device, lines of the harness)."""
    t = part.told
    has = t["has"]
    device = ["net V%s %s" % (n, si(t["supply"], "V", 4)), "net O%s %s" % (n, si(t["aim"], "V", 5)), "net X%s" % n] + ["net E%s" % n] * bool(has["en"]) + ["u%s: %s" % (n, call(name, group, part)), "u%s.%s -- V%s" % (n, has["vin"], n)] + ["u%s.%s -- V%s" % (n, one, n) for one in t["more"]] + [
              "u%s.%s -- X%s" % (n, has["sw"], n)] + ["u%s.%s -- E%s" % (n, one, n) for one in [has["en"]] if one] + ["u%s.%s -- GND" % (n, one) for one in t["grounds"] + t["choices"]]
    harness = ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n] + ["e%s: BenchSupply" % n, "e%s.P -- E%s" % (n, n), "e%s.N -- GND" % n] * bool(has["en"]) + [
               "l%s: BenchCoil(%s, ohms: 20mohm)" % (n, si(coil * t["henries"], "H")), "l%s.A -- X%s" % (n, n), "l%s.B -- O%s" % (n, n), "c%s: BenchFarads(%s)" % (n, si(t["farads"], "F")), "c%s.A -- O%s" % (n, n), "c%s.B -- GND" % n]
    if loads:
        harness += ["a%s: BenchLoad" % n, "a%s.P -- O%s" % (n, n), "a%s.N -- GND" % n]
    if t["fixed"]:
        device.append("u%s.%s -- O%s" % (n, has["fb"], n))
    else:
        device += ["net F%s" % n, "u%s.%s -- F%s" % (n, has["fb"], n)]
        upper = 10e3 * (t["aim"] / t["volts"] - 1)
        harness += ["u_%s: BenchOhms(%s)" % (n, si(max(upper, 1), "ohm", 5)), "u_%s.A -- O%s" % (n, n), "u_%s.B -- F%s" % (n, n), "d_%s: BenchOhms(10kohm)" % n, "d_%s.A -- F%s" % (n, n), "d_%s.B -- GND" % n]
    if has["boot"]:
        device += ["net B%s" % n, "u%s.%s -- B%s -- cb%s: Cap(%s, volts: 50V) -- X%s" % (n, has["boot"], n, n, si(t["boot"], "F"), n)]
    if t["modes"]:
        row = t["modes"][mode]
        device += ["net M%s" % n, "net I%s" % n, "u%s.MODE -- M%s" % (n, n), "u%s.%s -- I%s" % (n, has["vcc"], n), "I%s -- ci%s: Cap(4.7uF, volts: 10V) -- GND" % (n, n)]
        harness += ["ma_%s: BenchOhms(%skohm)" % (n, row["above"]), "ma_%s.A -- I%s" % (n, n), "ma_%s.B -- M%s" % (n, n), "mb_%s: BenchOhms(%skohm)" % (n, row["below"]), "mb_%s.A -- M%s" % (n, n), "mb_%s.B -- GND" % n]
    if t["rt"]:
        device += ["net R%s" % n, "u%s.%s -- R%s" % (n, has["rt"], n)]
        harness += ["r_%s: BenchOhms(%s)" % (n, si(t["rt"], "ohm", 5)), "r_%s.A -- R%s" % (n, n), "r_%s.B -- GND" % n]
    if t["comp"]:
        device += ["net C%s" % n, "net CC%s" % n, "u%s.%s -- C%s" % (n, has["comp"], n)]
        harness += ["q_%s: BenchOhms(%s)" % (n, si(t["comp"][0], "ohm", 4)), "q_%s.A -- C%s" % (n, n), "q_%s.B -- CC%s" % (n, n), "z_%s: BenchFarads(%s)" % (n, si(t["comp"][1], "F")), "z_%s.A -- CC%s" % (n, n), "z_%s.B -- GND" % n]
    if t["current"]:
        device += ["u%s.%s -- cs%s: Cap(4.7nF) -- GND" % (n, has["ss"], n)]
    if t["diode"]:
        harness += ["k%s: BenchSchottky" % n, "k%s.A -- GND" % n, "k%s.K -- X%s" % (n, n)]
    return device, harness


def on_volts(t):
    """What switches it on and breaks nothing."""
    ends = [x for x in (number(t["bears"]) if t["bears"] else None, t["supply"], 5.0) if x]
    return min(max(1.3 * t["good"], min(ends) * 0.8), min(ends))


def comes_up(t):
    """Seconds until its output stands: its soft start and a little, or what its limit needs to fill the capacitor."""
    return max(1.4 * rises(t), 1.2 * t["farads"] * t["aim"] / t["limit"])


def switched_on(t, n):
    """The steps that switch it on at 1 ms; one that waits for nobody has come up by then, and one that a low level switches on is let go."""
    if not t["has"]["en"]:
        return []
    return ["set e%s.volts 0V" % n] + ([] if t["low_on"] else ["at 1ms set e%s.volts %s" % (n, si(on_volts(t), "V", 3))])


def rises(t):
    return 4.7e-9 * (0.8 if t["fixed"] else t["volts"]) / t["current"] if t["current"] else t["rises"]


def bench(names):
    """It comes up, carries a third and nine tenths of its current with little lost, rests at next to nothing, and is switched off."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            a, b = board(name, group, part, n, True)
            device, harness = device + a, harness + b
            # A third of a millisecond to a whole one, as the frequency is: every period of the run is computed.
            unit = min(1.0, max(0.3, 3e5 / t["hertz"]))
            ms = lambda v: plain(v, 7)
            up = 1 + 1e3 * comes_up(t) + unit
            line = t["lines"][0]
            share = max(abs(number(end) / t["volts"] - 1) for end in (line.least, line.most) if end) if line.least or line.most else 0.02
            share = max(share, 0.01) + 0.006
            window = "%s..%s" % (si(t["aim"] * (1 - share), "V", 5), si(t["aim"] * (1 + share), "V", 5))
            steps += ["set s%s.volts 0V" % n, "at 0ms set s%s.volts %s over 1ms" % (n, si(t["supply"], "V", 4))] + switched_on(t, n)
            steps.append("expect volts O%s %s..%s from %sms to %sms" % (n, si(t["aim"] * (1 - share), "V", 5), si(t["aim"] * (1 + share + 0.02), "V", 5), ms(up), ms(up + unit)))
            now = up + unit
            for part_of in (0.33, 0.9):
                flow = part_of * t["amps"]
                if flow > 0.95 * t["limit"]:
                    # A small coil has so much ripple that its limit ends below what it is made for.
                    flow = 0.8 * t["limit"]
                steps += ["at %sms set a%s.amps %s" % (ms(now), n, si(flow, "A", 3)), "expect volts O%s %s from %sms to %sms" % (n, window, ms(now + 2 * unit), ms(now + 3 * unit))]
                # What the switches and the coil lose at least; and never more than a third of all.
                given, taken = t["aim"] * flow, t["aim"] / t["supply"]
                ohms = 0.02 + taken * t["high"] + (1 - taken) * (0 if t["diode"] else t["low"])
                lost = ohms * flow * flow + (0.3 * flow * (1 - taken) if t["diode"] else 0) + t["lost"] * taken * flow
                steps.append("expect current s%s %s..%s from %sms to %sms" % (n, si((given + 0.8 * lost) / t["supply"], "A", 4), si(1.05 * (given + 1.6 * lost) / t["supply"] + 0.12 * flow * taken + 0.02, "A", 4), ms(now + 2 * unit), ms(now + 3 * unit)))
                now += 3 * unit
            steps.append("at %sms set a%s.amps %s" % (ms(now), n, si(0.02 * t["amps"], "A", 3)))
            if t["comp"]:
                # What the coil still brings until a loop that crosses at `cross` has answered, dI / (2 pi cross), has to leave
                # through the small load; twice that long.
                now += 2e3 * (0.88 / 0.02) / (2 * math.pi * t["comp"][2])
            steps.append("expect volts O%s %s..%s from %sms to %sms" % (n, si(t["aim"] * (1 - share), "V", 5), si(t["aim"] * (1.03 + share), "V", 5), ms(now + unit), ms(now + 2 * unit)))
            now += 2 * unit
            if not t["has"]["en"]:
                last = max(last, now)
                continue
            # Three times as long as this current needs to empty the capacitor.
            empties = 3e3 * t["farads"] * t["aim"] / (0.5 * t["amps"]) + 0.2
            steps += ["at %sms set e%s.volts %s" % (ms(now), n, si(on_volts(t), "V", 3) if t["low_on"] else "0V"), "at %sms set a%s.amps %s" % (ms(now), n, si(0.5 * t["amps"], "A", 3))]
            line = t["off_line"]
            high = 1.02 * number(line.most) if line and line.most else 1.2 * t["off"]
            now += empties
            steps += ["expect volts O%s -50mV..%s from %sms to %sms" % (n, si(0.1 * t["aim"], "V", 4), ms(now), ms(now + 0.5)), "expect current s%s %s..%s from %sms to %sms" % (n, si(0.5 * t["off"], "A", 4), si(max(high, 1.3 * t["off"]), "A", 4), ms(now), ms(now + 0.5))]
            last = max(last, now + 0.5)
    for g, (name, group) in enumerate(names):
        part, n = group[0], "%dm" % (g + 1)
        t = part.told
        if not t["modes"]:
            continue
        # The same current, 0.99 of what it is made for, with the lower of the two limits: that is not enough, and shows that MODE is read.
        pick = min(range(len(t["modes"])), key=lambda i: (number(t["modes"][i]["limit"]), -number(t["modes"][i]["frequency"])))
        a, b = board(name, group, part, n, True, pick, 2.0)
        device, harness = device + a, harness + b
        up = 1 + 1e3 * comes_up(t) + 1
        steps += ["set s%s.volts 0V" % n, "at 0ms set s%s.volts %s over 1ms" % (n, si(t["supply"], "V", 4)), *switched_on(t, n),
                  "expect volts O%s %s..%s from %sms to %sms" % (n, si(0.98 * t["aim"], "V", 5), si(1.02 * t["aim"], "V", 5), plain(up, 5), plain(up + 0.5, 5)),
                  "at %sms set a%s.amps %s" % (plain(up + 0.5, 5), n, si(0.99 * t["amps"], "A")), "expect volts O%s ..%s from %sms to %sms" % (n, si(0.75 * t["aim"], "V", 4), plain(up + 5, 5), plain(up + 6, 5)), "at %sms set a%s.amps 0A" % (plain(up + 6, 5), n)]
        last = max(last, up + 6.2)
    text = "// The example of the maker: it comes up, carries a third and nine tenths of its current, then a fiftieth, and is switched off.\n"
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\nuse world/bench-parts\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario converts for %sms {\n" % plain(last, 7) + "".join("    %s\n" % line for line in steps) + "}\n"
    name, group = names[0]
    files = {"main.nhl": text}
    # Where its own limit lies close above what it is made for, nobody can take too much for long.
    if 0.93 * group[0].told["limit"] >= 1.1 * group[0].told["amps"]:
        files["wrong/too-much-current.nhl"] = wrong(name, group, False)
    # The capacitor at its input wants twice the voltage, and the registry has none above 50 V, of 22 uF none above 25 V.
    if group[0].told["absolute"] and 2.2 * number(group[0].told["absolute"]) <= (25 if number(group[0].told["entry"]) > 10e-6 else 50):
        files["wrong/too-high.nhl"] = wrong(name, group, True)
    return files


def wrong(name, group, high):
    part = group[0]
    t = dict(part.told)
    if high:
        t["supply"] = 1.1 * number(t["absolute"])
    kept, part.told = part.told, t
    device, harness = board(name, group, part, "1", True)
    part.told = kept
    up = 1 + 1e3 * comes_up(t)
    text = "// C004\n// A tenth more than its input bears.\n" if high else "// S003 \"average current\"\n// More than its rating, for longer than a moment.\n"
    text += "use passive\nuse world/bench-supply\nuse world/bench-load\nuse world/bench-parts\nuse %s\n\ndevice Wrong {\n    net GND ground\n" % part.path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n"
    if not high:
        # The mean over the whole run counts, and every period of it is computed: a short run with a current near the limit of the switches.
        over = min(1.5, 0.93 * t["limit"] / t["amps"])
        text += "\nscenario carries for %sms {\n    set s1.volts 0V\n    at 0ms set s1.volts %s over 1ms\n%s    at %sms set a1.amps %s\n}\n" % (
            plain(max(up + 2, 2.2 / (1 - 1.06 / over)), 4), si(t["supply"], "V", 4), "".join("    %s\n" % line for line in switched_on(t, "1")), "1.5", si(over * t["amps"], "A", 3))
    return text
