"""A timer that a program has to begin anew, and that tells when nobody did. It watches no voltage."""

from case import case_name
from package import Part, call, derived_watts, words
from sheet import Missing, number, plain, si
from supervisor import too_high
from transceiver import carried, input_words, nominal

NAMES = ["GND", "VCC", "WDI", "nEN", "nWDO"]


def span(p, item):
    line = p.lines(item)[0]
    if not (line.least and line.typical and line.most):
        raise Missing(item + ", least, typical and most")
    return number(line.typical), "%s %s..%s bench %s..%s" % (si(number(line.typical), "s"), *(si(number(one), "s") for one in (line.least, line.most, line.least, line.most)))


def build(p, pins):
    kinds = {name: kind for name, kind, _ in pins if kind != "no-connect"}
    if sorted(kinds) != sorted(NAMES) or kinds["nWDO"] != "open-drain" or p.text("active", default="low") != "low":
        raise Missing("a model for a watchdog with these pins: it knows VCC, GND, WDI, nEN and nWDO, an open drain")
    timeout, waits = span(p, "watchdog_time")
    active, stays = span(p, "delay")
    begins = p.need("valid_from", ("typical", "most"))
    least, top, page = p.limit("operating", "VCC")
    supply, low = p.lines("supply_current"), p.lines("output_low")
    if not least or not top or not supply or not low or low[0].condition.get("isink", "-") == "-":
        raise Missing("limits operating VCC, supply_current, output_low with its isink")
    ron = number(low[0].most or low[0].typical) / number(low[0].condition["isink"])
    takes = number(supply[0].typical or supply[0].most)
    part = Part(p, "logic", "%s, watchdog, %s without an edge, then low for %s, open drain, %s" % (p.number, words(si(timeout, "s")), words(si(active, "s")), case_name(p)))
    part.uses = ["passive", "model/watchdog"]
    for name, kind, pads in pins:
        text = part.absolute(name).strip()
        if name == "VCC":
            part.limits.append(("operating", name, least, top, page))
            text = "draws %s operating %s..%s %s" % (supply[0].most or supply[0].typical, least, top, text)
        elif name == "nWDO":
            text = "supply VCC drive %s%s %s" % (si(ron, "ohm"), carried(p, part, name), text)
        elif name in ("WDI", "nEN"):
            del part.limits[len(part.limits) - text.count("absolute") - text.count("over-supply"):]
            text = input_words(p, part, name, "VCC", (number(least), number(top)), {"nEN": "down"})
        part.pin(name, kind, pads, text)
    part.needs += ["need decoupling VCC 100nF within 4mm", "need pull-up nWDO 10k"]
    part.estimate("The capacitor of 100 nF beside it is an estimate.")
    part.extra += ['stimulus timeout %s "how long this piece waits for an edge at WDI"' % waits, 'stimulus active %s "how long nWDO of this piece stays low"' % stays]
    part.model += ["switch low nWDO GND ron %s roff 1Gohm closed 0" % si(ron, "ohm"), "load self VCC GND amps %s volts_min 1V" % si(takes, "A")]
    part.behavior = ['behavior "model/watchdog/watchdog.c" { symbol watchdog_model; supply VCC on %s off %s }' % (si(begins, "V"), si(0.95 * begins, "V"))]
    part.notes.append("The timer runs from %s at VCC on, also before a program has begun: that has to start within the shortest timeout." % words(si(begins, "V")))
    part.notes.append("While nWDO is low no edge at WDI counts, and afterwards it waits anew. Edges count both ways.")
    part.estimate("That the timer stops a twentieth below the supply at which it starts is an estimate.")
    part.rate_as_read("watts", "junction", "ambient", "theta-ja", "esd-hbm")
    derived_watts(part)
    part.draw([one[0] for one in part.table])
    volts = nominal((number(least), number(top)))
    part.bench = bench
    part.told = dict(vdd="VCC", grounds=["GND"], out="nWDO", button=None, sense=None, open=True, most=None, bears=p.limit("absolute", "nWDO")[1], timeout=timeout, active=active, volts=volts,
                     takes=takes, supply=supply[0], ron=ron, absolute=p.limit("absolute", "VCC")[1])
    return part


def bench(names):
    """Fed in time it is still; left alone it is low, whatever comes meanwhile, and again; switched off it is still."""
    device, harness, steps, last = [], [], [], 0.0
    ms = lambda seconds: plain(seconds * 1e3, 9)
    for g, (name, group) in enumerate(names):
        for i, part in enumerate(group[:3]):
            t, n = part.told, "%d%d" % (g + 1, i + 1)
            wait, hold, volts = t["timeout"], t["active"], t["volts"]
            device += ["net V%s %s" % (n, si(volts, "V")), "net R%s" % n, "net D%s" % n, "net E%s" % n, "u%s: %s" % (n, call(name, group, part)), "u%s.VCC -- V%s" % (n, n), "u%s.GND -- GND" % n,
                       "u%s.WDI -- D%s" % (n, n), "u%s.nEN -- E%s" % (n, n), "u%s.nWDO -- R%s" % (n, n), "V%s -- up%s: Res(10k) -- R%s" % (n, n, n)]
            for one, net in (("s", "V"), ("d", "D"), ("e", "E")):
                harness += ["%s%s: BenchSupply" % (one, n), "%s%s.P -- %s%s" % (one, n, net, n), "%s%s.N -- GND" % (one, n)]
            high = "expect volts R%s %s..%s from %%sms to %%sms" % (n, si(0.98 * volts, "V", 4), si(1.01 * volts, "V", 4))
            low = "expect volts R%s 0V..%s from %%sms to %%sms" % (n, si(1.1 * volts * t["ron"] / 1e4 + 0.005, "V", 3))
            slack = 0.01 * min(wait, hold)
            steps += ["set s%s.volts %s" % (n, si(volts, "V")), "set d%s.volts 0V" % n, "set e%s.volts 0V" % n]
            # Up and down again, each a little before it has waited too long.
            for at, level in ((0.9 * wait, volts), (1.8 * wait, 0.0)):
                steps.append("at %sms set d%s.volts %s" % (ms(at), n, si(level, "V")))
            first = 2.8 * wait
            again = first + hold + wait
            steps += [high % (ms(slack), ms(first - slack)), "at %sms set d%s.volts %s" % (ms(first + 0.5 * hold), n, si(volts, "V")), low % (ms(first + slack), ms(first + hold - slack)),
                      high % (ms(first + hold + slack), ms(again - slack)), low % (ms(again + slack), ms(again + 0.4 * hold)),
                      "at %sms set e%s.volts %s" % (ms(again + 0.5 * hold), n, si(volts, "V"))]
            on = again + 0.5 * hold + 1.5 * wait
            steps += [high % (ms(again + 0.6 * hold), ms(on)), "at %sms set e%s.volts 0V" % (ms(on), n), high % (ms(on), ms(on + wait - slack)), low % (ms(on + wait + slack), ms(on + wait + hold - slack))]
            if t["supply"].typical:
                steps.append("expect current s%s %s..%s from %sms to %sms" % (n, si(0.9 * t["takes"], "A", 4), si(1.1 * t["takes"] + 1e-6, "A", 4), ms(slack), ms(first - slack)))
            last = max(last, on + wait + hold)
    text = "// Fed in time it is still. Left alone nWDO is low for its time, an edge meanwhile does not count, and it bites again. With nEN high it is still.\n"
    text += "use passive\nuse world/bench-supply\nuse %s\n\ndevice Test {\n    net GND ground\n" % names[0][1][0].path
    text += "".join("    %s\n" % line for line in device) + "    harness {\n" + "".join("        %s\n" % line for line in harness)
    text += "    }\n    board { test-points none }\n}\n\nscenario bites for %sms {\n" % ms(last) + "".join("    %s\n" % line for line in steps) + "}\n"
    files = {"main.nhl": text}
    if names[0][1][0].told["absolute"]:
        files["wrong/too-high.nhl"] = too_high(*names[0]).replace("    harness {", "    u.WDI -- GND\n    harness {", 1)
    return files
