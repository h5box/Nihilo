"""Fuses, and those that reset themselves. The simulated one never blows: whatever is more than it carries is told."""

from case import case_name
from package import Part, call, stacked, words
from sheet import Missing, Product, number, si

GROUP = "fuse"
TITLE = "Fuse"


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    ends = [name for name, kind, _ in pins if kind != "no-connect"]
    if len(ends) != 2:
        raise Missing("a model for a fuse with %d ends" % len(ends))
    again = sheet.family == "ptc"
    amps, volts = p.limit("amps"), p.limit("volts")
    if not amps[1] or not volts[1]:
        raise Missing("limits amps and volts")
    line = (p.lines("ohms_after" if again else "cold_ohms") or [None])[0]
    drop = p.value("drop")
    if not line and (again or drop is None):
        raise Missing("ohms_after" if again else "cold_ohms")
    ohms = number(line.most or line.typical) if again else number(line.typical or line.most) if line else drop / number(amps[1])
    part = Part(p, "fuse", "%s, %s, %s, %s, %s" % (p.number, "resettable" if again else (p.text("speed") or "fuse").replace("-", " "), words(amps[1]), words(volts[1]), case_name(p)))
    part.params = [("amps", "current")]
    part.color = "#2f5d3a" if again else "#e8e4d8"
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    part.through = " ".join(ends)
    part.model.append("resistor r %s %s ohms %s" % (*ends, part.atom("ohms", si(ohms, "ohm", 4))))
    if again:
        part.notes.append("As high as it may be an hour after soldering or tripping. The simulated one does not trip: whatever is more than it holds is told.")
        trip, time = p.value("trip_current"), (p.lines("trip_time") or [None])[0]
        if trip:
            text = "%s trips at %s" % (p.number, words(si(trip, "A")))
            if time and time.condition.get("itest", "-") != "-":
                text += ", and lets %s pass for up to %s" % (words(time.condition["itest"]), words(time.most or time.typical))
            part.notes.append(text + ".")
        hold = [one for one in p.lines("hold") if one.condition.get("ta", "-") != "-"]
        if hold:
            part.notes.append("%s holds %s." % (p.number, ", ".join("%s at %s" % (words(one.typical or one.least or one.most), words(one.condition["ta"])) for one in hold)))
    else:
        part.notes.append("%s. The simulated one does not blow: whatever is more than its rating is told." % ("Cold" if line else "From its voltage drop at the rated current"))
        times = [one for one in p.lines("opening") if one.condition.get("load", "-") != "-"]
        for one in times:
            most = one.most or one.typical
            text = " and ".join((["%s at least" % words(one.least)] if one.least else []) + (["%s at most" % words(most)] if most else []))
            part.notes.append("At %s of its rating it opens after %s." % (one.condition["load"].replace("%", " %"), text))
        melting, breaking = p.value("melting"), p.lines("breaking")
        if melting:
            part.notes.append("%s melts with %s." % (p.number, words(p.text("melting") or "")))
        for one in breaking:
            part.notes.append("It breaks %s at %s: a source that gives more needs another." % (words(one.typical or one.most or one.least), one.condition.get("v", "its rated voltage")))
    part.rate_as_read("amps", "peak-amps", "volts", "ambient")
    part.draw([one[0] for one in part.table])
    part.told = dict(ends=ends, amps=number(amps[1]), volts=number(volts[1]), ohms=ohms)
    return part


def bench(names):
    """What it loses at half of its rating."""
    device, harness, steps = [], [], []
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:4]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            flow = min(t["amps"] / 2, 50)
            rail = min(t["volts"], 24)
            device += ["net V%s %s" % (n, si(rail, "V")), "net O%s %s" % (n, si(rail, "V")), "f%s: %s" % (n, call(name, group, part)), "f%s.%s -- V%s" % (n, t["ends"][0], n), "f%s.%s -- O%s" % (n, t["ends"][1], n)]
            harness += ["s%s: BenchSupply" % n, "s%s.P -- V%s" % (n, n), "s%s.N -- GND" % n, "a%s: BenchLoad" % n, "a%s.P -- O%s" % (n, n), "a%s.N -- GND" % n]
            left = rail - flow * (0.05 + t["ohms"])
            steps += ["set s%s.volts %s" % (n, si(rail, "V")), "at 1ms set a%s.amps %s over 1ms" % (n, si(flow, "A", 4)),
                      "expect volts O%s %s..%s from 5ms" % (n, si(left - 0.01 * flow * t["ohms"] - 1e-4, "V", 6), si(left + 0.01 * flow * t["ohms"] + 1e-4, "V", 6))]
    text = "// What it loses at half of its rating.\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario carries for 10ms {\n" + "".join("    %s\n" % line for line in steps) + "}\n"
    name, group = names[0]
    return {"main.nhl": text, "wrong/too-much-current.nhl": too_much(name, group), "wrong/too-high.nhl": too_high(name, group)}


def too_much(name, group):
    part, t = group[0], group[0].told
    rail = si(min(t["volts"], 24), "V")
    return """// S003
// A tenth more than it carries, for long.
use %s
use world/bench-supply
use world/bench-load

device Wrong {
    net IN %s
    net OUT %s
    net GND ground
    f: %s
    f.%s -- IN
    f.%s -- OUT
    harness {
        s: BenchSupply
        s.P -- IN
        s.N -- GND
        a: BenchLoad
        a.P -- OUT
        a.N -- GND
    }
    board { test-points none }
}

scenario carries for 100ms {
    set s.volts %s
    at 1ms set a.amps %s over 1ms
}
""" % (part.path, rail, rail, call(name, group, part), *t["ends"], rail, si(1.1 * t["amps"], "A", 4))


def too_high(name, group):
    part, t = group[0], group[0].told
    nets, device, harness, _ = stacked(1.2 * t["volts"])
    return """// C004
// A fifth more voltage than it breaks.
use passive
use %s
use world/bench-supply

device Wrong {
%s    net OUT %s
    net GND ground
    f: %s
    f.%s -- %s
    f.%s -- OUT -- r: Res(%s) -- GND
    harness {
%s    }
    board { test-points none }
}
""" % (part.path, device, si(1.2 * t["volts"], "V", 5), call(name, group, part), t["ends"][0], nets[-1], t["ends"][1], "1M" if t["volts"] < 200 else "4.7M", harness)
