"""Chargers for lithium and lead cells that step down with one switch, a diode, a coil and a shunt on the board."""

import re
from case import case_name
from package import Part, block, call, derived_watts, lockout, words
from sheet import Missing, number, plain, si, split

VINS, SHUNTS, SWITCHES = ("VCC", "VIN"), ("CSP", "VS"), ("LX", "SW")
CHARGES, FULLS = ("CHRG", "nCHRG"), ("DONE", "nDONE", "STDBY", "nSTDBY")
SPELLED = {"nCHRG": "CHRG", "nDONE": "DONE", "nSTDBY": "STDBY"}
# What a cell and its leads have, by which the loop sees the current in the voltage; the supply of the bench has 50 mohm of it.
CELL_OHMS = 0.25


def share_of(p, item, whole):
    """The typical number of a line as a share of `whole`, whether it is printed in per cent or as itself."""
    text = p.text(item)
    if not text:
        return None
    return number(text) if split(text)[1] == "%" else number(text) / whole


def ohms_at(p, item, across, through):
    line = (p.lines(item) or [None])[0]
    given = line and line.condition.get(through, "-")
    if not line or not split(given):
        return None
    return (number(line.typical) / number(given)) if across == "volts" else number(given) / number(line.typical)


def build(sheet, p):
    pins = p.pins(tuple(SPELLED.values()))
    names = {name for name, _, _ in pins}
    one = lambda among: next((name for name in among if name in names), None)
    vin, shunt, lx, charges, full_pin = one(VINS), one(SHUNTS), one(SWITCHES), one(CHARGES), one(FULLS)
    if not (vin and shunt and charges and full_pin and "BAT" in names) or not (lx or {"DRV", "VG"} <= names):
        raise Missing("a model for a charger that switches with these pins: it wants the input, a shunt at CSP or VS, BAT, CHRG, DONE or STDBY, and DRV with VG, or LX")
    for item in ("frequency", "sleep_enter", "sleep_leave"):
        p.need(item)
    outside = not lx
    watched = p.value("feedback_voltage")
    full = watched or p.need("charge_voltage")
    sense = p.need("current_constant")
    table = [(number(line.condition["rset"]), number(line.typical)) for line in p.lines("charge_current") if split(line.condition.get("rset", "-")) and line.typical]
    # A table of shunts says it better than the round number beside it.
    shunt_ohms = 0.12 if not table else min(table, key=lambda row: abs(row[1] - 1))[0]
    if table:
        sense = dict(table)[shunt_ohms] * shunt_ohms
    top = p.limit("amps")[1]
    if not top:
        raise Missing("limits amps")
    whole = lambda item: next((number(line.condition["rset"]) for line in p.lines(item) if split(line.condition.get("rset", "-"))), None)
    slow = share_of(p, "slow_threshold", full)
    slow_amps = share_of(p, "slow_current", sense / (whole("slow_current") or shunt_ohms))
    end = share_of(p, "end_current", sense / (whole("end_current") or shunt_ohms))
    held, again, again_amps = share_of(p, "held_voltage", full) or 0.0, share_of(p, "again_threshold", full), share_of(p, "again_current", 1)
    if slow is None or slow_amps is None or end is None or (again is None and again_amps is None):
        raise Missing("slow_threshold, slow_current, end_current and again_threshold or again_current")
    again = (1 - again if again < 0.3 else again) if again else 0.0
    other = share_of(p, "other_voltage", full)
    if "CS" in names and other is None:
        raise Missing("other_voltage, which CS chooses")

    volts = "%s at its pin" % words(si(full, "V", 4)) if watched else words(si(full, "V", 4)) + (" or %s" % words(si(other * full, "V", 4)) if other else "")
    part = Part(p, "other", "%s, steps down, %s, %s, %s" % (p.number, volts, words(top), case_name(p)))
    part.uses = ["passive", "model/step-down-charger"]
    hertz = p.need("frequency")
    back, over, clear = share_of(p, "slow_hysteresis", full), share_of(p, "over_rise", 1), share_of(p, "over_fall", 1)
    if back is None:
        back = 0.025
        part.estimate("How far the cell has to fall for the slow charge to come back is an estimate, 2.5 % of its voltage.")
    if over is None:
        over, clear = 1.07, 1.02
        part.estimate("At which voltage of the cell it opens its switch at once is an estimate, 107 % of the full one, and 102 % to go on.")
    lasts = p.value("filter_time")
    if lasts is None:
        lasts = 1e-3
        part.estimate("How long the current has to be small for the end is an estimate, 1 ms.")
    busy, idle, drain = p.value("supply_current") or 0.0, p.value("standby_current"), p.value("battery_drain") or 0.0
    idle = busy if idle is None else idle
    values = [("hertz frequency", si(hertz, "Hz")), ("sense voltage", si(sense, "V", 4)), ("full voltage", si(full, "V", 5)), ("slow number", plain(slow, 4)), ("slow_back number", plain(back, 4)),
              ("slow_share number", plain(slow_amps, 4)), ("end_share number", plain(end, 4)), ("after number", plain(held, 5)), ("again number", plain(again, 5)), ("again_share number", plain(again_amps or 0, 4)),
              ("filter time", si(lasts, "s")), ("asleep voltage", si(p.need("sleep_enter"), "V")), ("awake voltage", si(p.need("sleep_leave"), "V")), ("too_much number", plain(over, 4)), ("too_much_off number", plain(clear, 4)),
              ("widest number", plain(share_of(p, "duty_most", 1) or 1, 3)), ("shortest time", "100ns"), ("busy current", si(busy, "A")), ("idle current", si(idle, "A"))]
    part.estimate("That it makes no pulse of less than 100 ns is an estimate, and so is how fast its two loops answer: the compensation that the document asks for is on the board, and does nothing here." if "COM" in names else
                  "That it makes no pulse of less than 100 ns is an estimate, and so is how fast its two loops answer.")
    if "MPPT" in names:
        values.append(("track voltage", si(p.need("track_voltage"), "V", 4)))
    elif p.value("input_floor"):
        values.append(("floor voltage", si(p.value("input_floor"), "V")))
    if other:
        values.append(("other number", plain(other, 5)))
    if outside:
        values.append(("gate_volts voltage", si(p.value("gate_voltage") or 6.3, "V")))
        if not p.value("gate_voltage"):
            part.estimate("How far it pulls the gate of the switch below its supply is an estimate, 6.3 V, as its maker's others do.")
    ts = "TS" if "TS" in names else None
    if ts:
        of = p.text("thermistor_counts")
        if not of:
            raise Missing("thermistor_counts: whether its limits are shares of the input or of VREG")
        cold, hot = p.need("cold_threshold"), p.need("hot_threshold")
        values += [("cold number", plain(cold, 3)), ("hot number", plain(hot, 3)), ("ts_of_input number", "1" if of == vin else "0")]
    part.extra += ["param %s %s" % row for row in values]

    least_in, top_in, page = p.limit("operating", vin)
    if not least_in or not top_in:
        raise Missing("limits operating " + vin)
    down = ohms_at(p, "pull_down", "amps", "vout") or 0.0
    down = 1 / down if down else 0.0
    status = (p.lines("status_low") or [None])[0]
    if status and split(status.condition.get("isink", "-")):
        down = number(status.typical or status.most) / number(status.condition["isink"])
    for line in p.lines("pull_down"):
        down = number(line.condition["vout"]) / number(line.typical)
    if not down:
        raise Missing("status_low or pull_down")
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if "over-supply" in text:
            text = "supply %s %s" % (vin, text)
        if name == vin:
            text = "operating %s..%s %s" % (least_in, top_in, text)
            part.limits.append(("operating", name, least_in, top_in, page))
        elif kind == "open-drain":
            text = "drive %s %s optional" % (si(down, "ohm", 3), text)
        elif name == "CS":
            kind, text = "analog", text + " optional"
            part.notes.append("CS high charges to %s, open to %s, and on ground it is off. That it rests at half of VREG while it is open is an estimate." % (words(si(full, "V", 4)), words(si(other * full, "V", 4))))
        elif name == "RTRICK":
            text += " optional"
        elif kind == "output":
            kind, text = "analog", text + " optional"
            part.notes.append("Left out: what %s does." % p.raw[name])
        elif name == "BAT":
            kind, text = "analog", text + " required"
        elif kind not in ("ground", "no-connect") and name not in ("VREG", "VG"):
            text += " required"
        elif name == "VREG":
            text += " optional"
        part.pin(name, kind, pads, text)
    gnd = next(name for name, kind, _ in pins if kind == "ground" and name != "EP")
    cap = lambda item, other_: si(p.value(item, ("typical", "most", "least")) or other_, "F")
    part.needs = ["need decoupling %s %s within 10mm" % (vin, cap("input_capacitor", 10e-6))]
    part.model = ["load self %s %s amps %s volts_min 1V" % (vin, gnd, si(idle, "A"))]
    if outside:
        part.needs.append("need decoupling VG to %s 100nF within 10mm" % vin)
        up, fall = ohms_at(p, "gate_up_drop", "volts", "iout"), (p.lines("gate_fall") or [None])[0]
        pull = None
        if fall and split(fall.condition.get("load", "-")):
            # From 90 to 10 % a resistor and a capacitor need 2.2 times their product.
            pull = number(fall.typical) / 2.2 / number(fall.condition["load"])
        if not up or not pull:
            up, pull = 6.0, 9.0
            part.estimate("How strong it drives the gate is an estimate: 6 ohm up and 9 ohm down, as its maker's others do.")
        part.model += ["supply gate %s VG volts 0V ohms 1ohm" % vin, "switch d_up %s DRV ron %s roff 1Gohm closed 1" % (vin, si(up, "ohm", 3)), "switch d_down DRV VG ron %s roff 1Gohm" % si(pull, "ohm", 3)]
    else:
        part.needs.append("need diode %s to %s under %s" % (gnd, lx, vin))
        # What its rating is held against is the first element.
        part.model.insert(0, "switch high %s %s ron %s roff 1Gohm" % (vin, lx, si(p.need("pass_ohms"), "ohm")))
    if "VREG" in names:
        part.model += ["supply inner VREG %s volts 3.3V ohms 100ohm" % gnd]
        part.estimate("The voltage of VREG is an estimate, 3.3 V behind 100 ohm.")
    if "CS" in names:
        part.model += ["resistor cs_up VREG CS ohms 1Mohm", "resistor cs_down CS %s ohms 1Mohm" % gnd]
    if "RTRICK" in names:
        part.model.append("supply trick RTRICK %s volts 1V ohms %s" % (gnd, si(p.need("slow_ohms"), "ohm")))
    if drain:
        part.model.append("load leak BAT %s amps %s volts_min 0.5V" % (gnd, si(drain, "A")))
    begins, ends = lockout(part, number(least_in))
    part.behavior = ['behavior "model/step-down-charger/charge.c" { symbol step_down_charger_model; supply %s on %s off %s }' % (vin, si(begins, "V"), si(ends, "V"))]
    if p.value("regulation_temperature"):
        part.notes.append("Left out: that it stops when it is too hot.")
    part.rate_as_read(*(["ambient", "esd-hbm", "theta-ja", "junction"] + ([] if outside else ["amps"])))
    if p.high("theta-ja"):
        derived_watts(part)
    part.draw([row[0] for row in part.table])
    aim = 2 * 4.2 if watched else full
    floor = max(1.25 * aim + 1, 1.1 * number(least_in))
    supply = min(floor, 0.95 * number(top_in))
    part.told = dict(vin=vin, shunt=shunt, lx=lx, charges=charges, full_pin=full_pin, names=names, grounds=[name for name, kind, _ in pins if kind == "ground"], spare=[name for name, kind, _ in pins if kind == "no-connect"],
                     full=aim, divided=watched, supply=supply, rset=shunt_ohms, amps=sense / shunt_ohms, slow=slow * aim, slow_share=slow_amps, held=held, again=again, drain=drain, idle=idle, hertz=hertz,
                     bears=p.limit("absolute", "BAT")[1], ts=ts and ((cold + hot) / 2, 0.5 * hot, of == vin), track=p.value("track_voltage"))
    return part


def board(name, group, part, n, supply=None, panel=None):
    """The maker's example: (lines of the device, lines of the harness). `panel`: ohms between the source and the input."""
    t = part.told
    volts, v = supply or t["supply"], "V" + n
    device = ["net %s %s" % (v, si(volts, "V", 4)), "net B%s %s" % (n, si(0.9 * t["full"], "V", 3)), "net X%s" % n, "net S%s" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.%s -- %s" % (n, t["vin"], v),
              "u%s.%s -- S%s" % (n, t["shunt"], n), "u%s.BAT -- B%s" % (n, n)] + ["u%s.%s -- GND" % (n, one) for one in t["grounds"]]
    source = ("net P%s %s" % (n, si(volts, "V", 4)), "P" + n) if panel else (None, v)
    if panel:
        device.append(source[0])
    harness = ["s%s: BenchSupply" % n, "s%s.P -- %s" % (n, source[1]), "s%s.N -- GND" % n]
    if panel:
        harness += ["p%s: BenchOhms(%s)" % (n, si(panel, "ohm")), "p%s.A -- P%s" % (n, n), "p%s.B -- %s" % (n, v), "cp%s: BenchFarads(22uF)" % n, "cp%s.A -- %s" % (n, v), "cp%s.B -- GND" % n]
    harness += ["k%s: BenchSchottky" % n, "k%s.A -- GND" % n, "k%s.K -- X%s" % (n, n), "l%s: BenchCoil(%s, ohms: 20mohm)" % (n, si(round(6.6 / t["hertz"] * 1e6) * 1e-6, "H")), "l%s.A -- X%s" % (n, n), "l%s.B -- S%s" % (n, n),
                "r%s: BenchOhms(%s)" % (n, si(t["rset"], "ohm")), "r%s.A -- S%s" % (n, n), "r%s.B -- B%s" % (n, n), "c%s: BenchFarads(10uF)" % n, "c%s.A -- B%s" % (n, n), "c%s.B -- GND" % n,
                "i%s: BenchOhms(%s)" % (n, si(CELL_OHMS - 0.05, "ohm")), "i%s.A -- B%s" % (n, n), "i%s.B -- E%s" % (n, n), "b%s: BenchSupply" % n, "b%s.P -- E%s" % (n, n), "b%s.N -- GND" % n]
    device.append("net E%s" % n)
    if t["lx"]:
        device.append("u%s.%s -- X%s" % (n, t["lx"], n))
    else:
        device += ["net G%s" % n, "net VG%s" % n, "u%s.DRV -- G%s" % (n, n), "u%s.VG -- VG%s" % (n, n), "q%s: Ao3401a" % n, "q%s.G -- G%s" % (n, n), "q%s.S -- %s" % (n, v), "q%s.D -- X%s" % (n, n)]
    if "COM" in t["names"]:
        device += ["net C%s" % n, "u%s.COM -- C%s" % (n, n)]
        harness += ["cc%s: BenchFarads(220nF)" % n, "cc%s.A -- C%s" % (n, n), "cc%s.B -- GND" % n]
    if "MPPT" in t["names"]:
        # The input is held at three quarters of what the panel has without a load; a source without a resistance never sinks so far.
        upper = 10e3 * (0.75 * volts / t["track"] - 1)
        device += ["net M%s" % n, "u%s.MPPT -- M%s" % (n, n)]
        harness += divider("m", n, v, "M" + n, upper)
    if t["divided"]:
        device += ["net F%s" % n, "u%s.FB -- F%s" % (n, n)]
        harness += divider("f", n, "B" + n, "F" + n, 10e3 * (t["full"] / t["divided"] - 1))
    if "VREG" in t["names"]:
        device += ["net R%s" % n, "u%s.VREG -- R%s" % (n, n), "R%s -- cr%s: Cap(100nF) -- GND" % (n, n)]
    if "CS" in t["names"]:
        device.append("u%s.CS -- R%s" % (n, n))
    if "RTRICK" in t["names"]:
        device.append("u%s.RTRICK -- GND" % n)
    if t["ts"]:
        device += ["net T%s" % n, "u%s.TS -- T%s" % (n, n)]
        harness += ["t%s: BenchSupply" % n, "t%s.P -- T%s" % (n, n), "t%s.N -- GND" % n]
    for i, what in enumerate(("charges", "full_pin")):
        device += ["net L%s_%d" % (n, i), "%s -- r%s_%d: Res(10k) -- L%s_%d -- u%s.%s" % (v, n, i, n, i, n, t[what])]
    return device, harness


def divider(what, n, top, middle, upper):
    a, b = what + "a" + n, what + "b" + n
    return ["%s: BenchOhms(%s)" % (a, si(upper, "ohm", 5)), "%s.A -- %s" % (a, top), "%s.B -- %s" % (a, middle), "%s: BenchOhms(10kohm)" % b, "%s.A -- %s" % (b, middle), "%s.B -- GND" % b]


def bench(names):
    """All its current into a good cell, little into an empty one, less and less into one that is nearly full, none after the end, and again; and a weak source is held where the divider says."""
    device, harness, steps, last, weak = [], [], [], 0, []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:1]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            a, b = board(name, group, part, n)
            device, harness = device + a, harness + b
            now = 0
            amps, full = t["amps"], t["full"]

            def step(cell, lasts, low, high, state):
                nonlocal now
                steps.append(("at %dms " % now if now else "") + "set b%s.volts %s" % (n, si(cell, "V", 5)))
                steps.append("expect current b%s %s..%s from %dms to %dms" % (n, si(low, "A", 3) if low else "", si(high, "A", 3), now + lasts - 2, now + lasts))
                for i, what in enumerate(("charges", "full_pin")):
                    steps.append("expect volts L%s_%d %s from %dms to %dms" % (n, i, "..0.8V" if state == what else "%s.." % si(0.9 * t["supply"], "V", 3), now + lasts - 2, now + lasts))
                now += lasts
            steps.append("set s%s.volts %s" % (n, si(t["supply"], "V", 4)))
            if t["ts"]:
                unit = t["supply"] if t["ts"][2] else 3.3
                steps.append("set t%s.volts %s" % (n, si(t["ts"][0] * unit, "V", 3)))
            step(0.88 * full, 8, 0.94 * amps, 1.06 * amps, "charges")
            step(0.94 * t["slow"] - amps * CELL_OHMS, 8, 0.9 * t["slow_share"] * amps, 1.1 * t["slow_share"] * amps, "charges")
            # Half the current is what lifts a cell of this voltage to the full one.
            step(full - 0.5 * amps * CELL_OHMS, 16, 0.44 * amps, 0.56 * amps, "charges")
            # One that goes on holding the voltage closes its loop to nothing slowly.
            step(1.004 * full, 20, 0, 0.01 * amps if t["held"] >= 1 else 1e-3, "full_pin")
            if t["again"]:
                step((max(t["again"], t["held"]) + 1) / 2 * full, 4, 0, 1e-3, "full_pin")
            step(0.97 * t["again"] * full if t["again"] else 0.88 * full, 8, 0.94 * amps if not t["again"] else 0.3 * amps, 1.06 * amps, "charges")
            if t["ts"]:
                steps.append("at %dms set t%s.volts %s" % (now, n, si(t["ts"][1] * unit, "V", 3)))
                step(0.88 * full, 4, 0, 1e-3, "neither")
            last = max(last, now)
            if t["track"]:
                m = n + "w"
                # It gives three times as much at three quarters of its voltage as at none, and less than the charger would take.
                ohms = 0.25 * t["supply"] / (0.5 * amps * full / (0.75 * t["supply"]))
                a, b = board(name, group, part, m, panel=ohms)
                device, harness = device + a, harness + b
                given = 0.75 * t["supply"] * 0.25 * t["supply"] / float(number(si(ohms, "ohm")))
                weak += ["set s%s.volts %s" % (m, si(t["supply"], "V", 4)), "set b%s.volts %s" % (m, si(0.88 * full, "V", 4)), "expect volts V%s %s..%s from 14ms to 20ms" % (m, si(0.735 * t["supply"], "V", 4), si(0.765 * t["supply"], "V", 4)),
                         "expect current b%s %s..%s from 14ms to 20ms" % (m, si(0.7 * given / (0.92 * full), "A", 3), si(given / (0.88 * full), "A", 3))]
    uses = "use passive\nuse world/bench-supply\nuse world/bench-parts\n%suse %s\n\n" % ("" if names[0][1][0].told["lx"] else "use transistor/ao3401a\n", names[0][1][0].path)
    text = "// All its current goes into a good cell, little into an empty one, half where that is enough, and none into a full one until that has lost some.\n" + uses + "device Test {\n    net GND ground\n"
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario charges for %dms {\n" % last + "".join("    %s\n" % line for line in steps) + "}\n"
    if weak:
        text += "\n// A source that is too weak is held at the voltage that the divider says.\nscenario tracks for 20ms {\n" + "".join("    %s\n" % line for line in weak) + "}\n"
    files = {"main.nhl": text}
    name, group = names[0]
    bears = group[0].told["bears"]
    if bears:
        device, harness = board(name, group, group[0], "1")
        cells = si(1.1 * number(bears), "V", 4)
        device = [re.sub("^(net [BE]1).*", lambda m: m.group(1) + " " + cells, line) for line in device]
        files["wrong/too-many-cells.nhl"] = "// C004\n// More cells in series than its pins bear, by a tenth.\n" + uses + "\n".join(block("device Wrong", ["net GND ground"] + device + block("harness", harness) + ["board { test-points none }"])) + "\n"
    return files
