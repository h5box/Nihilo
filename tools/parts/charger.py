"""Linear chargers for lithium cells whose current a resistor sets."""

import re
import charger_buck
from case import case_name
from linear_regulator import levels
from package import Part, block, call, derived_watts, lockout, stocked, words
from sheet import Missing, Product, number, plain, si, split

GROUP = "battery"
TITLE = "Linear charger for lithium cells"
# The names that model/cell-charger/charge.c knows.
NAMES = {"vin": ("VCC", "Vcc", "VIN", "VDD", "IN"), "bat": ("BAT", "VBAT", "OUT"), "prog": ("PROG", "ISET", "IREF"), "charges": ("CHRG", "CHG", "STAT", "STAT1"), "full": ("STDBY", "DONE", "STAT2"),
         "good": ("PG",), "en": ("CE", "EN"), "ts": ("TS", "TEMP", "NTC")}


# K/W in still air where the document has none: what the other chargers of this file have in such a case.
THETA = {"SOT-23-6": 200.0, "DFN-8": 60.0}


def resistor(line):
    """Whether the line holds at one resistor and not over a range of them."""
    rset = line.condition.get("rset", "-")
    return split(rset) and ".." not in rset


def share(p, item, whole, order=("typical", "least", "most")):
    """A number that is printed as itself or in per cent of another, as itself."""
    line = (p.lines(item) or [None])[0]
    text = line and next((getattr(line, end) for end in order if getattr(line, end)), None)
    if not text:
        return None
    return number(text) * whole if split(text)[1] == "%" else number(text)


def build(sheet, row):
    p = Product(sheet, row)
    if p.text("topology") == "switching":
        part = charger_buck.build(sheet, p)
        part.bench = charger_buck.bench
        return part
    pins = p.pins(("CHRG", "CHG", "DONE", "STDBY", "CE", "PG"))
    has = {what: next((name for name, _, _ in pins if name in names), None) for what, names in NAMES.items()}
    for what in ("vin", "bat", "prog"):
        if not has[what]:
            raise Missing("a model for a charger without a pin %s, or with another name for it" % what.upper())
    if p.text("topology") != "linear":
        raise Missing("topology")
    if p.text("feeds_system") == "yes":
        raise Missing("a model for a charger that also feeds the device")
    volts = p.need("charge_voltage")
    if not p.text("charge_voltage"):
        raise Missing("a model for a charger whose voltage a resistor chooses")
    table = [(number(line.condition["rset"]), number(line.typical or line.most or line.least)) for line in p.lines("charge_current") if resistor(line)]
    constant = p.value("current_constant", ("typical", "least", "most"))
    if not constant and not table:
        raise Missing("current_constant or charge_current with its resistor")
    if not constant:
        ohms, amps = table[len(table) // 2]
        constant = ohms * amps
    top = p.limit("amps")[1]
    if not top:
        raise Missing("limits amps")
    most = number(top)
    part = Part(p, "other", "%s, %s, %s, %s" % (p.number, words(si(volts, "V", 4)), words(si(most, "A")), case_name(p)))
    part.uses = ["passive", "model/cell-charger", "model/charger"]

    slow, slow_line = share(p, "slow_threshold", volts), (p.lines("slow_current") or [None])[0]
    if slow_line and not slow:
        slow = 0.69 * volts
        part.estimate("Below which voltage of the cell it charges slowly is an estimate, %s: the document names the current alone." % words(si(slow, "V", 3)))
    if slow and slow_line:
        rset = slow_line.condition.get("rset", "-")
        whole = constant / number(rset) if resistor(slow_line) else most
        slow_share = share(p, "slow_current", whole) / whole
    else:
        slow, slow_share = 0.0, 0.1
        part.notes.append("Its document names no slow charge of an empty cell, so it charges any with all its current.")
    end_line = (p.lines("end_current") or [None])[0]
    if not end_line:
        raise Missing("end_current")
    rset = end_line.condition.get("rset", "-")
    whole = constant / number(rset) if resistor(end_line) else most
    end = share(p, "end_current", whole) / whole
    again = share(p, "again_threshold", volts)
    if again is None:
        raise Missing("again_threshold")
    again = volts - again if again < 0.3 * volts else again
    theta = p.high("theta-ja")
    usual = THETA.get(re.sub("L$", "", p.case_name))
    if not theta and not usual:
        raise Missing("limits theta-ja")
    if not theta:
        theta = usual
        part.estimate("How warm it gets is an estimate, %s K for each watt: the document has no number for it." % plain(theta))
    less = p.value("regulation_temperature", ("typical", "least", "most"))
    if not less:
        less = 140.0
        part.estimate("From which temperature on it gives less is an estimate, 140 C, and nothing 10 K above.")
    else:
        part.estimate("That it gives nothing any more 10 K above %s C is an estimate." % plain(less))
    pass_ohms, dropout = p.value("pass_ohms"), (p.lines("dropout") or [None])[0]
    if not pass_ohms and dropout and split(dropout.condition.get("iout", "-")):
        pass_ohms = number(dropout.typical or dropout.most) / number(dropout.condition["iout"])
    if not pass_ohms:
        pass_ohms = 0.5
        part.estimate("The resistance of its transistor is an estimate, 0.5 ohm.")
    part.estimate("Estimates: 1 V at %s with its full current, 30 mohm in its output, 0.1 V that the input has to be above the cell, and that the slow charge ends a fiftieth of the voltage higher than it begins." % has["prog"])
    part.estimate("A resistor at %s of more than fifty times the smallest one counts as none, an estimate." % has["prog"])
    busy, idle, drain = p.value("supply_current") or 0.0, p.value("standby_current"), p.value("battery_drain") or 0.0
    if idle is None:
        idle = 0.5 * busy
        part.estimate("What it takes when the cell is full is an estimate, half of what it takes while it charges.")
    least_ohms = constant / most
    values = [("full voltage", si(volts, "V", 5)), ("again voltage", si(again, "V", 4)), ("slow voltage", si(slow, "V", 4)), ("slow_share number", plain(slow_share, 4)), ("end_share number", plain(end, 4)),
              ("amp_ohms number", plain(constant, 5)), ("prog_volts voltage", "1V"), ("most_ohms resistance", si(50 * least_ohms, "ohm")), ("least_ohms resistance", si(0.98 * least_ohms, "ohm")), ("out_ohms resistance", "30mohm"),
              ("theta number", plain(theta)), ("less_from number", plain(less)), ("busy current", si(busy, "A")), ("idle current", si(idle, "A"))]
    enable_low = p.text("enable_active", default="high") == "low"
    if has["en"]:
        values.append(("on_level number", "0" if enable_low else "1"))
    ts, middle, limits = has["ts"], None, []
    if ts:
        for item in ("cold_threshold", "hot_threshold"):
            line = (p.lines(item) or [None])[0]
            if item == "cold_threshold" and not line and p.lines("hot_threshold"):
                # Only one comparator: there is no voltage at the pin that means too cold.
                only = p.lines("hot_threshold")[0].typical
                limits.append((2.0 if split(only)[1] == "%" else 100.0, split(only)[1] == "%"))
                part.notes.append("It has one limit for the temperature: no cell is too cold for it.")
                continue
            text = line and (line.typical or line.most or line.least)
            if not text:
                raise Missing("%s, for the pin %s" % (item, ts))
            limits.append((number(text), split(text)[1] == "%"))
        (cold, shares), (hot, also) = limits
        if shares != also or cold <= hot:
            raise Missing("cold_threshold and hot_threshold in one unit, the cold one higher")
        middle = (cold + hot) / 2 if p.lines("cold_threshold") else 1.4 * hot
        values += [("cold number", plain(cold, 4)), ("hot number", plain(hot, 4)), ("shares number", "1" if shares else "0")]
        if not shares:
            part.notes.append("Left out: the current out of %s; the voltage there is what the board makes of it." % ts)
    part.extra += ["param %s %s" % one for one in values]

    least_in, top_in, page = p.limit("operating", has["vin"])
    if not least_in or not top_in:
        raise Missing("limits operating " + has["vin"])
    gnd = next((name for name, kind, _ in pins if kind == "ground" and name != "EP"), "EP")
    status = p.lines("status_low")
    drive = "50ohm"
    if status and split(status[0].condition.get("isink", "-")):
        drive = si(number(status[0].typical or status[0].most) / number(status[0].condition["isink"]), "ohm")
    pulled = p.value("enable_ohms") or p.text("enable_open")
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if "over-supply" in text:
            text = "supply %s %s" % (has["vin"], text)
        if name == has["vin"]:
            text = "operating %s..%s %s" % (least_in, top_in, text)
            part.limits.append(("operating", name, least_in, top_in, page))
        elif name == has["bat"]:
            kind_out = "operating 0V..%s" % si(p.value("charge_voltage", ("most", "typical")), "V", 5)
            part.limits.append(("operating", name, "", "", "-"))
            text = kind_out + " " + text
            kind = "power-out"
        elif name == has["en"]:
            high, low = levels(p, name)
            text = "vih %s vil %s %s" % (si(high, "V"), si(low, "V"), text) + ("" if pulled else " required")
        elif name in (has["prog"], ts):
            text += " required"
        elif kind in ("open-drain", "output"):
            if kind == "output":
                raise Missing("a model for the pin %s that drives both ways" % p.raw[name])
            text = "drive %s %s optional" % (drive, text)
            if name not in (has["charges"], has["full"], has["good"]):
                part.notes.append("Left out: what %s says; it never pulls down." % name)
        elif name == "ISET2":
            kind, text = "analog", text + " required"
            part.notes.append("ISET2 is on ground, where the resistor at %s says the current: left out are its other two levels, which choose 100 and 500 mA." % has["prog"])
        elif name == "FB":
            text += " required"
            part.notes.append("FB is at the cell. Left out: that a resistor in series with it raises the voltage.")
        elif kind == "input":
            raise Missing("a model for the pin " + p.raw[name])
        elif kind not in ("ground", "no-connect"):
            text += " optional"
            part.notes.append("Left out: what happens at %s." % name)
        part.pin(name, kind, pads, text)
    cap = lambda item: si(p.value(item, ("typical", "least", "most")) or 1e-6, "F")
    part.needs = ["need decoupling %s %s within 10mm" % (has["vin"], cap("input_capacitor")), "need decoupling %s %s within 10mm" % (has["bat"], cap("output_capacitor"))]
    part.model = ["ldo pass %s %s %s enable volts %s dropout_ohms %s limit 0.01A iq 0A en_volts 1V out_ohms 30mohm line 0" % (has["vin"], has["bat"], gnd, si(volts, "V", 5), si(pass_ohms, "ohm")),
                  "supply run enable %s volts 0V ohms 1kohm" % gnd, "supply prog %s %s volts 0V ohms 1kohm" % (has["prog"], gnd), "load rest %s %s amps %s volts_min 0.5V" % (has["vin"], gnd, si(idle, "A"))]
    if drain:
        part.model.append("load leak %s %s amps %s volts_min 0.5V" % (has["bat"], gnd, si(drain, "A")))
    if has["en"] and pulled:
        ohms = si(p.value("enable_ohms") or 1e6, "ohm")
        lifts = (p.text("enable_open") == "on") != enable_low
        part.model.append("supply en_high %s %s volts %s ohms %s" % (has["en"], gnd, si(1.5 * levels(p, has["en"])[0], "V"), ohms) if lifts else "resistor en_pull %s %s ohms %s" % (has["en"], gnd, ohms))
        if lifts:
            part.estimate("What an open %s rises to is an estimate." % has["en"])
    begins, ends = lockout(part, number(least_in))
    part.behavior = ['behavior "model/cell-charger/charge.c" { symbol cell_charger_model; supply %s on %s off %s }' % (has["vin"], si(begins, "V"), si(ends, "V"))]
    if p.value("timer"):
        part.notes.append("Left out: that it gives up after %s s." % plain(p.value("timer")))
    part.rate_as_read("amps", "theta-ja", "junction", "ambient", "esd-hbm")
    part.to_board("theta_jc_bottom", "theta_jb")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    # At 30 K above the room it still gives all that is asked for.
    supply = min(max(5.0, 1.15 * volts, 1.05 * number(least_in)), 0.95 * number(top_in))
    cell = max(0.9 * volts, 1.1 * slow) if slow else 0.9 * volts
    if supply < volts + 0.2:
        raise Missing("an input high enough for its cells")
    want = min(0.8 * most, 0.5 * (less - 25) / theta / (supply - cell), 0.7 * (supply - cell) / pass_ohms)
    set_ohms = stocked(max(constant / want, 1.05 * least_ohms))
    part.told = dict(has=has, grounds=[name for name, kind, _ in pins if kind == "ground" or name == "ISET2"], senses=[name for name, _, _ in pins if name == "FB"], volts=volts, again=again, slow=slow, slow_share=slow_share, supply=supply, cell=cell, set=set_ohms, amps=constant / set_ohms,
                     middle=middle and (middle * supply if limits[0][1] else middle), too_hot=ts and 0.8 * limits[1][0] * (supply if limits[1][1] else 1), low=enable_low, bears=p.limit("absolute", has["en"])[1] if has["en"] else None,
                     line=p.lines("charge_voltage")[0], absolute=p.limit("absolute", has["vin"])[1], idle=idle, drain=drain,
                     status=min([number(p.limit("absolute", has[what])[1] or "1000V") for what in ("charges", "full") if has[what]] or [1000.0]))
    return part


def board(name, group, part, n, change=()):
    t = dict(part.told, **dict(change))
    has = t["has"]
    device = ["net V%s %s" % (n, si(t["supply"], "V", 4)), "net B%s" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.%s -- V%s" % (n, has["vin"], n), "u%s.%s -- B%s" % (n, has["bat"], n)]
    device += ["u%s.%s -- GND" % (n, one) for one in t["grounds"]] + ["u%s.%s -- B%s" % (n, one, n) for one in t["senses"]]
    device += ["net P%s" % n, "u%s.%s -- P%s -- set%s: Res(%s) -- GND" % (n, has["prog"], n, n, si(t["set"], "ohm"))]
    harness = ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "b%s: BenchSupply" % n, "b%s.P -- B%s" % (n, n), "b%s.N -- GND" % n]
    if has["en"]:
        device.append("u%s.%s -- %s" % (n, has["en"], "GND" if t["low"] else "V%s" % n))
    if has["ts"]:
        device += ["net T%s" % n, "u%s.%s -- T%s" % (n, has["ts"], n)]
        harness += ["t%s: BenchSupply" % n, "t%s.P -- T%s" % (n, n), "t%s.N -- GND" % n]
    for i, what in enumerate(("charges", "full")):
        if has[what] and not t["supply"] > t["status"]:
            device += ["net S%s_%d" % (n, i), "V%s -- r%s_%d: Res(10k) -- S%s_%d -- u%s.%s" % (n, n, i, n, i, n, has[what])]
    return device, harness


def bench(names):
    """All its current into a good cell, little into an empty one, none into a full one, again when it has lost some; and none when it is too hot."""
    device, harness, steps, last = [], [], [], 0
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:2]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            has = t["has"]
            a, b = board(name, group, part, n)
            device, harness = device + a, harness + b
            now = 0

            def step(cell, low, high, state, more=""):
                nonlocal now
                steps.append("at %dms set b%s.volts %s" % (now, n, si(cell, "V", 5)) if now else "set b%s.volts %s" % (n, si(cell, "V", 5)))
                if more:
                    steps.append("at %dms %s" % (now, more))
                steps.append("expect current b%s %s..%s from %dms to %dms" % (n, si(low, "A", 4) if low else "", si(high, "A", 4), now + 10, now + 20))
                for i, what in enumerate(("charges", "full")):
                    if has[what] and state is not None:
                        steps.append("expect volts S%s_%d %s from %dms to %dms" % (n, i, "..0.5V" if state == what else "%s.." % si(0.9 * t["supply"], "V", 3), now + 10, now + 20))
                now += 20
            steps += ["set s%s.volts %s" % (n, si(t["supply"], "V", 4))] + (["set t%s.volts %s" % (n, si(t["middle"], "V", 4))] if has["ts"] else [])
            small = 1.5 * t["drain"] + 10e-6
            step(t["cell"], 0.96 * t["amps"], 1.04 * t["amps"], "charges")
            if t["slow"]:
                step(0.85 * t["slow"], 0.94 * t["slow_share"] * t["amps"], 1.06 * t["slow_share"] * t["amps"], "charges")
            line = t["line"]
            step(1.002 * number(line.most or line.typical), 0, small, "full")
            step((t["again"] + t["volts"]) / 2, 0, small, "full")
            step(0.985 * t["again"], 0.4 * t["amps"], 1.04 * t["amps"], "charges")
            if has["ts"]:
                step(t["cell"], 0, small, "neither", "set t%s.volts %s" % (n, si(t["too_hot"], "V", 4)))
            last = max(last, now)
    uses = "use passive\nuse world/bench-supply\nuse %s\n\n" % names[0][1][0].path
    text = "// All its current goes into a good cell, little into an empty one, none into a full one until that has lost some.\n" + uses + "device Test {\n    net GND ground\n"
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario charges for %dms {\n" % last + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    name, group = names[0]
    t = group[0].told
    if t["absolute"] and 2.2 * number(t["absolute"]) <= 50:
        device, harness = board(name, group, group[0], "1", {"supply": 1.1 * number(t["absolute"])}.items())
        files["wrong/too-high.nhl"] = "// C004\n// A tenth more than its input bears.\n" + uses + "\n".join(block("device Wrong", ["net GND ground"] + device + block("harness", harness) + ["board { test-points none }"])) + "\n"
    return files
