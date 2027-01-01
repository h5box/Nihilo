"""Connectors: contacts without a circuit, their pads, and the way in for what is plugged."""

import math

from case import case_name, mm, turned
from package import Part, words
from sheet import Missing, Product, number, plain, split

GROUP = "connector"
TITLE = "Connector"
COLOR = "#e8e4d4"
# What a hand and a plug need around the opening, estimates.
WIDER, HIGHER = 1.1, 1.2


def copper(awg):
    """mm2 of a wire by its American gauge."""
    return 0.012668 * 92 ** ((36 - awg) / 19.5)


def build(sheet, row):
    p = Product(sheet, row)
    amps, amps_page = p.limit("amps")[1:]
    if not p.of("lands"):
        raise Missing("lands.csv")
    pins = p.pins()
    # The legs of a shell need not lie around the middle of its contacts.
    contacts = [pad for name, kind, pads in pins if kind != "no-connect" and name != "SHELL" for pad in pads]
    side = p.text("facing") == "side"
    if p.text("facing") is None or p.text("mount") is None:
        raise Missing("facing, mount")
    count = int(p.need("contacts"))
    pitch = p.size("pitch")
    part = Part(p, "connector", "%s, %d contacts%s, %s, %s" % (
        p.number, count, ", %s" % words(mm(pitch)) if pitch else "", "from the side" if side else "from above", words(amps) if amps else "current not told"))
    if not amps:
        part.notes.append("Its document names no current, so none is checked: ask the maker before it carries more than a signal.")
    part.color = COLOR
    mates = p.text("mates")
    if mates:
        crimp = p.text("crimp")
        part.notes.append("Takes %s%s." % (mates, " with contacts " + crimp if crimp else ""))
        part.extra.append('plug "%s"' % mates)
    for name, kind, pads in pins:
        part.pin(name, kind, pads, "max " + amps if amps and kind == "passive" and name != "SHELL" else "")
        if amps and kind == "passive" and name != "SHELL":
            part.limits.append(("max", name, "", amps, amps_page))
    part.rate_as_read("amps", "volts", "ambient")
    wire = p.lines("wire")
    if wire and wire[0].least and wire[0].most:
        low, high = number(wire[0].least), number(wire[0].most)
        if split(wire[0].least)[1] == "AWG":
            low, high = copper(high), copper(low)
        part.ratings["wires"] = "%smm2..%smm2" % (plain(low, 2), plain(high, 2))
    part.draw(contacts)
    through = any("tht" in line for line in part.lands)
    if through:
        part.leads = p.size("leads_down")
        if part.leads is None:
            part.leads = 3.0
            part.estimate("How far its leads reach down is an estimate, 3 mm.")
    if p.text("first") is None and count > 1 and int(p.value("rows") or 1) == 1:
        part.notes.append("The document marks no contact 1: look at the part beside the drawing before you wire it.")
    # In the drawing "along" runs beside the row, which here lies along x unless the land pattern is drawn upright and nothing turned it.
    across, along, height = part.body
    places = [pad for pad in turned(p, contacts) if pad[0] in contacts]
    upright = len({round(pad[2], 3) for pad in places}) > len({round(pad[1], 3) for pad in places})
    if int(p.value("rows") or 1) == 1 and len(places) > 1:
        upright = upright or abs(places[1][2] - places[0][2]) > abs(places[1][1] - places[0][1])
    if upright and side:
        raise Missing("first: its row stands upright in the drawing, and its opening has to look down")
    across, along = (along, across) if upright else (across, along)
    part.body = (along, across, height)
    edge = p.value("edge")
    if side:
        if edge is None:
            low = min(y - (h or 0) / 2 for _, _, y, _, h, _ in turned(p, contacts))
            edge = max(-low, across / 2) + 0.5
            part.estimate("The document draws no edge of the board: half a millimetre before the pads is an estimate.")
        part.lands.append("edge bottom %s" % mm(edge))
        part.at = " at 0mm %s 0mm" % mm(across / 2 - edge)
        part.top = ["opening plug %s x %s at 0mm %s %s" % (mm(along + WIDER), mm(height + HIGHER), mm(-edge), mm(height / 2))]
    elif p.value("mated_height"):
        part.top = ["// No opening: it joins two boards."]
    else:
        part.top = ["opening window %s x %s at 0mm 0mm %s" % (mm(along + 1), mm(across + 1.25), mm(height))]
        part.estimate("Where its body lies over its contacts is taken for the middle, an estimate.")
    part.told = dict(contacts=[(name, kind) for name, kind, _ in pins if kind != "no-connect"], amps=number(amps or "100mA"), side=side)
    return part


def bench(names):
    device, places = [], []
    amps = min(part.told["amps"] for _, group in names for part in group)
    for g, (name, group) in enumerate(names):
        # Alone it would have nothing on the board to lead to.
        for i, part in enumerate(group[:1] * (2 if len(names) == 1 else 1)):
            j = "j%d%d" % (g + 1, i + 1)
            device.append("%s: %s" % (j, '%s(mpn: "%s")' % (name, part.product.number) if len(group) > 1 else name))
            grounds = [n for n, kind in part.told["contacts"] if kind == "ground"]
            rest = [n for n, kind in part.told["contacts"] if kind != "ground"]
            for k, contact in enumerate(rest):
                device.append("%s.%s -- %s" % (j, contact, "V1" if k % 2 == 0 else "GND"))
            device += ["%s.%s -- GND" % (j, contact) for contact in grounds]
            if part.told["side"]:
                places.append("place %s edge bottom" % j)
    largest = max(max(part.body[:2]) for _, group in names for part in group)
    if largest > 50:
        side = mm(10 * math.ceil(2 * largest / 10 + 1))
        places.insert(0, "size %s x %s" % (side, side))
    text = """// The current of one contact flows on the nets of all. Nothing measures what goes through a contact, so more of it would pass.
use passive
use world/bench-supply
use world/bench-load
use %s

device Test {
    net V1 4V
    net GND ground
%s    harness {
        main: BenchSupply
        main.P -- V1
        main.N -- GND
        load: BenchLoad
        load.P -- V1
        load.N -- GND
    }
    board { %stest-points none }
}

scenario loaded for 20ms {
    set main.volts 4V
    at 5ms set load.amps %sA
    expect volts V1 %sV..4.05V from 10ms
}
""" % (names[0][1][0].path, "".join("    %s\n" % line for line in device), "".join(place + "; " for place in places), plain(amps), plain(4 - 0.06 * amps))
    return {"main.nhl": text}
