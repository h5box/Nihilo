"""Metal-oxide varistors for direct voltage: clamps both ways that get softer the more flows."""

import math
from case import case_name
from clamp import GROUP, WARM, bench_tvs as bench, capacitance
from package import Part, words
from sheet import Missing, Product, number, plain, si

TITLE = "Varistor"
__all__ = ["GROUP", "TITLE", "bench", "build"]
START, STEEP = 1e-12, 1.0  # of the junction that conducts forwards in each branch; its 0.5 V to 0.9 V are taken off again


def ahead(amps):
    return STEEP * WARM * math.log(amps / START)


def branches(points):
    """[(volts at which it begins, ohms)]: what flows in all of them together goes through each of the points (V, A)."""
    out = []
    for (v0, _), (v1, amps) in zip(points, points[1:]):
        rest = amps - sum((v1 - begins) / ohms for begins, ohms in out)
        if rest <= 0:
            # Those before it carry that already: the line of the document is no steeper there.
            continue
        out.append((v0, (v1 - v0) / rest))
    return out


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    if sorted(name for name, kind, _ in pins if kind != "no-connect") != ["A", "B"]:
        raise Missing("a model for these names of pins: it knows A and B")
    standoff, peak = p.limit("standoff"), p.limit("peak-amps")
    if not standoff[1] or not peak[1]:
        raise Missing("limits standoff and peak-amps")
    named = (p.lines("varistor") or [None])[0]
    if not named or named.condition.get("it", "1mA") == "-":
        raise Missing("varistor with its it")
    if ".." in (named.typical or ""):
        low, high = (number(end) for end in named.typical.split(".."))
    elif named.least and named.most:
        low, high = number(named.least), number(named.most)
    else:
        raise Missing("varistor, both ends")
    first = number(named.condition.get("it", "1mA"))
    clamp = next((line for line in p.lines("clamp") if line.condition.get("ipp", "-") != "-" and (line.most or line.typical)), None)
    if not clamp:
        raise Missing("clamp with its ipp")
    # What another number of the table clamps is typed as its typical value.
    at, top = number(clamp.condition["ipp"]), number((clamp.typical if "clamp" in p.differs else None) or clamp.most or clamp.typical)
    points = {first: high, at: top}
    if "clamp" not in p.differs:
        for line in p.lines("curve"):
            if (line.most or line.typical) and line.condition.get("i", "-") != "-" and number(line.condition["i"]) > at:
                points[number(line.condition["i"])] = number(line.most or line.typical)
    line = [(volts, amps) for amps, volts in sorted(points.items())]
    if any(b[0] <= a[0] for a, b in zip(line, line[1:])):
        raise Missing("clamp and curve that rise with the current")
    part = Part(p, "diode", "%s, varistor, %s stand-off, clamps %s at %s, %s" % (p.number, words(standoff[1]), words(si(at, "A")), words(si(top, "V")), case_name(p)))
    part.uses = []
    part.color = "#2a62a8"
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    part.through = "A B"
    cj = capacitance(p, part)
    many = branches(line)
    for i, (begins, ohms) in enumerate(many):
        amps = line[min(i + 1, len(line) - 1)][1]
        drop = ahead(amps)
        for tag, end in (("up", "A"), ("down", "B")):
            part.model.append("diode %s%d m%d %s is %sA n %s%s bv %s rbv %s" % (
                tag, i + 1, i + 1, end, plain(START), plain(STEEP), " cj " + part.atom("cj", si(2 * cj / len(many), "F")) if cj else "",
                part.atom("bv%d" % (i + 1), si(begins - drop, "V", 4)), part.atom("rbv%d" % (i + 1), si(ohms, "ohm"))))
    part.notes.append("It is the piece that clamps worst: the highest voltage of the table at %s, and then straight lines through %s." % (
        words(si(first, "A")), " and ".join("%s at %s" % (words(si(v, "V")), words(si(a, "A"))) for v, a in line[1:])))
    if line[-1][1] < 0.95 * number(peak[1]):
        part.notes.append("Beyond %s its document has no voltage for this number; the model goes on straight, which is more than a real one would let stand." % words(si(line[-1][1], "A")))
    left = ["what it leaks at its working voltage", "that it is worn a little by each surge"]
    energy = (p.lines("energy") or [None])[0]
    if energy and (energy.most or energy.typical):
        left.append("the energy of a single surge, %s at the most by its document" % words(energy.most or energy.typical))
    part.notes.append("Left out: %s." % "; ".join(left))
    part.rate_as_read("standoff", "peak-amps", "watts", "ambient")
    if p.size("leads_down"):
        part.leads = min(p.size("leads_down"), 3.5)
    part.draw([one[0] for one in part.table])
    part.told = dict(line="A", minus="B", both=True, begins=high, least=low, at=at, top=top, standoff=number(standoff[1]), rest=[], rail=None)
    return part
