"""The pads and the body of a case. Pads come from the maker's land pattern; without one the language works them out by
IPC-7351 from the drawing of the case."""

import math
import re
from sheet import Missing, number, plain, standing

# IPC-7351 rounds, and the factory's drill comes out up to 0.08 mm too small: what a maker asks of a hole is its smallest size.
DRILL_ROOM = 0.1
# Copper around a hole on each side where the maker draws none, and what has to stay between two rings. Estimates.
RING, GAP = 0.35, 0.6
# How much wider than its wire a hole is that a part is put into by hand, mm. An estimate.
WIRE_ROOM = 0.25
# How far above the board a case with a tab stands on the wide part of its leads, and how far these reach below the board once they are cut, mm. Estimates.
STANDS, CUT = 4.0, 3.5
# The metal below a case: no opening for the paste is longer, mm, and together they cover this share, as in the makers' own stencils.
PASTE, COVER = 2.0, 0.67


def mm(value):
    return plain(round(value + 0.0, 4)) + "mm"


def square(size):
    """Whether one distance between two rows tells all: no pads on the other sides, or rows as far apart there."""
    return not size("span_along") or abs(size("span_along") - (size("span") or 0)) < 0.05


def rows(product, pads):
    """`dual`, `quad` or `sot` for a case with pads in equal rows, and `thermal` for one below it."""
    size, reach = product.size, product.reach
    below = "EP" in pads
    around = [pad for pad in pads if pad != "EP"]
    count = len(around)
    if [str(n + 1) for n in range(count)] != around:
        raise Missing("lands.csv: the pads %s do not stand in equal rows" % " ".join(pads))
    pitch = size("pitch") if count > 2 else 1.0
    if pitch is None:
        raise Missing("case pitch")
    tab = size("land_tab_width") or size("tab_width")
    length, width, wide = size("land_length"), size("land_width"), size("land_below_across") or size("land_centres")
    middle = size("land_centres")
    if middle is None and length and size("land_outer"):
        middle = size("land_outer") - length
    if middle is None and length and size("land_inner"):
        middle = size("land_inner") + length
    if length is None and size("land_outer") and size("land_inner"):
        length = (size("land_outer") - size("land_inner")) / 2
        middle = (size("land_outer") + size("land_inner")) / 2
    drawn = bool(length and width and middle and square(size))
    if drawn:
        lead = "span %s pad %s x %s rect" % (mm(middle), mm(length), mm(width))
    else:
        for item in ("span", "lead_length", "lead_width"):
            if reach(item) is None:
                raise Missing("case " + item + ", and there is no land pattern")
        # Terminals of a case without legs end with it.
        flat = abs(size("span") - (size("body_across") or 0)) < 0.15
        across = reach("span") + (" x " + reach("span_along") if size("span_along") else "")
        lead = "span %s %s %s x %s" % (across, "flat" if flat else "lead", reach("lead_length"), reach("lead_width"))
    if size("span_along"):
        if count % 4:
            raise Missing("lands.csv: %d pads on four sides" % count)
        out = ["quad %d pitch %s %s" % (count, mm(pitch), lead)]
    elif tab and not below:
        if size("tab_length") and size("lead_length") and abs(size("tab_length") - size("lead_length")) > 0.3:
            raise Missing("lands.csv: the tab is not as long as the leads")
        out = ["sot %d pitch %s %s tab %s" % (count, mm(pitch), lead, mm(tab) if drawn else reach("tab_width"))]
    elif count in (3, 5):
        out = ["sot %d pitch %s %s" % (count, mm(pitch), lead)]
    elif count % 2 == 0:
        out = ["dual %d pitch %s %s" % (count, mm(pitch), lead)]
    else:
        raise Missing("lands.csv: %d pads in rows" % count)
    if below:
        w, h = (size("land_below_" + way) or size("below_" + way) for way in ("across", "along"))
        if not (w and h):
            raise Missing("case below_across, below_along: the size of the pad below")
        vias = " vias" if w > 1.6 and h > 1.6 else " vias 1 x 1" if min(w, h) > 0.7 else ""
        out.append("thermal EP %s x %s%s" % (mm(w), mm(h), vias))
    return out, drawn


def narrowest(product, pads):
    """The smallest gap between two pads, mm, as far as the sizes of the land pattern or of the case tell it."""
    size, gaps = product.size, [9.0]
    length, width, middle = size("land_length"), size("land_width"), size("land_centres")
    wide, long = (size("land_below_" + way) or size("below_" + way) for way in ("across", "along"))
    if product.of("lands"):
        drawn = [[float(row[c]) for c in ("x", "y", "width", "height")] for row in product.of("lands") if row["drill"] == "-" and row["width"] not in ("-", "?") and row["pad"].lower() != "hole"]
        for i, (x, y, w, h) in enumerate(drawn):
            for x2, y2, w2, h2 in drawn[:i]:
                aside, above = abs(x - x2) - (w + w2) / 2, abs(y - y2) - (h + h2) / 2
                gap = math.hypot(max(aside, 0), max(above, 0))
                # Two that touch are one piece of copper.
                gaps += [gap] if gap > 1e-6 else []
        return round(min(gaps), 4)
    if not (length and width and square(size)):
        if size("pitch") and product.reach("lead_width") and not length and not width and len(pads) > 3:
            # As crates/nihilo-lang/src/lands.rs makes them, in steps of 0.05 mm.
            least, most = (number(end) for end in (product.reach("lead_width").split("..") * 2)[:2])
            side = -0.04 if "EP" in pads and wide else 0.03 if size("pitch") > 0.5 else -0.02
            drawn = least + 2 * side + math.sqrt((most - least) ** 2 + 0.1 ** 2 + 0.05 ** 2)
            gaps.append(size("pitch") - 0.05 * math.floor(drawn / 0.05 + 0.5))
        # Leads that end with the case get no copper behind their heel.
        if "EP" in pads and wide and size("span") and size("lead_length"):
            gaps.append((size("span", ("typical", "middle")) - wide) / 2 - size("lead_length", ("most",)))
        return round(min(gaps), 4)
    if size("pitch"):
        # Three pads: two on one side, with the third between them on the other.
        gaps.append(size("pitch") * (2 if len(pads) == 3 else 1) - width)
    if middle is None and size("land_outer"):
        middle = size("land_outer") - length
    if "EP" in pads and middle:
        gaps.append((middle - length - wide) / 2)
        if size("span_along") and size("pitch"):
            gaps.append((middle - length - long) / 2)
    return round(min(gaps), 4)


def turned(product, contacts):
    """The pads of lands.csv, moved: the first row at y 0 and the contacts around x 0. A lying part has its opening down."""
    pads = []
    for row in product.of("lands"):
        x, y, w, h, drill = (product.told(row[c], "lands " + row["pad"]) for c in ("x", "y", "width", "height", "drill"))
        hole = [float(d) for d in drill.split("x")] if drill else []
        # The forms spell it either way.
        pads.append(["hole" if row["pad"].lower() == "hole" else row["pad"], float(x), float(y), float(w) if w else None, float(h) if h else None, hole])
    # Of a contact with several lands the first says where it is; all of them count for the middle.
    row = [next(pad for pad in pads if pad[0] == c) for c in contacts if any(pad[0] == c for pad in pads)]
    first = product.text("first")
    if len(row) > 1 and first in ("left", "right"):
        along = (row[1][1] - row[0][1], row[1][2] - row[0][2])
        # So often by a quarter, counter-clockwise, until contact 1 lies where the form says.
        turns = [(1, 0), (0, -1), (-1, 0), (0, 1)].index(tuple((v > 1e-6) - (v < -1e-6) for v in along)) if 0 in along else 0
        for _ in range((turns + (2 if first == "right" else 0)) % 4):
            for pad in pads:
                pad[1:5] = [-pad[2], pad[1], pad[4], pad[3]]
                pad[5] = pad[5][::-1]
    row = [pad for pad in pads if pad[0] in contacts]
    if row:
        dx = (min(p[1] for p in row) + max(p[1] for p in row)) / 2
        dy = row[0][2] if product.text("facing") == "side" else (min(p[2] for p in row) + max(p[2] for p in row)) / 2
        if "EP" in contacts:
            # A case without legs lies in the middle of its copper, whose rows need not be alike.
            dx = (min(p[1] - (p[3] or 0) / 2 for p in row) + max(p[1] + (p[3] or 0) / 2 for p in row)) / 2
        for pad in pads:
            pad[1], pad[2] = pad[1] - dx, pad[2] - dy
    return pads


def windows(x, y, w, h):
    """The openings for the paste on the metal below a case: under one that is open all over the part swims."""
    across, along = (max(1, math.ceil(side / PASTE)) for side in (w, h))
    one, other = (math.sqrt(COVER) * side for side in (w / across, h / along))
    return [(x + w * ((i + 0.5) / across - 0.5), y + h * (0.5 - (j + 0.5) / along), one, other) for i in range(across) for j in range(along)]


def lines(pads, metal="EP"):
    """`metal`: the pad below the case, or below its tab."""
    out, guessed = [], False
    holes = [p for p in pads if p[5] and p[0] != "hole"]
    steps = [max(abs(a[1] - b[1]), abs(a[2] - b[2])) for a in holes for b in holes if a is not b]
    for num, x, y, w, h, drill in pads:
        at = "at %s %s" % (mm(x), mm(y))
        size = " x ".join(mm(d + (DRILL_ROOM if num != "hole" else 0)) for d in drill)
        if num == "hole":
            out.append("hole %s %s" % (size, at))
        elif drill:
            if w is None:
                guessed = True
                room = min(steps) - GAP if steps else 99
                w, h = (min(d + 2 * RING, max(room, d + 0.3)) for d in (drill[0], drill[-1]))
            shape = "rect" if num == "1" else "oval"
            out.append("pad %s tht %s %s x %s %s drill %s" % (num, shape, mm(w), mm(h), at, size))
        else:
            if w is None:
                raise Missing("lands " + num + ": its size")
            below = num == metal and min(w, h) > PASTE
            out.append("pad %s rect %s x %s %s%s" % (num, mm(w), mm(h), at, " no-paste" if below else ""))
            out += ["pad %s rect %s x %s at %s %s" % (num, *(mm(v) for v in (one[2], one[3], one[0], one[1]))) for one in (windows(x, y, w, h) if below else [])]
    return out, guessed


def backed(product, pads):
    """The land of a tab that leaves the case behind it, where lands.csv draws the leads all on the other side."""
    if not (product.of("lands") and product.size("tab_length")):
        return None
    lands = turned(product, pads)
    tab = max(lands, key=lambda pad: (pad[3] or 0) * (pad[4] or 0))
    # Two lands that hold a connector are none.
    return tab if all(pad[1] * tab[1] < 0 for pad in lands if pad is not tab) else None


def behind(product, pads):
    """Where along x the middle of a case with a tab lies: it ends with the copper of the tab, not with that of the leads."""
    tab = backed(product, pads)
    if not tab:
        return None
    x, w, across = tab[1], tab[3], body(product)[0]
    # Of a tab that is the pad below the case what sticks out is told apart.
    out = product.size("tab_length") if tab[0] == "EP" else 0
    return round(math.copysign(abs(x) + w / 2 - out - across / 2, x), 3)


def wired(product):
    """Whether it stands on two wires, for which the document draws no lands; they lie along x."""
    return bool(product.size("leads_down") and product.size("pitch") and product.size("pads") == 2 and not product.of("lands") and not product.size("land_length"))


def body(product):
    """Width along x, that is across the rows of leads, depth and height."""
    w, d, h = product.size("body_across"), product.size("body_along"), product.size("height", ("most",))
    if wired(product) or standing(product):
        # What such a document has across the row of its wires is the thickness.
        w, d = d, w
    for item, value in (("body_across", w), ("body_along", d), ("height", h)):
        if value is None:
            raise Missing("case " + item)
    return w, d, h


def mark(shapes, marked):
    """Where the dot beside the marked pad lies: on the outer side of its row, or on the next side of it that is clear of other copper."""
    def reach(shape):
        return tuple((side or (shape[5][i % len(shape[5])] + 2 * RING if shape[5] else 0)) / 2 for i, side in enumerate(shape[3:5]))

    def gap(spot, shape):
        return math.hypot(*(max(0, abs(at - middle) - half) for at, middle, half in zip(spot, shape[1:3], reach(shape))))

    own = next(shape for shape in shapes if shape[0] == marked)
    x, y = own[1:3]
    others = [shape for shape in shapes if shape[0] != marked]
    spots = []
    for away in (0.7, 0.4):
        wide, high = (half + away for half in reach(own))
        out, up = (-wide if x <= 0 else wide), (-high if y <= 0 else high)
        around = [(x + out, y), (x, y + up), (x, y - up), (x - out, y)]
        spots += [(spot, away) for spot in around]
    return next((spot for spot, away in spots if all(gap(spot, other) > away + 0.01 for other in others)), spots[0][0])


def footprint(product, pads, marked):
    """Lines of the block `footprint` and the comments that belong there."""
    if product.of("lands"):
        shapes = turned(product, pads)
        tab = backed(product, pads)
        found, guessed = lines(shapes, tab[0] if tab else "EP")
        found.append("pin1 %s %s" % tuple(mm(value) for value in mark(shapes, marked)))
        return found, ["Copper around the holes is an estimate: the document draws none."] if guessed else []
    if wired(product) or standing(product):
        pitch, wire = product.size("pitch"), product.size("lead_width", ("most", "typical", "middle"))
        if not wire:
            raise Missing("case lead_width, the thickness of its wires")
        drill = math.ceil(10 * (wire + WIRE_ROOM) - 1e-6) / 10
        ring = max(min(drill + 2 * RING, pitch - GAP), drill + 0.3)
        first = -(len(pads) - 1) / 2 * pitch
        notes = ["Holes and copper are estimates: %s mm more than the thickest wire, and a ring around it." % plain(WIRE_ROOM)]
        if standing(product):
            notes = ["Holes and copper are estimates: %s mm more than the widest lead, and a ring around it. Seen from its front lead 1 is on the left; the tab is behind, in the air." % plain(WIRE_ROOM)]
        return ["pad %s tht %s %s x %s at %s 0mm drill %s" % (pad, "rect" if pad == marked else "oval", mm(ring), mm(ring), mm(first + i * pitch), mm(drill)) for i, pad in enumerate(pads)] + [
            "pin1 %s 0mm" % mm((first - ring / 2 - 0.7) * (-1 if marked == pads[-1] and len(pads) == 2 else 1))], notes
    found, drawn = rows(product, pads)
    if drawn:
        out = (product.size("land_centres") or 0) / 2 + (product.size("land_length") or 0) / 2
        out = out if product.size("land_centres") else (product.size("land_outer") or (product.size("land_inner") or 0) + 2 * (product.size("land_length") or 0)) / 2
    else:
        out = number(product.reach("span").split("..")[-1]) / 2 + 0.4
    count = len([pad for pad in pads if pad != "EP"])
    left = {2: 1, 3: 2, 5: 3}.get(count, (count + 3) // 4 if product.size("span_along") else count - 1 if any(" tab " in line for line in found) else count // 2)
    step = product.size("pitch") or 0
    step = 2 * step if count == 3 and " tab " not in found[0] else step
    side = -1 if marked != "2" or count != 2 else 1
    found.append("pin1 %s %s" % (mm(side * (out + 0.5)), mm((left - 1) / 2 * step)))
    return found, [] if drawn else ["The document has no land pattern: the pads follow from the drawing of the case, IPC-7351, density level N."]


def case_name(product):
    name = re.sub(r"[^A-Za-z0-9.+x-]", "-", product.case_name)
    if name in ("-", ""):
        raise Missing("source.csv: the case of " + product.number)
    return name
