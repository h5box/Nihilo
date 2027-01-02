"""Operational amplifiers: one, two or four, with one supply or two. Their pins get the names of analog/op-amp, so that one takes the
place of another."""

import math
import re
from case import case_name
from package import Part, call, derived_watts, stocked, words
from sheet import Missing, Product, ends, number, plain, si, split

GROUP = "analog"
TITLE = "Operational amplifier"
# How far the bench may find a number from its typical one.
NEAR = 0.12


def role(raw):
    """(`out`, `plus` or `minus`, channel) of a name of a document: `OUT A`, `1IN+`, `-IN B`, `VOUT`."""
    name = raw.upper().replace("INPUT", "IN").replace("OUTPUT", "OUT")
    kind = "out" if "OUT" in name else "plus" if "+" in name else "minus" if "-" in name else None
    rest = re.sub(r"[^A-Z0-9]", "", name.replace("OUT", "").replace("IN", ""))
    rest = re.sub("V", "", rest) if len(rest) > 1 or rest == "V" else rest
    where = {"": 0, "A": 0, "B": 1, "C": 2, "D": 3, "1": 0, "2": 1, "3": 2, "4": 3}.get(rest)
    return (kind, where) if kind and where is not None else (None, None)


def shown(kind, where, many):
    end = {"plus": "P", "minus": "N"}
    if many == 2:
        return "OUT" + "AB"[where] if kind == "out" else "IN" + "AB"[where] + end[kind]
    return "OUT%d" % (where + 1) if kind == "out" else "IN%d%s" % (where + 1, end[kind])


def clean(volts):
    """Less than a microvolt is what the reckoning has left over."""
    return volts if volts > 1e-6 else 0.0


def load(line):
    """The resistor that the amplifier drives, None if the document tells none or has the output open."""
    ohms = line.condition.get("rl", "-")
    if ".." in ohms:
        raise Missing("%s at one load, not at a range of them" % line.item)
    return number(ohms) if ohms not in ("-", "open") else None


def output(p, part, top):
    """ohms, low and high: how far the output stays from its supplies, as a voltage and a resistance; and what each end does by itself."""
    out = []
    supplies = [one.condition["vs"] for item in ("swing_low", "swing_high") for one in p.lines(item) if one.condition.get("vs", "-") != "-"]
    half = (max(ends(text)[1] or top for text in supplies) if supplies else top) / 2
    for item in ("swing_low", "swing_high"):
        lines = sorted((load(one), number(one.typical or one.most)) for one in p.lines(item)
                       if load(one) and (one.typical or one.most))
        if not lines:
            line = (p.lines(item) or [None])[0]
            if not line or not (line.typical or line.most):
                raise Missing(item)
            lines = [(1e4, number(line.typical or line.most))]
            part.estimate("At which load its output stays so far from the supply the document does not say: 10 kohm is an estimate.")
        (r1, v1), (r2, v2) = lines[0], lines[-1]
        i1, i2 = max(half - v1, 0.1) / r1, max(half - v2, 0.1) / r2
        ohms = (v1 - v2) / (i1 - i2) if r2 > 1.5 * r1 and v1 > v2 else v1 / i1
        if v1 - ohms * i1 < 0:
            ohms = v1 / i1
        out.append((ohms, clean(v1 - ohms * i1), lines, r2 > 1.5 * r1 and v1 > v2))
    # The element has one resistance: the smaller one, and the rest is voltage.
    ohms = max(min(one[0] for one in out), 1.0)
    keep = []
    for _, _, lines, _ in out:
        r, v = lines[0]
        keep.append(clean(v - ohms * max(half - v, 0.1) / r))
    part.estimate("How far the output stays from the supplies is taken for a load on their middle%s." % (
        ", at %s" % words(si(2 * half, "V")) if supplies else "; at which supply it was measured the document does not say: the highest, %s, is an estimate" % words(si(2 * half, "V"))))
    return ohms, keep[0], keep[1], out


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    many = int(p.need("amplifiers"))
    if many not in (1, 2, 4):
        raise Missing("a model for %d amplifiers" % many)
    supplies = [name for name, kind, _ in pins if kind == "power-in"]
    ground = [name for name, kind, _ in pins if kind == "ground" and p.raw[name] != "EP"]
    lower = next((name for name in supplies if re.search(r"-|EE|SS", p.raw[name].upper())), None)
    upper = [name for name in supplies if name != lower]
    if len(upper) != 1 or bool(lower) == bool(ground):
        raise Missing("a model for these supplies: " + " ".join(supplies + ground))
    names, found = {upper[0]: "VCC"}, {}
    names[lower or ground[0]] = "VEE" if lower else "GND"
    vee = names[lower or ground[0]]
    for name, kind, _ in pins:
        if name in names or kind == "no-connect" or p.raw[name] == "EP":
            continue
        what, where = role(p.raw[name])
        if what is None or where >= many or (what, where) in found:
            raise Missing("a model for the pin " + p.raw[name])
        names[name] = found[what, where] = shown(what, where, many)
    if len(found) != 3 * many:
        raise Missing("pins.csv: three pins for each amplifier")

    least, most = p.limit("operating", upper[0])[:2]
    if not least or not most:
        raise Missing("limits operating " + p.raw[upper[0]])
    least, top = number(least), number(most)
    offset = next((max(abs(number(end)) for end in (one.least, one.most) if end) for item in ("offset_hot", "offset") for one in p.lines(item) if one.least or one.most), None)
    if offset is None:
        raise Missing("offset, the highest")
    floor_, room = p.value("common_low", ("most", "typical", "least")), p.value("common_high", ("least", "typical", "most"))
    if floor_ is None or room is None:
        raise Missing("common_low and common_high")
    gain = p.lines("gain")
    if not gain:
        raise Missing("gain")
    text = gain[0].typical or gain[0].least
    gain = 10 ** (float(split(text)[0]) / 20) if split(text)[1] == "dB" else number(text)
    gbw, slew = p.need("bandwidth"), p.value("slew")
    amps = min([x for x in (p.value("short_source"), p.value("short_sink")) if x] or [0])
    if not slew or not amps:
        raise Missing("slew" if not slew else "short_source and short_sink")
    amps = abs(amps)
    iq = p.lines("supply_current")
    if not iq:
        raise Missing("supply_current")
    each = p.text("supply_current_of")
    if each not in ("one", "all") and many > 1:
        raise Missing("supply_current_of: for one amplifier or for all")
    share = many if each == "all" else 1
    own = number(iq[0].typical or iq[0].most) / share
    bias = p.value("bias_current") or 0.0

    part = Part(p, "other", "%s, %s, %s to %s, %s" % (p.number, {1: "one amplifier", 2: "two amplifiers", 4: "four amplifiers"}[many], words(si(least, "V")), words(si(top, "V")), case_name(p)))
    part.uses = ["passive", "analog/op-amp"]
    part.params = []
    part.extra += ["param floor voltage " + si(floor_, "V"), "param headroom voltage " + si(-room, "V"), "param least voltage " + si(least, "V"), "param most voltage " + si(top, "V")]
    bears = p.limit("absolute", upper[0])[1]
    for name, kind, pads in pins:
        to = names.get(name, "GND" if p.raw[name] == "EP" and kind == "ground" and not lower else name)
        text = part.absolute(name, to, top / 2 if lower and kind == "analog" else 0.0).strip()
        if lower and kind == "analog" and not text:
            # Without a word of it the simulation puts a diode from the pin to ground.
            text = "absolute -%s.." % si(top / 2, "V", 4)
            part.limits.append(("absolute", to, "", "", "-"))
        if to == "VCC":
            high = p.limit("absolute", name)[1]
            if lower and high and number(high) < top <= 2 * number(high):
                # Both supplies bear so much beside a ground between them: with VEE at ground VCC bears the sum.
                both = bears = si(2 * number(high), "V", 4)
                text = text.replace("..%s" % high, "..%s" % both)
                part.limits = [(*line[:3], both, line[4]) if line[:2] == ("absolute", "VCC") else line for line in part.limits]
                part.notes.append("The document has %s for each supply beside a ground between them: with VEE at ground VCC bears %s." % (words(high), words(both)))
            begins = least / 2 if lower else least
            text = "operating %s..%s %s" % (si(begins, "V"), si(top, "V"), text)
            part.limits.append(("operating", "VCC", si(begins, "V"), si(top, "V"), p.limit("operating", name)[2]))
        elif to == "VEE":
            text = "operating -%s..0V %s" % (si(top / 2, "V"), text)
            part.limits.append(("operating", "VEE", "-" + si(top / 2, "V"), "0V", p.limit("operating", upper[0])[2]))
        elif "over-supply" in text:
            text = "supply VCC " + text
        if kind in ("power-in", "ground", "no-connect"):
            part.pin(to, kind, pads, text)
        else:
            low, high, page = p.limit("max", name)
            carries = p.limit("amps") if to.startswith("OUT") else (None, None, None)
            if to.startswith("OUT") and (high or carries[1]):
                text += " max " + (high or carries[1])
                part.limits.append(("max", to, "", high or carries[1], page if high else carries[2]))
            part.pin(to, "analog", pads, text.strip())
    part.needs += ["need decoupling VCC 100nF within 5mm"] + (["need decoupling VEE 100nF within 5mm"] if lower else [])
    farads = p.value("load_capacitance", ("most", "typical", "least"))
    if farads:
        part.needs += ["need most-load %s %s by %s" % (shown("out", i, many), si(farads, "F"), shown("minus", i, many)) for i in range(many)]
    ohms, low, high, swings = output(p, part, top)
    part.extra.append('stimulus offset 0V -%s..%s "error at the inputs; above 0 it is as if the + input were higher"' % (si(offset, "V"), si(offset, "V")))
    for i in range(many):
        plus, minus, out = (shown(kind, i, many) for kind in ("plus", "minus", "out"))
        part.model.append("opamp amp%d %s %s %s VCC %s gain %s gbw %s slew %s vos offset ib %s ohms %s low %s high %s amps %s iq %s" % (
            i + 1, plus, minus, out, vee, plain(gain, 3), si(gbw, "Hz"), plain(slew, 3), si(bias, "A") if bias else "0A", si(ohms, "ohm"), si(low, "V"), si(high, "V"), si(amps, "A"), si(own, "A")))
    # Written out, so that two grades are two parts: these parameters are what its model reads.
    part.behavior = ['behavior "analog/op-amp/opamp.c" { symbol opamp_model; supply VCC on %s off %s }' % (si(0.95 * least / (2 if lower else 1), "V"), si(0.9 * least / (2 if lower else 1), "V"))]
    part.notes.append("All amplifiers of a case have the error that `offset` says, up to what the document allows%s. The rest is typical at 25 C. `floor` and `headroom`: how far above the "
                      "lower supply and below the upper one the inputs work; `least` and `most`: the supply from rail to rail." % (" over its temperatures" if p.lines("offset_hot") else " at 25 C"))
    if lower:
        part.notes.append("An `absolute` of an input counts from ground here and from the lower supply in the document: it holds for the lowest VEE that `operating` has. "
                          "The model tells an input that is too low for its own VEE.")
        if any(what == "absolute" and page == "-" for what, _, _, _, page in part.limits):
            part.notes.append("The document gives no `absolute` of its outputs%s: here they go as low as the lowest VEE." % (
                "" if any(what == "absolute" and pin.startswith("IN") and page != "-" for what, pin, _, _, page in part.limits) else " and inputs"))
        part.notes.append("`operating` holds for each supply against ground: with VEE at ground VCC may have all of it, and the model looks at the sum.")
    part.estimate("The voltage from which on it works, a twentieth below the lowest supply, is an estimate.")
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    if "theta-ja" in part.ratings:
        derived_watts(part)
    part.draw([one[0] for one in part.table])
    volts = min(max(least, 5.0), top)
    part.told = dict(many=many, vee=vee, volts=volts, middle=min(max(volts / 2, floor_ + 0.05), volts + room - 0.05), gbw=gbw, slew=slew, own=own * many, bias=bias, ohms=ohms, floor=floor_, room=room,
                     iq=iq[0], share=share, top=top, idle=[name for name, kind, _ in pins if kind == "no-connect"], swings=[(p.lines("swing_low") or [None], swings[0]), (p.lines("swing_high") or [None], swings[1])],
                     absolute=bears, offset=offset, amps=amps, gain=gain)
    return part


def bench(names):
    """Followers at rest, one of them after a step, and one more that a load pulls away from each supply."""
    device, harness, steps, drive = [], [], [], []
    slow = pulls = 0.0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            many = t["many"]
            device += ["net V%s %s" % (n, si(t["volts"], "V")), "net IN%s" % n]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "i%s: BenchSupply" % n, "i%s.P -- IN%s" % (n, n), "i%s.N -- GND" % n]
            device += ["u%s: %s" % (n, call(name, group, part)), "u%s.VCC -- V%s" % (n, n), "u%s.%s -- GND" % (n, t["vee"])]
            for k in range(many):
                plus, minus, out = (shown(kind, k, many) for kind in ("plus", "minus", "out"))
                device += ["u%s.%s -- IN%s" % (n, plus, n), "u%s.%s -- u%s.%s -- O%s_%d" % (n, out, n, minus, n, k + 1), "net O%s_%d" % (n, k + 1), "O%s_%d -- t%s_%d: TestPoint" % (n, k + 1, n, k + 1)]
            mid = t["middle"]
            step = min(1.0, (min(t["volts"] + t["room"], t["volts"] - 0.5) - mid) * 0.8, (mid - max(t["floor"], 0.3)) * 0.8)
            steps += ["set s%s.volts %s" % (n, si(t["volts"], "V")), "set i%s.volts %s" % (n, si(mid, "V", 4))]
            # Half of the step later the slope of the slew rate or, for a small step, that of the bandwidth.
            climb, tau = step / t["slew"], 1 / (6.2832 * t["gbw"])
            line = t["iq"]
            low = number(line.least) if line.least else (1 - NEAR) * number(line.typical or line.most)
            high = min(x for x in ((1 + NEAR) * number(line.typical) if line.typical else None, 1.02 * number(line.most) if line.most else None) if x)
            whole = many / t["share"]
            steps += ["expect volts O%s_%d %s..%s from 5ms to 9ms" % (n, k + 1, si(mid - 0.003 - 3 * mid / t["gain"], "V", 5), si(mid + 0.003, "V", 5)) for k in range(many)]
            steps.append("expect current s%s %s..%s from 5ms to 9ms" % (n, si(low * whole, "A", 4), si(high * whole, "A", 4)))
            if step > 0.05:
                drive.append("at 10ms set i%s.volts %s" % (n, si(mid + step, "V", 4)))
                # A slope as steep as `slew` until the rest is what the bandwidth follows, tau times the slope.
                rest = t["slew"] * tau
                if rest < 0.3 * step:
                    at, want = 0.4 * climb, mid + 0.4 * step
                elif rest > step:
                    at, want = tau, mid + 0.632 * step
                else:
                    at, want = (step - rest) / t["slew"] + tau, mid + step - rest / 2.7183
                drive.append("expect volts O%s_1 %s..%s from %sus to %sus" % (n, si(want - 0.12 * step, "V", 4), si(want + 0.12 * step, "V", 4), plain(1e4 + at * 1e6 * 0.98, 10), plain(1e4 + at * 1e6 * 1.02, 10)))
                slow = max(slow, 6 * (climb + tau))
                drive.append("expect volts O%s_1 %s..%s from %sms" % (n, si(mid + step - 0.004 - 3 * mid / t["gain"], "V", 5), si(mid + step + 0.003, "V", 5), plain(10 + 1e3 * 6 * (climb + tau) + 0.5, 6)))
            device += pulled(name, group, part, n)
            if t["vee"] == "VEE":
                # The same with ground in the middle, half way down to the lower supply.
                half, below = t["volts"] / 2, max(-t["volts"] / 4, t["floor"] - t["volts"] / 2 + 0.05)
                device += ["net A%s %s" % (n, si(half, "V")), "net B%s -%s" % (n, si(half, "V")), "net L%s" % n, "n%s: %s" % (n, call(name, group, part)), "n%s.VCC -- A%s" % (n, n), "n%s.VEE -- B%s" % (n, n)]
                for k in range(many):
                    plus, minus, out = (shown(kind, k, many) for kind in ("plus", "minus", "out"))
                    device += ["n%s.%s -- L%s" % (n, plus, n), "n%s.%s -- n%s.%s -- N%s_%d" % (n, out, n, minus, n, k + 1), "net N%s_%d" % (n, k + 1), "N%s_%d -- y%s_%d: TestPoint" % (n, k + 1, n, k + 1)]
                harness += ["a%s: BenchSupply" % n, "a%s.P -- A%s" % (n, n), "a%s.N -- GND" % n] + [one for x, to in (("b", "B"), ("l", "L")) for one in ("%s%s: NegativeSupply" % (x, n), "%s%s.N -- %s%s" % (x, n, to, n), "%s%s.P -- GND" % (x, n))]
                steps += ["set a%s.volts %s" % (n, si(half, "V")), "set b%s.volts -%s" % (n, si(half, "V")), "set l%s.volts %s" % (n, si(below, "V", 4))]
                steps += ["expect volts N%s_%d %s..%s from 5ms" % (n, k + 1, si(below - 0.003 - 3 * t["volts"] / t["gain"], "V", 5), si(below + 0.003 + 3 * t["volts"] / t["gain"], "V", 5)) for k in range(many)]
            harness += ["q%s: BenchSupply" % n, "q%s.P -- W%s" % (n, n), "q%s.N -- GND" % n, "m%s: BenchSupply" % n, "m%s.P -- M%s" % (n, n), "m%s.N -- GND" % n, "d%s: BenchSupply" % n, "d%s.P -- D%s" % (n, n), "d%s.N -- GND" % n]
            steps += ["set q%s.volts %s" % (n, si(t["volts"], "V")), "set m%s.volts %s" % (n, si(t["volts"] / 2, "V", 4)), "set d%s.volts %s" % (n, si(mid + 0.1, "V", 4)), "at 6ms set d%s.volts %s" % (n, si(mid - 0.1, "V", 4))]
            # It is turned at 6 ms, and a slow one is long on its way down.
            there = max(9.0, math.ceil(6 + 1.5e3 * t["volts"] / t["slew"]))
            pulls = max(pulls, there + 3)
            for (lines, (ohms, base, _, several)), when, sign in ((t["swings"][1], "from 4ms to 6ms", -1), (t["swings"][0], "from %sms to %sms" % (plain(there), plain(there + 3)), 1)):
                line = heaviest(lines)
                # What a line through the numbers of the table says for the current that the same load takes at this supply. One number
                # alone does not tell a resistance from a voltage: then it may be all of either.
                near = base + ohms * t["volts"] / 2 / (load_of(line) + ohms)
                far = near if several else max(near, number(line.typical or line.most))
                spread = number(line.most) / number(line.typical) if line.typical and line.most else 1.0
                ends = (0.0 if line.typical is None else 0.5 * near, max(1.25 * spread * far, far + 0.01))
                if sign < 0:
                    ends = (t["volts"] - ends[1], t["volts"] - ends[0] + 0.0005)
                steps.append("expect volts P%s %s..%s %s" % (n, si(ends[0], "V", 5), si(ends[1], "V", 5), when))
    whole = 10 + 1e3 * slow + 2
    text = "// Followers at rest and after a step, and an amplifier that a load pulls away from the supplies.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario follows for %sms {\n" % plain(float(max(13, int(whole) + 1, int(pulls) + 1))) + "".join("    %s\n" % line for line in steps + drive) + "}\n"
    files = {"main.nhl": text}
    if names[0][1][0].told["absolute"]:
        files["wrong/too-high.nhl"] = too_high(names[0][0], names[0][1])
    return files


def heaviest(lines):
    return min(lines, key=lambda one: load(one) or 1e4)


def load_of(line):
    return stocked(load(line) or 1e4)


def pulled(name, group, part, n):
    """A second one whose first amplifier compares, with the load of the table on the middle of its supply; the others follow."""
    t = part.told
    many = t["many"]
    load = load_of(heaviest(t["swings"][1][0]))
    plus, minus, out = (shown(kind, 0, many) for kind in ("plus", "minus", "out"))
    lines = ["net M%s" % n, "net D%s" % n, "net P%s" % n, "p%s: %s" % (n, call(name, group, part)), "net W%s %s" % (n, si(t["volts"], "V")), "p%s.VCC -- W%s" % (n, n), "p%s.%s -- GND" % (n, t["vee"]), "p%s.%s -- D%s" % (n, plus, n),
             "p%s.%s -- IN%s" % (n, minus, n), "p%s.%s -- P%s -- w%s: Res(%s) -- M%s" % (n, out, n, n, si(load, "ohm"), n)]
    for k in range(1, many):
        plus, minus, out = (shown(kind, k, many) for kind in ("plus", "minus", "out"))
        lines += ["p%s.%s -- IN%s" % (n, plus, n), "p%s.%s -- p%s.%s" % (n, out, n, minus)]
    return lines


def too_high(name, group):
    part, t = group[0], group[0].told
    volts = 1.1 * number(t["absolute"])
    many = t["many"]
    follow = []
    for k in range(many):
        plus, minus, out = (shown(kind, k, many) for kind in ("plus", "minus", "out"))
        follow += ["u.%s -- IN" % plus, "u.%s -- u.%s" % (out, minus)]
    return """// C004
// A tenth more than its supply pin bears.
use passive
use %s
use world/bench-supply

device Wrong {
    net MAIN %s
    net IN
    net GND ground
    MAIN -- a: Res(100k) -- IN -- b: Res(10k) -- GND
    u: %s
    u.VCC -- MAIN
    u.%s -- GND
%s    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
""" % (part.path, si(volts, "V", 4), call(name, group, part), t["vee"], "".join("    %s\n" % line for line in follow))
