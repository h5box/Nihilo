"""Reads a circuit back from board files alone, the way a factory checks that they show
what was meant.

    nets.py <directory of the files> <step in mm>

Copper is followed on a picture of each side, and through every plated hole. Prints the
pads by the piece of copper they lie on: [[[refdes, number, net as named], ..], ..]."""
from scipy import ndimage

from raster import *

folder, step = sys.argv[1], float(sys.argv[2])
kinds = {n.rsplit("-", 1)[-1] if n.endswith(".drl") else n.rsplit(".", 1)[-1]: read(os.path.join(folder, n))[0] for n in sorted(os.listdir(folder))}
corners = kinds["GKO"].bounding_box(MM)
size = [round(v, 3) for v in corners[1]]
unplated = draw(kinds["NPTH.drl"], size, step).on

pieces, first = {}, 1
layers = ["GTL", *sorted(k for k in kinds if k[0] == "G" and k[1:].isdigit()), "GBL"]
for side in layers:
    copper = draw(kinds[side], size, step).on & ~unplated
    label, count = ndimage.label(copper)
    pieces[side] = np.where(label > 0, label + first - 1, 0)
    first += count

joined = list(range(first))


def root(i):
    while joined[i] != i:
        i = joined[i]
    return i


pixel = lambda mm: int(round((mm + MARGIN) / step - 0.5))
for hole in kinds["PTH.drl"].objects:
    # What the plating touches: copper under the hole and one pixel around it.
    own = Grid(size, step)
    for p in hole.to_primitives(MM):
        for polygon in outlines(p):
            own.fill([polygon])
    (x0, y0), (x1, y1) = hole.bounding_box(MM)
    window = (slice(pixel(y0) - 3, pixel(y1) + 4), slice(pixel(x0) - 3, pixel(x1) + 4))
    touched = ndimage.binary_dilation(own.on[window], np.ones((3, 3)))
    found = {int(i) for side in layers for i in np.unique(pieces[side][window][touched])} - {0}
    for i in found:
        joined[root(i)] = root(min(found))

out = {}
for side in layers:
    for o in kinds[side].objects:
        pin = getattr(o, "attrs", {}) if hasattr(o, "x") else {}
        if ".P" in pin:
            piece = root(int(pieces[side][pixel(o.y), pixel(o.x)]))
            net = pin.get(".N") or ("",)
            pad = list(pin[".P"][:2]) + [net[0]]
            if pad not in out.setdefault(piece, []):
                out[piece].append(pad)
print(json.dumps(sorted(sorted(p) for p in out.values())))
