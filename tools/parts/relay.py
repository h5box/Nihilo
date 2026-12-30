"""Relays with one coil and one or two poles, on model/relay."""

from case import case_name, mm
from package import Part, call, stacked, words
from sheet import Missing, Product, number, plain, si, split

GROUP = "relay"
TITLE = "Relay"
# s, coil inductance over its resistance: no document has either. The packages written by hand have 3 to 5 ms.
LASTS = 3e-3
METAL = 0.005  # ohm, terminals and springs, without the spot where the contact touches


def coil_volts(p, item, end, nominal):
    """In volts, also of a number that is a share of the nominal voltage."""
    line = (p.lines(item) or [None])[0]
    text = line and (getattr(line, end) or line.typical)
    if not text:
        raise Missing(item)
    return number(text) * (nominal if split(text)[1] == "%" else 1)


def poles(names, form):
    """[(COM, NO, NC or None)]"""
    many = int(form[0])
    out = []
    for i in range(many):
        tail = str(i + 1) if many > 1 else ""
        out.append(("COM" + tail, "NO" + tail, "NC" + tail if form[1] == "c" else None))
    wanted = {"COIL1", "COIL2"} | {name for pole in out for name in pole if name}
    if set(names) != wanted:
        raise Missing("a model for these names of pins: it has %s" % ", ".join(sorted(wanted)))
    return out


def build(sheet, row):
    p = Product(sheet, row)
    form = p.text("contact_form")
    # `NC1` is a contact here, and not the first pad without one.
    pins = [("EMPTY" + pads[0] if kind == "no-connect" else name, kind, pads) for name, kind, pads in p.pins()]
    if form not in ("1a", "1c", "2a", "2c"):
        raise Missing("a model for the contacts `%s`: it knows 1a, 1c, 2a and 2c" % form)
    if p.text("latching") != "no":
        raise Missing("a model for a relay that stays: it knows one that lets go without current")
    sides = poles([name for name, kind, _ in pins if kind != "no-connect"], form)
    nominal, ohms = p.need("coil_voltage"), p.need("coil_ohms")
    pull, drop, top = coil_volts(p, "pull_in", "most", nominal), coil_volts(p, "drop_out", "least", nominal), coil_volts(p, "coil_most", "most", nominal)
    if not drop < pull <= nominal <= top:
        raise Missing("pull_in, drop_out and coil_most on both sides of coil_voltage")
    direct = next((line for line in p.lines("switch_dc") if (line.typical or line.most) and line.condition.get("v", "-") != "-"), None)
    if not direct:
        raise Missing("switch_dc with its v")
    amps, volts = number(direct.typical or direct.most), number(direct.condition["v"])
    closed = p.need("contact_ohms", ("most", "typical"))
    part = Part(p, "switch", "%s, relay, coil %s %s, %s, %s at %s DC, %s" % (
        p.number, words(si(nominal, "V")), words(si(ohms, "ohm")), {"1a": "one contact that closes", "1c": "one contact that changes over", "2a": "two contacts that close", "2c": "two contacts that change over"}[form], words(si(amps, "A")), words(si(volts, "V")), case_name(p)))
    part.uses = ["model/relay"]
    part.color = "#3a3f45"
    part.params = [("coil_volts", "voltage"), ("pull_in", "voltage"), ("drop_out", "voltage"), ("releases", "voltage"), ("coil_most", "voltage"), ("operate", "time"), ("release", "time"),
                   ("closed_ohms", "resistance"), ("metal_ohms", "resistance"), ("breaks", "current"), ("breaks_volts", "voltage")]
    part.always = [name for name, _ in part.params]
    metal = min(METAL, closed / 2)
    for name, value, unit in (("coil_volts", nominal, "V"), ("pull_in", pull, "V"), ("drop_out", drop, "V"), ("releases", drop, "V"), ("coil_most", top, "V"), ("operate", p.need("operate_time", ("most", "typical")), "s"),
                              ("release", p.need("release_time", ("most", "typical")), "s"), ("closed_ohms", closed, "ohm"), ("metal_ohms", metal, "ohm"), ("breaks", amps, "A"), ("breaks_volts", volts, "V")):
        part.atom(name, si(value, unit, 4))
    part.extra.append('param contacts text "%s"' % "; ".join("%s %s: COIL1 COIL2" % side[:2] for side in sides))
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    part.model.append("inductor coil COIL1 COIL2 henries %s dcr %s" % (part.atom("henries", si(ohms * LASTS, "H")), part.atom("coil_ohms", si(ohms, "ohm", 4))))
    for i, (com, no, nc) in enumerate(sides):
        tail = "2" if i else ""
        for name, pin, start in (("no", no, ""), ("nc", nc, " closed 1")):
            if pin:
                part.model.append("switch %s%s %s %s ron %s roff 1Gohm%s arc %s" % (name, tail, com, pin, part.atom("ron", si(closed, "ohm")), start, part.atom("arc", si(volts, "V"))))
    part.behavior = ['behavior "model/relay/relay.c" { symbol relay_model }']
    part.estimate("The document has no inductance of the coil: %s of current that goes on, times its resistance, are an estimate." % words(si(LASTS, "s")))
    part.estimate("That of the resistance of a closed contact at most %s belong to terminals and springs is an estimate. The rest gets less with the current, as the spot grows on which it touches." % words(si(METAL, "ohm")))
    part.notes.append("It is the worst relay of its kind: slow, hard to start and hard to stop, with the most that its contact may have. Left out: that it bounces, that a contact welds, and that a warm coil has more resistance and needs more voltage.")
    part.notes.append("What its contacts switch is direct current with a resistive load; for alternating current the document allows other numbers, which nothing here checks, nor that some contacts want a least current, or film stays on them.")
    _, carries, page = p.limit("amps")
    part.rate("amps", carries or si(amps, "A"), page if carries else None)
    part.rate_as_read("ambient")
    if p.size("leads_down"):
        part.leads = p.size("leads_down")
    part.draw([line[0] for line in part.table])
    pads = [(float(row["x"]), float(row["y"])) for row in p.of("lands") if row["pad"].lower() != "hole"]
    if pads:
        wide, deep = (max(q[i] for q in pads) - min(q[i] for q in pads) for i in (0, 1))
        across, along, height = part.body
        if (wide > deep) != (across > along):
            part.body = (along, across, height)
        # From pad 1 to the middle of the case; the pads were moved so that theirs is the middle.
        off = [p.value("case_x"), p.value("case_y")]
        if None not in off:
            one = next((float(row["x"]), float(row["y"])) for row in p.of("lands") if row["pad"] == "1")
            middle = [(max(q[i] for q in pads) + min(q[i] for q in pads)) / 2 for i in (0, 1)]
            # Pins below a case lie within it. Those bent outwards may stand beside it, but not the middle of all.
            within = pads if p.of("lands")[0]["drill"] != "-" else [middle]
            if any(abs(q[i] - one[i] - off[i]) > part.body[i] / 2 + 0.5 for q in within for i in (0, 1)):
                raise Missing("case_x and case_y along the axes of lands.csv: the case would stand beside its pads")
            part.at = " at %s %s 0mm" % tuple(mm(one[i] + off[i] - middle[i]) for i in (0, 1))
        else:
            part.estimate("Where its case lies over its pads is taken for the middle, an estimate: the drawing may have it some millimetres to one side.")
    part.land_notes.append("No opening: its contacts are in a case of their own.")
    part.told = dict(sides=sides, nominal=nominal, pull=pull, drop=drop, top=top, amps=amps, operate=number(part.atoms["operate"]), release=number(part.atoms["release"]))
    return part


def frame(names, part, made, device, harness, title, coil):
    """One relay whose coil has a supply of `coil` volts at the most."""
    nets, lines, supplies, sets = stacked(coil)
    return "use passive\nuse world/bench-supply\nuse world/bench-load\nuse %s\n\ndevice %s {\n    net GND ground\n%s    k: %s\n    k.COIL1 -- %s\n    k.COIL2 -- GND\n" % (part.path, title, lines, made, nets[-1]) + "".join(
        "    %s\n" % line for line in device) + "    harness {\n" + supplies + "".join("        %s\n" % line for line in harness) + "    }\n    board { test-points none }\n}\n", nets, sets


def at_coil(nets, volts):
    return ["set s%d.volts %s" % (i + 1, si(volts / len(nets), "V", 5)) for i in range(len(nets))]


def bench(names):
    """It closes in time at the voltage that surely does it, stays while there is more than what surely lets it go, and goes."""
    part = names[0][1][0]
    t, made = part.told, call(names[0][0], names[0][1], part)
    device, harness = [], ["t: BenchSupply", "t.P -- V12", "t.N -- GND"]
    device.append("net V12 12V")
    for i, (com, no, nc) in enumerate(t["sides"]):
        device += ["k.%s -- V12" % com, "k.%s -- a%d: Res(10k) -- GND" % (no, i)] + (["k.%s -- b%d: Res(10k) -- GND" % (nc, i)] if nc else [])
    text, nets, _ = frame(names, part, made, device, harness, "Test", t["pull"] * 1.01)
    on, off = 20.0, 20.0 + 1e3 * t["operate"] + 30
    steps = ["set t.volts 12V"] + at_coil(nets, 0) + ["at 20ms " + one for one in at_coil(nets, 1.01 * t["pull"])]
    steps += ["at %sms %s" % (plain(off), one) for one in at_coil(nets, 1.05 * t["drop"])] + ["at %sms %s" % (plain(off + 20), one) for one in at_coil(nets, 0.95 * t["drop"])]
    # The coil is looked at every quarter of a millisecond.
    closed, gone = on + 1e3 * t["operate"] + 1, off + 20 + 1e3 * t["release"] + 1
    for com, no, nc in t["sides"]:
        steps += ["expect volts k.%s ..10mV to 20ms" % no, "expect volts k.%s 11.9V.. from %sms to %sms" % (no, plain(closed), plain(off + 20)), "expect volts k.%s ..10mV from %sms" % (no, plain(gone))]
        if nc:
            steps += ["expect volts k.%s 11.9V.. from 1ms to 20ms" % nc, "expect volts k.%s ..10mV from %sms to %sms" % (nc, plain(closed), plain(off + 20)), "expect volts k.%s 11.9V.. from %sms" % (nc, plain(gone))]
    text = "// The voltages and the times of the table: at the first of them it has closed, just above the second it still holds, below it is gone.\n" + text
    text += "\nscenario moves for %sms {\n" % plain(gone + 10) + "".join("    %s\n" % line for line in steps) + "}\n"
    com, no, _ = t["sides"][0]
    much, nets, sets = frame(names, part, made, ["net V12 12V", "net OUT 12V", "k.%s -- V12" % com, "k.%s -- OUT" % no], ["t: BenchSupply", "t.P -- V12", "t.N -- GND", "l: BenchLoad", "l.P -- OUT", "l.N -- GND"], "Wrong", t["nominal"])
    much = "// S002\n// The contact carries a tenth more than it may.\n" + much + "\nscenario carries for 2s {\n%s    set t.volts 12V\n    at 100ms set l.amps %s\n}\n" % (sets, si(1.1 * t["amps"], "A", 4))
    high, nets, sets = frame(names, part, made, ["net V12 12V", "k.%s -- V12" % com, "k.%s -- a: Res(10k) -- GND" % no], ["t: BenchSupply", "t.P -- V12", "t.N -- GND"], "Wrong", 1.1 * t["top"])
    high = "// S002\n// A tenth more at the coil than it bears.\n" + high + "\nscenario heats for 100ms {\n%s    set t.volts 12V\n}\n" % sets
    return {"main.nhl": text, "wrong/too-much-current.nhl": much, "wrong/too-much-at-the-coil.nhl": high}
