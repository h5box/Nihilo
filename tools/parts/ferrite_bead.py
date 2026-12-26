"""Ferrite beads: what they are bought for stands in the catalog, and what they do to direct current in the model."""

from case import case_name
from inductor import bench  # noqa: F401
from package import Part, words
from sheet import Missing, Product, number, si

GROUP = "inductor"
TITLE = "Ferrite bead"


def build(sheet, row):
    p = Product(sheet, row)
    pins = p.pins()
    ends = [name for name, kind, _ in pins if kind != "no-connect"]
    if len(ends) != 2:
        raise Missing("a model for a bead with %d ends" % len(ends))
    impedance, amps = p.need("impedance"), p.limit("amps")[1]
    ohms = (p.lines("resistance") or [None])[0]
    if not ohms:
        raise Missing("resistance")
    if not amps:
        raise Missing("limits amps")
    part = Part(p, "inductor", "%s, %s at 100 MHz, %s, %s" % (p.number, words(si(impedance, "ohm")), words(amps), case_name(p)))
    part.uses = ["passive"]
    part.params = [("impedance", "resistance"), ("amps", "current at-least 1mA")]
    part.color = "#404048"
    part.atom("impedance", si(impedance, "ohm"))
    for name, kind, pads in pins:
        part.pin(name, kind, pads)
    part.through = " ".join(ends)
    worst = ohms.most or ohms.typical or ohms.least
    part.model.append("resistor r %s %s ohms %s" % (*ends, part.atom("ohms", worst)))
    part.notes.append("Only what it does to direct current is here, its %s resistance: neither what it holds back nor how it rings with the capacitor behind it." % ("largest" if ohms.most else "typical"))
    part.rate_as_read("amps", "ambient")
    hot = (p.lines("amps_hot") or [None])[0]
    if hot and hot.condition.get("ta", "-") != "-":
        part.notes.append("At %s it bears only %s." % (words(hot.condition["ta"]), words(hot.typical or hot.most)))
    part.draw([line[0] for line in part.table])
    part.told = dict(ends=ends, ohms=ohms, worst=number(worst), amps=number(amps), henries=None)
    return part
