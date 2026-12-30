"""Gates, inverters and buffers with the pins of logic/gate: A B .. and Y, 1A 1B .. and 1Y, OE or 1OE; and two banks of four, 1A1 .. 2Y4."""

from case import case_name
from package import Part, call, derived_watts, stocked, words
from sheet import Missing, Product, number, plain, si, split

GROUP = "logic"
NAMES = tuple(gate + "OE" for gate in ("", "1", "2", "3", "4", "5", "6", "7", "8"))
TITLE = "Gate"
TRUTH = {"buffer": lambda bits: bits[0], "inverter": lambda bits: not bits[0], "and": all, "nand": lambda bits: not all(bits), "or": any,
         "nor": lambda bits: not any(bits), "xor": lambda bits: sum(bits) % 2 == 1, "xnor": lambda bits: sum(bits) % 2 == 0}


def reach(text):
    """Both ends of a range of supply, `-` for none."""
    if text in ("-", ""):
        return None
    low, high = text.split("..") if ".." in text else (text, text)
    if not split(low)[1]:
        low += split(high)[1]
    return number(low), number(high)


def points(p, items, end, supply):
    """[(supply, level)] at both ends of each line."""
    out = []
    for line in [one for item in items for one in p.lines(item)]:
        text = getattr(line, end) or line.typical
        if not text:
            continue
        value, unit = split(text)
        span = reach(line.condition.get("vcc", "-")) or supply
        if unit == "xVCC" and all(one.condition.get("vcc", "-") == line.condition.get("vcc", "-") for item in items for one in p.lines(item)) and span[0] == span[1]:
            # The only share there is holds at any supply, wherever it was measured.
            span = supply
        out += [(v, float(value) * v if unit == "xVCC" else number(text)) for v in span]
    return out


def line_through(found, above):
    """(share of the supply, volts): the straight line that is nowhere on the wrong side of a point and closest to them all."""
    side = 1 if above else -1
    found = sorted(set(found))
    pairs = [(a, b) for i, a in enumerate(found) for b in found[i + 1:] if b[0] - a[0] > 1e-9]
    tries = [((b[1] - a[1]) / (b[0] - a[0]), a[1] - a[0] * (b[1] - a[1]) / (b[0] - a[0])) for a, b in pairs]
    level = (max if above else min)(v for _, v in found)
    ratio = (max if above else min)(v / at for at, v in found)
    tries += [(0.0, level), (ratio, 0.0)]
    if found[0][0] == found[-1][0]:
        # Volts at one supply: nothing says that they move with it.
        return 0.0, level
    fits = [t for t in tries if all(side * (t[0] * at + t[1] - v) >= -1e-9 for at, v in found) and 0 <= t[0] <= 1]
    best = min(fits, key=lambda t: (round(sum(side * (t[0] * at + t[1] - v) for at, v in found), 6), abs(t[1])))
    # Three digits, rounded to the safe side.
    a, b = round(best[0], 3), best[1]
    if abs(b) < 1e-6 and a:
        return a, 0.0
    b = max(v - a * at for at, v in found) if above else min(v - a * at for at, v in found)
    return a, round(b + side * 0.0005, 3) if a else round(b, 3)


def level(name, line):
    a, b = line
    return "%s %s" % (name, " ".join(([plain(a)] if a else []) + ([si(b, "V", 4)] if b or not a else [])))


def at(line, volts):
    return line[0] * volts + line[1]


def letters_only(p, pins):
    """The CD4000 family calls its inputs A, B .. and its outputs by the letters after them, both in the order of the gates: (pins, notes)."""
    count, inputs = int(p.need("gates")), int(p.value("gate_inputs", default=1))
    ins, outs = (sorted(name for name, kind, _ in pins if kind == one) for one in ("input", "output"))
    if count == 1 or ins != list("ABCDEFGHIJKL"[:count * inputs]) or len(outs) != count or any(len(name) > 1 or name <= ins[-1] for name in outs):
        return pins, []
    wanted = {str(i // inputs + 1) + "ABCD"[i % inputs]: (name,) for i, name in enumerate(ins)}
    wanted.update({str(i + 1) + "Y": (name,) for i, name in enumerate(outs)})
    pins, _ = p.called(pins, VCC=("VDD",), GND=("VSS",), **wanted)
    return pins, ["The document has other names: %s." % ", ".join("%s for %s" % (p.raw[name], name) for name, _, _ in pins if p.raw.get(name, name) != name)]


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins(NAMES)
    if any(kind == "bidir" for _, kind, _ in pins):
        # Both ends of each line are input and output in turn: a transceiver.
        import level_shifter
        return level_shifter.build(sheet, row)
    pins, renamed = letters_only(p, pins)
    function = p.text("function")
    if function not in TRUTH:
        raise Missing("a model for the function " + str(function))
    count, inputs = int(p.need("gates")), int(p.value("gate_inputs", default=1))
    names = {name: kind for name, kind, _ in pins}
    power = [name for name, kind, _ in pins if kind == "power-in"]
    if len(power) != 1:
        raise Missing("a model for more than one supply")
    vcc = power[0]
    # 1A1 to 1Y1 while 1OE enables the first four, and so on: the 74x244.
    banks = count == 8 and inputs == 1 and {"1A1", "1Y1", "2A4", "2Y4", "1OE", "2OE"} <= set(names)
    gates = [([bank + "A" + n], bank + "Y" + n, bank + "OE") for bank in "12" for n in "1234"] if banks else []
    if any(name not in names for ins, out, _ in gates for name in ins + [out]):
        raise Missing("a model for two banks without all of 1A1 to 2Y4")
    for g in range(0 if banks else count):
        n = "" if count == 1 and "Y" in names else str(g + 1)
        ins = [n + letter for letter in "ABCD"[:inputs]]
        enable = next((e for e in (n + "OE", "OE") if e in names), None)
        if n + "Y" not in names or any(i not in names for i in ins):
            raise Missing("a model for these names of pins: it knows A B and Y, 1A 1B and 1Y, OE and 1OE")
        gates.append((ins, n + "Y", enable))
    known = {vcc} | {name for ins, out, enable in gates for name in ins + [out, enable] if name}
    strange = [name for name, kind, _ in pins if name not in known and kind not in ("ground", "no-connect")]
    if strange:
        raise Missing("a model for the pin " + strange[0])
    least, top, page = p.limit("operating", vcc)
    if not least or not top:
        raise Missing("limits operating " + vcc)
    supply = (number(least), number(top))
    high = points(p, ["input_high"], "least", supply) or points(p, ["input_rise"], "most", supply)
    low = points(p, ["input_low"], "most", supply) or points(p, ["input_fall"], "least", supply)
    if not high or not low:
        raise Missing("input_high and input_low, or the thresholds of its inputs")
    schmitt = bool(p.lines("input_rise")) and not p.lines("input_high")
    vih, vil = line_through(high, True), line_through(low, False)
    sinks = [(number(one.condition["isink"]), number(one.most or one.typical)) for one in p.lines("output_low") if one.condition.get("isink", "-") != "-" and (one.most or one.typical)]
    if not sinks:
        raise Missing("output_low with its isink")
    # Where the highest supply is more than five times the lowest one, as in the CD4000 family, the output is much weaker at the low end:
    # the weakest of what is guaranteed holds everywhere.
    wide = supply[1] > 5 * supply[0]
    amps, volts = max(sinks, key=lambda one: one[1] / one[0]) if wide else max(sinks)
    drive = volts / amps
    delays = []
    for one in p.lines("delay"):
        span = reach(one.condition.get("vcc", "-"))
        if span and (one.typical or one.most):
            delays.append((sum(span) / 2, number(one.typical or one.most)))
    if not delays:
        raise Missing("delay with its vcc")
    slow, fast = min(delays), max(delays)
    quiet = p.value("supply_current", ("most", "typical"))
    if quiet is None:
        raise Missing("supply_current")
    style = {"open-drain": "open drain", "three-state": "three-state"}.get(p.text("output"), "")
    part = Part(p, "logic", "%s, %s %s%s%s, %s to %s, %s" % (
        p.number, count, function if count == 1 else function + "s", " with %d inputs" % inputs if inputs > 1 else "", ", " + style if style else (", Schmitt inputs" if schmitt else ""),
        words(least), words(top), case_name(p)))
    part.notes += renamed
    part.uses = ["passive", "logic/gate"] + (["model/gate-banks"] if banks else [])
    if function in ("and", "buffer") and not any(enable for _, _, enable in gates) and p.text("output") != "open-drain":
        part.extra.append('param low-while-low text "%s"' % "; ".join("%s: %s" % (out, " ".join(ins)) for ins, out, _ in gates))
    if function == "inverter" and not any(enable for _, _, enable in gates) and p.text("output") != "open-drain":
        part.extra.append('param inverts text "%s"' % "; ".join("%s: %s" % (out, ins[0]) for ins, out, _ in gates))
    truth = sum(1 << row_ for row_ in range(1 << inputs) if TRUTH[function]([bool(row_ >> i & 1) for i in range(inputs)]))
    part.extra.append("param truth number %d" % truth)
    if any(enable for _, _, enable in gates):
        active = p.text("enable_level")
        if active not in ("high", "low"):
            raise Missing("enable_level")
        part.extra.append("param enable number %d" % ((1 << count) - 1 if active == "high" else 0))
    part.extra += ["param delay time " + si(fast[1], "s"), "param delay_at voltage " + si(fast[0], "V")]
    if slow[0] < 0.95 * fast[0]:
        part.extra += ["param slow time " + si(slow[1], "s"), "param slow_at voltage " + si(slow[0], "V")]
    part.extra.append("param quiet current " + si(quiet, "A"))
    step = p.value("supply_current_step", ("typical", "most"))
    if step:
        drop = 2.1 if vih[0] < 0.1 else 0.6
        part.extra += ["param uneasy current " + si(step, "A"), "param uneasy_drop voltage " + si(drop, "V")]
        part.estimate("That an input takes the additional current when it is %s below the supply is an estimate." % words(si(drop, "V")))
    in_words = "supply %s %s %s" % (vcc, level("vih", vih), level("vil", vil))
    if p.value("input_capacitance"):
        in_words += " capacitance " + si(p.value("input_capacitance"), "F")
    leak = [number(one.most or one.typical) for one in p.lines("input_current") if one.most or one.typical]
    if leak and max(leak) > 0:
        in_words += " leakage " + si(max(leak), "A")
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if not text and kind in ("input", "output") and p.text("above_supply") != "yes":
            text = "absolute -0.5V.. over-supply 0.5V"
            part.limits += [("absolute", name, "", "", "-"), ("over-supply", name, "", "", "-")]
            part.estimate("That a signal may stand 0.5 V beyond the supply and ground is an estimate: the document names no voltage, only a current for the diodes that conduct from there on.")
        carries, page_ = p.limit("max", name)[1:]
        if name == vcc:
            text = "operating %s..%s %s" % (least, top, text)
            if not step:
                text = "draws %s " % si(quiet, "A") + text
            else:
                text = "draws %s " % si(quiet + step * inputs * count, "A") + text
            part.limits.append(("operating", vcc, least, top, page))
        elif kind == "input":
            text = in_words + " " + text + " required"
        elif kind in ("output", "open-drain", "bidir"):
            text = "supply %s drive %s %s" % (vcc, si(drive, "ohm"), text)
            by = next((enable for _, out, enable in gates if out == name), None)
            if by:
                text += " off-while %s %s" % (by, "low" if active == "high" else "high")
            if carries:
                text += " max " + carries
                part.limits.append(("max", name, "", carries, page_))
            if kind == "bidir":
                raise Missing("a model for a pin that is input and output in turn")
        part.pin(name, kind, pads, text)
    part.needs.append("need decoupling %s 100nF within 5mm" % vcc)
    part.behavior = ['behavior "%s" { symbol gate; supply %s on %s off %s }' % ("model/gate-banks/banks.c" if banks else "logic/gate/gate.c", vcc, si(0.85 * supply[0], "V"), si(0.75 * supply[0], "V"))]
    part.notes.append("The levels of its inputs are straight lines over the supply that lie inside what the document guarantees.%s" % (
        " A Schmitt input switches here where the last piece would." if schmitt else ""))
    part.notes.append("The resistance of its outputs is the highest guaranteed voltage divided by its current, %s at %s." % (words(si(volts, "V")), words(si(amps, "A"))))
    part.estimate("The supply at which it begins to work is an estimate, 0.85 times the lowest.")
    part.rate_as_read("theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    if "theta-ja" in part.ratings:
        derived_watts(part)
    part.draw([one[0] for one in part.table])
    volts_at = min(fast[0], supply[1])
    part.told = dict(gates=gates, banks=banks, grounds=[name for name, kind, _ in pins if kind == "ground"], vcc=vcc, volts=volts_at, inputs=inputs, function=function, vih=at(vih, volts_at), vil=at(vil, volts_at),
                     drive=drive, sink=amps, low=volts, delay=fast[1], active=p.text("enable_level"), open=p.text("output") == "open-drain", absolute=p.limit("absolute", vcc)[1], quiet=quiet)
    return part


def bench(names):
    """All rows of the truth, with inputs that are only just high or low, outputs that carry a load, and the delay."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            volts = t["volts"]
            device += ["net V%s %s" % (n, si(volts, "V")), "u%s: %s" % (n, call(name, group, part)), "u%s.%s -- V%s" % (n, t["vcc"], n)] + ["u%s.%s -- GND" % (n, one) for one in t["grounds"]]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n]
            steps.append("set s%s.volts %s" % (n, si(volts, "V")))
            letters = "ABCD"[:t["inputs"]]
            high, low = min(t["vih"] + 0.01, volts), max(t["vil"] - 0.01, 0.0)
            for k, letter in enumerate(letters):
                device.append("net %s%s" % (letter, n))
                harness += ["%s%s: BenchSupply" % (letter.lower(), n), "%s%s.P -- %s%s" % (letter.lower(), n, letter, n), "%s%s.N -- GND" % (letter.lower(), n)]
                if volts < 4.5:
                    # A supply of the bench begins with 5 V, more than some of these inputs bear.
                    steps.append("set %s%s.volts %s" % (letter.lower(), n, si(low, "V", 4)))
            enabled = any(enable for _, _, enable in t["gates"])
            if enabled:
                device.append("net E%s" % n)
                harness += ["e%s: BenchSupply" % n, "e%s.P -- E%s" % (n, n), "e%s.N -- GND" % n]
                on, off = (high, low) if t["active"] == "high" else (low, high)
                steps.append("set e%s.volts %s" % (n, si(on, "V", 4)))
                device += ["u%s.%s -- %s%s" % (n, one, "F" if t["banks"] and one == "2OE" else "E", n) for one in dict.fromkeys(enable for _, _, enable in t["gates"] if enable)]
                if t["banks"]:
                    device.append("net F%s" % n)
                    harness += ["f%s: BenchSupply" % n, "f%s.P -- F%s" % (n, n), "f%s.N -- GND" % n]
                    steps.append("set f%s.volts %s" % (n, si(on, "V", 4)))
            # Not more than a small resistor bears, and not more than the current of the table.
            sink = min(0.8 * t["sink"], 0.05 / volts)
            load = stocked(volts / sink)
            for k, (ins, out, _) in enumerate(t["gates"]):
                device += ["u%s.%s -- %s%s" % (n, one, letter, n) for one, letter in zip(ins, letters)]
                device += ["net Y%s_%d" % (n, k + 1), "u%s.%s -- Y%s_%d -- r%s_%d: Res(%s) -- V%s" % (n, out, n, k + 1, n, k + 1, si(load, "ohm"), n)]
            down = 1.02 * volts * t["drive"] / (load + t["drive"]) + 0.002
            count = 1 << t["inputs"]
            before = None
            for row in range(count + 1):
                bits = [bool(row % count >> k & 1) for k in range(t["inputs"])]
                answer = TRUTH[t["function"]](bits)
                at_ms = row + 1
                steps += ["at %dms set %s%s.volts %s" % (at_ms, letter.lower(), n, si(high if bit else low, "V", 4)) for letter, bit in zip(letters, bits)]
                want = "%s..%s" % ((si(0.98 * volts, "V", 4), si(1.01 * volts, "V", 4)) if answer else ("0V", si(down, "V", 4)))
                steps += ["expect volts Y%s_%d %s from %d.1ms to %d.9ms" % (n, k + 1, want, at_ms, at_ms) for k in range(len(t["gates"]))]
                if before is not None and before != answer and not t["open"]:
                    # Not before two thirds of the delay, and at the latest after half as much again.
                    old = "%s..%s" % ((si(0.98 * volts, "V", 4), si(1.01 * volts, "V", 4)) if before else ("0V", si(down, "V", 4)))
                    steps.append("expect volts Y%s_1 %s from %sus to %sus" % (n, old, plain(at_ms * 1e3 + 0.1 * t["delay"] * 1e6, 10), plain(at_ms * 1e3 + 0.66 * t["delay"] * 1e6, 10)))
                before = answer
            end = count + 2
            if enabled:
                # Switched off, all that is left at an output is its resistor.
                low_row = next(row for row in range(count) if not TRUTH[t["function"]]([bool(row >> k & 1) for k in range(t["inputs"])]))
                steps += ["at %dms set %s%s.volts %s" % (end, letter.lower(), n, si(high if low_row >> k & 1 else low, "V", 4)) for k, letter in enumerate(letters)]
                steps.append("at %dms set e%s.volts %s" % (end, n, si(off, "V", 4)))
                free, held = "%s..%s" % (si(0.98 * volts, "V", 4), si(1.01 * volts, "V", 4)), "0V..%s" % si(down, "V", 4)
                # Of two banks the first lets go alone, then both have, then the first is back.
                rounds = [(free, free)]
                if t["banks"]:
                    steps += ["at %dms set f%s.volts %s" % (end + 1, n, si(off, "V", 4)), "at %dms set e%s.volts %s" % (end + 2, n, si(on, "V", 4))]
                    rounds = [(free, held), (free, free), (held, free)]
                for first, second in rounds:
                    steps += ["expect volts Y%s_%d %s from %d.1ms to %d.9ms" % (n, k + 1, first if k < 4 else second, end, end) for k in range(len(t["gates"]))]
                    end += 1
            last = max(last, end)
    text = "// Every row of the truth, with inputs 10 mV beyond their levels and a load at each output; then the delay.\nuse passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario decides for %dms {\n" % last + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    if names[0][1][0].told["absolute"]:
        files["wrong/too-high.nhl"] = too_high(names[0][0], names[0][1])
    return files


def too_high(name, group):
    part, t = group[0], group[0].told
    volts = 1.1 * number(t["absolute"])
    ties = sorted({one for ins, _, enable in t["gates"] for one in ins + ([enable] if enable else [])})
    return """// C004
// A tenth more than its supply pin bears.
use passive
use %s
use world/bench-supply

device Wrong {
    net MAIN %s
    net GND ground
    u: %s
    u.%s -- MAIN
%s    harness {
        main: BenchSupply
        main.P -- MAIN
        main.N -- GND
    }
    board { test-points none }
}
""" % (part.path, si(volts, "V", 4), call(name, group, part), t["vcc"], "".join("    u.%s -- GND\n" % one for one in t["grounds"] + ties))
