"""Comparators: one, two or four, with an output that only pulls down or one that goes both ways. Their pins get the names of
analog/comparator, so that one takes the place of another."""

import re
from case import case_name
from op_amp import role, shown
from package import Part, call, derived_watts, stocked, words
from sheet import Missing, Product, number, plain, si

GROUP = "analog"
TITLE = "Comparator"
PLENTY = 0.05  # V, more of it at the inputs has the fast delay
# How far the bench may find a number from its typical one.
NEAR = 0.05


def low_end(p, item, amps_at):
    """(ohm, V, A) of the output at the current of the table."""
    line = next((one for one in p.lines(item) if (one.typical or one.most) and one.condition.get(amps_at, "-") != "-"), None)
    if not line:
        raise Missing("%s with its %s" % (item, amps_at))
    amps, volts = number(line.condition[amps_at].split("..")[-1]), number(line.typical or line.most)
    return volts / amps, volts, amps


def delays(p):
    """(slow, fast): the longer of both edges, with the smallest and the largest overdrive."""
    found = {}
    for item in ("delay_falling", "delay_rising"):
        for line in p.lines(item):
            text = line.typical or line.most
            over = line.condition.get("overdrive", "-")
            if text and over != "-":
                volts = 1.0 if over == "ttl" else number(over)
                found[volts] = max(found.get(volts, 0.0), number(text))
    if not found:
        raise Missing("delay_falling or delay_rising with its overdrive")
    slow, fast = found[min(found)], found[max(found)]
    return max(slow, fast), fast, min(found), max(found)


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    many = int(p.need("comparators"))
    if many not in (1, 2, 4):
        raise Missing("a model for %d comparators" % many)
    style = p.text("output")
    if style not in ("open-drain", "push-pull"):
        raise Missing("output")
    supplies = [name for name, kind, _ in pins if kind == "power-in"]
    ground = [name for name, kind, _ in pins if kind == "ground" and p.raw[name] != "EP"]
    lower = next((name for name in supplies if re.search(r"-|EE|SS", p.raw[name].upper())), None)
    upper = [name for name in supplies if name != lower]
    if len(upper) != 1 or bool(lower) == bool(ground):
        raise Missing("a model for these supplies: " + " ".join(supplies + ground))
    names, found = {upper[0]: "VCC", (lower or ground[0]): "GND"}, {}
    for name, kind, _ in pins:
        if name in names or kind == "no-connect" or p.raw[name] == "EP":
            continue
        what, where = role(p.raw[name])
        if what is None or where >= many or (what, where) in found:
            raise Missing("a model for the pin " + p.raw[name])
        names[name] = found[what, where] = shown(what, where, many)
    if len(found) != 3 * many:
        raise Missing("pins.csv: three pins for each comparator")

    least, most, page = p.limit("operating", upper[0])
    if not least or not most:
        raise Missing("limits operating " + p.raw[upper[0]])
    bottom, top = number(least), number(most)
    offset = next((max(abs(number(end)) for end in (one.least, one.most) if end) for item in ("offset_hot", "offset") for one in p.lines(item) if one.least or one.most), None)
    if offset is None:
        raise Missing("offset, the highest")
    floor_, room = p.value("common_low", ("most", "typical", "least")), p.value("common_high", ("least", "typical", "most"))
    if floor_ is None or room is None:
        raise Missing("common_low and common_high")
    ohms, volts_low, sink = low_end(p, "output_low", "isink")
    source = None
    if style == "push-pull":
        up, volts_high, source = low_end(p, "output_high", "isource")
        ohms = max(ohms, up)
    slow, fast, little, much = delays(p)
    iq = (p.lines("supply_current") or [None])[0]
    if not iq or not (iq.typical or iq.most):
        raise Missing("supply_current")
    each = p.text("supply_current_of")
    if each not in ("one", "all") and many > 1:
        raise Missing("supply_current_of: for one comparator or for all")
    share = many if each == "one" else 1
    own, draws = share * number(iq.typical or iq.most), share * number(iq.most or iq.typical)
    inside = p.value("hysteresis", ("typical", "least")) or 0.0
    bias = p.value("bias_current") or 0.0

    part = Part(p, "other", "%s, %s, %s, %s to %s, %s" % (
        p.number, {1: "one comparator", 2: "two comparators", 4: "four comparators"}[many], "open drain" if style == "open-drain" else "push-pull", words(least), words(most), case_name(p)))
    part.uses = ["passive", "model/comparator"]
    part.extra += ["param slow time " + si(slow, "s"), "param fast time " + si(fast, "s"), "param plenty voltage " + si(PLENTY, "V"), "param headroom voltage " + si(-room, "V"),
                   "param inside voltage " + si(inside, "V"), "param quiet current " + si(own, "A")]
    bare = False
    for name, kind, pads in pins:
        to = names.get(name, "GND" if p.raw[name] == "EP" and kind == "ground" else name)
        if to == "GND":
            part.pin(to, "ground", pads)
            continue
        text = part.absolute(name, to).strip()
        if to == "VCC":
            text = "draws %s operating %s..%s %s" % (si(draws, "A"), least, most, text)
            part.limits.append(("operating", "VCC", least, most, page))
        elif kind != "no-connect":
            out = to.startswith("OUT")
            if "over-supply" in text or (out and style == "push-pull"):
                text = "supply VCC " + text
            if out:
                bare = bare or not text.replace("supply VCC", "").strip()
                text = "drive %s " % si(ohms, "ohm") + text
                _, high, at = p.limit("max", name)
                if high:
                    text += " max " + high
                    part.limits.append(("max", to, "", high, at))
                elif p.limit("amps")[1]:
                    text += " max " + p.limit("amps")[1]
                    part.limits.append(("max", to, "", p.limit("amps")[1], p.limit("amps")[2]))
            elif bias:
                text += " leakage " + si(bias, "A")
            kind = "analog" if not out else "open-drain" if style == "open-drain" else "output"
        part.pin(to, kind, pads, text.strip())
    part.needs.append("need decoupling VCC 100nF within 5mm")
    part.extra.append('stimulus offset 0V -%s..%s "error at the inputs; above 0 it is as if the + input were higher"' % (si(offset, "V"), si(offset, "V")))
    part.behavior = ['behavior "model/comparator/comparator.c" { symbol comparator_model; supply VCC on %s off %s }' % (si(0.95 * bottom, "V"), si(0.9 * bottom, "V"))]
    part.notes.append("All comparators of a case have the error that `offset` says, up to what the document allows%s. The rest is typical at 25 C." % (" over its temperatures" if p.lines("offset_hot") else " at 25 C"))
    part.notes.append("The delay is the longer one of both edges. A jump at an input that has been at rest may be seen up to 5 us later than that where the circuit cannot tell when a voltage moves.")
    if slow > fast:
        part.estimate("The document has a delay with %s and one with %s: that the second holds from %s on is an estimate." % (words(si(little, "V")), "logic levels" if much == 1.0 else words(si(much, "V")), words(si(PLENTY, "V"))))
    else:
        part.notes.append("The document has its delay with %s; with less it takes longer, here it does not." % words(si(much, "V")))
    if room < 0:
        part.notes.append("With both inputs less than %s below the supply it does not work: the model says so, and holds its output low." % words(si(-room, "V")))
    if lower:
        part.notes.append("Its lower supply is at ground here, where the document allows it to be below.")
    if bare:
        part.notes.append("The document names no highest voltage for its output.")
    part.estimate("The voltage from which on it works, a twentieth below the lowest supply, is an estimate.")
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    if "theta-ja" in part.ratings:
        derived_watts(part)
    part.draw([one[0] for one in part.table])
    volts = min(max(bottom, 5.0), top)
    part.told = dict(many=many, volts=volts, middle=min(max(volts / 2, floor_ + 0.3), volts + room - 0.3), low=volts_low, sink=sink, source=source, ohms=ohms, slow=slow, fast=fast, inside=inside, own=own,
                     idle=[name for name, kind, _ in pins if kind == "no-connect"], absolute=p.limit("absolute", upper[0])[1])
    return part


def bench(names):
    """Over and below, just inside the hysteresis and just out of it, with the load of the table at each output; its current, and the delay."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            many, volts, mid = t["many"], t["volts"], t["middle"]
            nets = (("V", volts), ("P", mid), ("N", mid), ("L", volts))
            device += ["net V%s %s" % (n, si(volts, "V"))] + ["net %s%s" % (net, n) for net in "PNL"]
            harness += [one for net, _ in nets for one in ("%s%s: BenchSupply" % (net.lower(), n), "%s%s.P -- %s%s" % (net.lower(), n, net, n), "%s%s.N -- GND" % (net.lower(), n))]
            device += ["u%s: %s" % (n, call(name, group, part)), "u%s.VCC -- V%s" % (n, n), "u%s.GND -- GND" % n]
            load = stocked((volts - t["low"]) / (0.9 * min(t["sink"], t["source"] or t["sink"], 0.05 / volts)))
            for k in range(many):
                plus, minus, out = (shown(kind, k, many) for kind in ("plus", "minus", "out"))
                device += ["u%s.%s -- P%s" % (n, plus, n), "u%s.%s -- N%s" % (n, minus, n), "net O%s_%d" % (n, k + 1), "u%s.%s -- O%s_%d -- r%s_%d: Res(%s) -- L%s" % (n, out, n, k + 1, n, k + 1, si(load, "ohm"), n)]
            fall = volts * t["ohms"] / (load + t["ohms"])
            down = "%s..%s" % (si((1 - NEAR) * fall, "V", 4), si((1 + NEAR) * fall, "V", 4))
            up = "%s..%s" % (si(0.99 * volts, "V", 5), si(1.01 * volts, "V", 5))

            def put(ms, apart):
                steps.append("at %sms set p%s.volts %s" % (plain(ms), n, si(mid + apart, "V", 7)))

            def see(what, begin, end):
                steps.extend("expect volts O%s_%d %s from %sus to %sus" % (n, k + 1, what, plain(1e3 * begin, 10), plain(1e3 * end, 10)) for k in range(many))

            steps += ["set %s%s.volts %s" % (net.lower(), n, si(level, "V", 7)) for net, level in nets if net != "P"] + ["set p%s.volts %s" % (n, si(mid - 0.2, "V", 7))]
            see(down, 1, 1.9)
            put(2, 0.2)
            # Not before nine tenths of the delay, and 6 us after it at the latest, for the model may look 5 us late.
            see(down, 2, 2 + 900 * t["fast"])
            see(up, 2.006 + 1e3 * t["fast"], 2.9)
            steps.append("expect current v%s %s..%s from 2.1ms to 2.9ms" % (n, si((1 - NEAR) * t["own"], "A", 4), si((1 + NEAR) * t["own"] + 1e-9, "A", 4)))
            begin, half = 3, t["inside"] / 2
            if t["source"]:
                # The load pulls down now, and what the output keeps below its supply is seen.
                steps += ["at 3ms set l%s.volts 0V" % n, "at 4ms set l%s.volts %s" % (n, si(volts, "V"))]
                see("%s..%s" % (si(volts - (1 + NEAR) * fall, "V", 5), si(volts - (1 - NEAR) * fall, "V", 5)), 3.1, 3.9)
                begin = 4
            if half > 0:
                put(begin, -0.5 * half)
                see(up, begin + 0.1, begin + 0.9)
                begin += 1
            little = 1.5 * half + 0.001
            late = 0.1 + 1e3 * t["slow"]
            put(begin, -little)
            see(down, begin + late, begin + 0.9)
            begin += 1
            if half > 0:
                put(begin, 0.5 * half)
                see(down, begin + 0.1, begin + 0.9)
                begin += 1
            put(begin, little)
            see(up, begin + late, begin + 0.9)
            last = max(last, begin + 1)
    text = "// Inputs far apart, then a little beyond where it switches and half-way there, with a load at each output; its current and its delay.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario compares for %dms {\n" % last + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    if names[0][1][0].told["absolute"]:
        files["wrong/too-high.nhl"] = too_high(names[0][0], names[0][1])
    return files


def too_high(name, group):
    part, t = group[0], group[0].told
    volts = 1.1 * number(t["absolute"])
    ties = [shown(kind, k, t["many"]) for k in range(t["many"]) for kind in ("plus", "minus")]
    return """// C004
// A tenth more than its supply pin bears.
use passive
use %s
use world/bench-supply

device Wrong {
    net MAIN %s
    net GND ground
    u: %s
    u.VCC -- MAIN
    u.GND -- GND
%s    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
""" % (part.path, si(volts, "V", 4), call(name, group, part), "".join("    u.%s -- GND\n" % one for one in ties))
