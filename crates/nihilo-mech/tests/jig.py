"""Puts jigs together out of their STEP files, lays boards into them, the right way and all
wrong ones, and prints what is wrong with each and what it measured."""
import itertools, json, math, os
from bodies import Item, TOUCH, cylinder, plugs, printable, prism, read, rounded, run, swept

# Contacts of two makers: how far the tip stands out of the receptacle, and full travel.
CONTACTS = {"S-1": (4.57, 2.54), "IP40": (4.06, 2.54)}
TIP, RECEPTACLE, RING, LONGEST = 1.52, 1.32, 1.42, 30.22
AIR = 0.25


def judge(case):
    d = json.load(open(os.path.join(case, "device.json")))
    wrong, found = [], {"case": os.path.basename(case)}
    solids = {s["name"]: read(case, s, wrong.append) for s in d["solids"]}
    if None in solids.values():
        return {**found, "wrong": wrong}
    if sorted(solids) != ["jig-bed", "jig-clamp", "jig-foot", "jig-key-1", "jig-key-2"]:
        return {**found, "wrong": wrong + [f"these parts are no jig: {sorted(solids)}"]}
    bed, clamp, foot = solids["jig-bed"], solids["jig-clamp"], solids["jig-foot"]
    keys = [solids["jig-key-1"], solids["jig-key-2"]]
    printed = list(solids.values())
    items = [Item(d, p) for p in d["parts"]]

    def apart(a, b, what=""):
        v = a.common(b)
        if v > TOUCH:
            wrong.append(f"{a.name} and {b.name} share {v:.3f} mm3{what}")

    # Everything in its place.
    board = plate(d, 0)
    for s in printed:
        apart(board, s)
        for i in items:
            for b in i.blocks(AIR):
                apart(b, s)
    for a, b in itertools.combinations(printed, 2):
        apart(a, b)

    # The board comes from above, and its rim guides it.
    apart(swept(plate(d, 0.28), True), bed, " on the way in")
    for i in items:
        for b in i.blocks(AIR):
            apart(swept(b, True), bed, " on the way in")
            apart(swept(b, False), clamp, " when the clamp comes")
    upper = plate(d, 0, 0.5)
    if not all(upper.moved(x, y).hits(bed) for x, y in ((0.35, 0), (-0.35, 0), (0, 0.35), (0, -0.35))):
        wrong.append("the board lies loose in the bed")
    # So do the pins through its screw holes.
    for o in d["holes"]:
        pin = cylinder(o["x"], o["y"], o["drill"] / 2 - 0.2, -d["thickness"], 0.3)
        if pin.common(bed) < 0.99 * pin.volume():
            wrong.append(f"no pin fills the screw hole at {o['x']:.1f} {o['y']:.1f}")

    together(bed, clamp, foot, keys, wrong)
    contacts(d, items, bed, clamp, foot, printed, wrong, found)
    rests(d, bed, clamp, wrong, found)
    ways(d, items, bed, clamp, wrong, found)
    plugs(d, items, printed, wrong)
    for i in items:
        if not i.below:
            sight(d, i, clamp, wrong)
    hands(d, bed, foot, wrong)

    longest = 0.0
    for s in printed:
        faults, bridge = printable(s.mesh, s is clamp, float(os.environ.get("NIHILO_PIXEL", 0.1)))
        longest = max(longest, bridge)
        wrong += [f"{s.name} cannot be printed: {f}" for f in faults]
    found["bridge"] = longest
    found["errors"] = [max(s.error[k] for s in printed) for k in (0, 1)]
    return {**found, "wrong": wrong}


def plate(d, by, share=1.0):
    """The board or so much of its upper side, larger all round, with its screw holes a
    little narrower."""
    w, h, t = d["width"], d["height"], d["thickness"]
    holes = [cylinder(o["x"], o["y"], o["drill"] / 2 - (0.1 if by else 0), -t - 1, 1) for o in d["holes"]]
    return rounded(-by, -by, w + by, h + by, d["corner"] + by, -t * share, 0, "the board").without(holes)


def together(bed, clamp, foot, keys, wrong):
    """The bed lies in its foot, the clamp goes down over the posts, the keys go in from one
    side and hold it."""
    if not bed.moved(z=-0.1).hits(foot):
        wrong.append("the bed does not lie on its foot")
    if any(bed.moved(z=k).hits(foot) for k in (0.5, 1, 2, 4)):
        wrong.append("the bed does not go into its foot")
    if any(clamp.moved(z=k).hits(bed) for k in [0.3, 0.6] + list(range(1, 30))):
        wrong.append("the clamp does not go down onto the bed")
    lifted = clamp.moved(z=0.35)
    for key in keys:
        size = [key.high[k] - key.low[k] for k in (0, 1)]
        along = (1, 0) if size[0] > size[1] else (0, 1)
        free = lambda s: not any(key.moved(s * along[0] * k, s * along[1] * k).hits(o) for k in range(2, int(max(size)) + 8, 3) for o in (bed, clamp))
        if [free(1), free(-1)].count(True) != 1:
            wrong.append(f"{key.name} goes in from {[free(1), free(-1)].count(True)} sides")
        if not lifted.hits(key) or not key.moved(z=0.35).hits(bed):
            wrong.append(f"{key.name} does not hold the clamp down")
        if key.moved(z=0.2).hits(bed):
            wrong.append(f"{key.name} has no play")
    middle = [(bed.high[k] + bed.low[k]) / 2 for k in (0, 1)]
    if clamp.turned(middle, 180).common(bed) < 1:
        wrong.append("the clamp goes on turned, too")


def contacts(d, items, bed, clamp, foot, printed, wrong, found):
    t = d["thickness"]
    for c in d["probes"]:
        (x, y), below = c["at"], c["below"]
        holder, face, down = (bed, -t, -1) if below else (clamp, 0, 1)
        # It touches a pad, or the lead of a part on the other side.
        touch, name = face, c["name"]
        for i in items:
            if i.below != below and i.p["leads"] > t:
                for q in i.p["pads"]:
                    at = i.at(*q["at"])
                    if q["drill"] and math.hypot(at[0] - x, at[1] - y) < 0.3:
                        touch = i.z(-i.p["leads"])
        # The receptacle ends where the ring around its hole does.
        between = lambda r, a, b: cylinder(x, y, r, min(a, b), max(a, b), name)
        end = holder.low[2] if below else holder.high[2]
        ring = holder.pieces(between(1.25, face, end).without([between(0.85, face, end)]))
        if not ring:
            wrong.append(f"no hole for {name}")
            continue
        mouth = max(r.high[2] for r in ring) if below else min(r.low[2] for r in ring)
        around = between(1.55, mouth, mouth + down * 7.99).without([between(0.85, mouth, mouth + down * 7.99)])
        if around.common(holder) < 0.99 * around.volume():
            wrong.append(f"the receptacle of {name} is not held all round over 8 mm")
        if between(RING / 2, mouth, mouth + down * LONGEST).hits(holder):
            wrong.append(f"the hole for {name} is too narrow")
        if not between(1.75 / 2, mouth, mouth + down * 5).hits(holder):
            wrong.append(f"the hole for {name} is too wide")
        for s in printed:
            if s is not holder and between(1.0, mouth, mouth + down * (LONGEST + 3)).hits(s):
                wrong.append(f"the tail of {name} runs into {s.name}")
        if below and mouth - LONGEST - 3 < foot.low[2]:
            wrong.append(f"the tail of {name} touches the table")
        for maker, (tip, travel) in CONTACTS.items():
            pressed = tip - abs(touch - mouth)
            found.setdefault("pressed", []).append(round(pressed, 2))
            # The clamp may rise by 0.3.
            if pressed - 0.3 < 0.25 * travel or pressed > 0.8 * travel:
                wrong.append(f"{maker} at {name} is pressed in by {pressed:.2f} mm")
        needle = between(TIP / 2 + 0.1, mouth, touch)
        others = [b for i in items for b in i.blocks()]
        for o in printed + [b for b in others if b.hits(needle)]:
            if needle.hits(o):
                wrong.append(f"{name} runs into {o.name}")


def triangle(points):
    size = lambda a, b, c: abs((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2
    return max((size(*p) for p in itertools.combinations(points, 3)), default=0.0)


def rests(d, bed, clamp, wrong, found):
    """The board is held from both sides at three places at least and does not tilt, and no
    contact bends it by much."""
    w, h, r, t = d["width"], d["height"], d["corner"], d["thickness"]
    # Around its screws it lies on rings, with a pin in the middle that does not count.
    pins = [cylinder(o["x"], o["y"], o["drill"] / 2, -t - 1, 1) for o in d["holes"]]
    under = bed.without(pins).pieces(rounded(0, 0, w, h, r, -t - 0.05, -t))
    above = clamp.pieces(rounded(0, 0, w, h, r, 0, 0.05))
    under, above = [b.middle() for b in under], [b.middle() for b in above]
    near = lambda p, all_: min((math.dist(p[:2], q[:2]) for q in all_), default=math.inf)
    held = [p for p in under if near(p, above) < 0.5]
    if triangle(held) < 0.1 * w * h:
        wrong.append(f"the board is held at {len(held)} places and tilts")
    # From a contact to the closest support against it the board is a strip about as wide as
    # long; the strongest springs of this size push with 2 N, FR4 has 20 kN/mm2.
    reach = max(near(c["at"], above if c["below"] else under) for c in d["probes"])
    bend = 4 * 2 * reach**2 / (20000 * t**3)
    if bend > 0.3:
        wrong.append(f"a contact bends the board by {bend:.1f} mm")
    found["rests"], found["presses"], found["held"] = len(under), len(above), len(held)
    found["reach"], found["bend"] = round(reach, 1), round(bend, 2)


def ways(d, items, bed, clamp, wrong, found):
    """No wrong way to lay the board in lets the keys go in."""
    w, h, t = d["width"], d["height"], d["thickness"]
    c = (w / 2, h / 2, -t / 2)
    turns = [0, 180] + ([90, 270] if abs(w - h) < 0.6 else [])
    # Leads as thin as they are.
    thin = [i.box(q["at"], (0.6, 0.6), -i.p["leads"], -t) for i in items if i.p["leads"] > t for q in i.p["pads"] if q["drill"]]
    parts = [b for b in (i.body() for i in items) if b] + thin
    pushes = list(itertools.product((-0.35, 0, 0.35), repeat=2))
    for over in (False, True):
        for turn in turns:
            if not over and turn == 0:
                continue
            lay = lambda b: (b.turned(c, 180, (1, 0, 0)) if over else b).turned(c, turn)
            name = f"{'upside down and ' if over else ''}turned by {turn}"
            # Either something of it meets the bed even where it lies too high for the clamp,
            # or a part of it meets the clamp even where that is higher than the keys allow.
            # What it meets there, it meets wherever the pocket lets it lie.
            by = None
            for s, up, laid in ((bed, 0.35, [plate(d, 0)] + parts), (clamp, -0.35, parts)):
                hit = [b for b in map(lay, laid) if b.moved(z=up).hits(s)]
                if by is None and hit and all(any(b.moved(x, y, up).hits(s) for b in hit) for x, y in pushes):
                    by = s.name
            found.setdefault("stopped by", {})[name] = by
            if by is None:
                wrong.append(f"the board goes in {name}")


def sight(d, i, clamp, wrong):
    """What is seen and pressed during the test stays open, but for the ring around a
    contact right beside a light."""
    levels = sorted(clamp.levels())
    rings = [cylinder(*c["at"], 1.62, -1, clamp.high[2] + 1) for c in d["probes"] if not c["below"]]
    for o in i.p["openings"]:
        (x, y, z), (a, b) = o["at"], o["size"]
        if o["kind"] == "window":
            way, least = lambda low, high: i.box((x, y), (a, b), low, high), 0.8
        elif o["kind"] in ("light", "button", "shaft"):
            way, least = lambda low, high: cylinder(*i.at(x, y), min(a, b) / 2, low, high), 0.99
            if o["kind"] == "light" and rings:
                whole, way = way, lambda low, high: whole(low, high).without(rings)
                if way(1, 2).volume() < 0.5 * whole(1, 2).volume():
                    wrong.append(f"contacts hide the {o['kind']} of {i.name}")
        else:
            continue
        # The slice that hides most.
        slices = [way(max(low, i.z(z)), high) for low, high in zip(levels, levels[1:]) if high > i.z(z) + 1e-3]
        shadow = max((s.common(clamp) / s.volume() for s in slices), default=0)
        if 1 - shadow < least:
            wrong.append(f"the clamp leaves only {1 - shadow:.0%} of the {o['kind']} of {i.name}")


def hands(d, bed, foot, wrong):
    """Two fingers lift the board out, and the wires have a way out of the foot."""
    w, h, t = d["width"], d["height"], d["thickness"]
    def open_(half, out, s, low, high, axis, end):
        middle = ((w, h)[axis]) / 2
        a, b = (middle - half, middle + half), out
        other = (h, w)[axis]
        lo, hi = (-b[1], -b[0]) if end == 0 else (other + b[0], other + b[1])
        box = [(a[0], lo), (a[1], lo), (a[1], hi), (a[0], hi)] if axis == 0 else [(lo, a[0]), (hi, a[0]), (hi, a[1]), (lo, a[1])]
        return not prism(box, low, high).hits(s)
    if not any(all(open_(4.5, (0, 9), bed, -t - 2.5, 0.9, axis, end) for end in (0, 1)) for axis in (0, 1)):
        wrong.append("no room for two fingers beside the board")
    far = max(bed.high[k] - bed.low[k] for k in (0, 1)) + 10
    if not any(open_(3.5, (0, far), foot, foot.low[2], foot.low[2] + 7.5, axis, end) for axis in (0, 1) for end in (0, 1)):
        wrong.append("the wires do not get out of the foot")


if __name__ == "__main__":
    run(judge)
