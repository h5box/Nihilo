"""Compares board files with those KiCad plots from the same layout.

    plots.py <our files> <KiCad's files> <name> <width> <height> <step in mm>

Prints for every layer by how much the pictures differ, and what only one of the two says
about a pad or a via; for the drill files the holes that only one of them has."""
from raster import *

ours, theirs, name = sys.argv[1:4]
width, height, step = map(float, sys.argv[4:])
LAYERS = {"GTL": "F_Cu.gtl", "GBL": "B_Cu.gbl", "GTS": "F_Mask.gts", "GBS": "B_Mask.gbs", "GTP": "F_Paste.gtp", "GBP": "B_Paste.gbp",
          "GTO": "F_Silkscreen.gto", "GBO": "B_Silkscreen.gbo", "GKO": "Edge_Cuts.gm1"}


def flashes(image):
    """Function, pin, net and place of everything that is flashed; KiCad cuts off the
    fifth digit behind the point where we round, so places are compared to 1 um."""
    plain = lambda field: re.sub(r"\\u([0-9A-F]{4})", lambda m: chr(int(m[1], 16)), field)
    said = lambda o: [dict(o.aperture.attrs).get(".AperFunction", ("-",)), *(o.attrs.get(k, ("-",)) for k in (".P", ".N"))]
    return [([[plain(f) for f in fields] for fields in said(o)], (o.x, o.y)) for o in image.objects if hasattr(o, "aperture") and hasattr(o, "x")]


def holes(path):
    """Ends and diameter of every hole and slot in um."""
    ends = lambda o: [(o.x, o.y)] * 2 if hasattr(o, "x") else sorted([(o.x1, o.y1), (o.x2, o.y2)])
    image, _ = strict(ExcellonFile.from_string, contents(path))
    return [[round(1e3 * v) for v in (*a, *b, o.tool.diameter)] for o in image.objects for a, b in [ends(o)]]


def unmatched(these, those, same):
    """What of `these` has no partner in `those`."""
    left, out = list(those), []
    for a in these:
        partner = next((b for b in left if same(a, b)), None)
        out.append(a) if partner is None else left.remove(partner)
    return out


report = {}
for ending, layer in LAYERS.items():
    own, _ = read(f"{ours}/{name}.{ending}")
    other, _ = strict(GerberFile.open, f"{theirs}/{name}-{layer}")
    report[ending] = {"pixels": draw(own, (width, height), step).difference(draw(other, (width, height), step))}
    if ending in ("GTL", "GBL"):
        same = lambda a, b: a[0] == b[0] and math.dist(a[1], b[1]) < 1e-3
        a, b = flashes(own), flashes(other)
        report[ending] |= {"flashes": len(a), "only ours": unmatched(a, b, same), "only theirs": unmatched(b, a, same)}
for kind in ("PTH", "NPTH"):
    same = lambda a, b: all(abs(x - y) <= 1 for x, y in zip(a, b))
    a, b = holes(f"{ours}/{name}-{kind}.drl"), holes(f"{theirs}/{name}-{kind}.drl")
    report[kind] = {"holes": len(a), "only ours": unmatched(a, b, same), "only theirs": unmatched(b, a, same)}
print(json.dumps(report))
