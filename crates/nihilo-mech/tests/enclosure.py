"""Puts enclosures together out of their STEP files, with a board, parts, cables and screws
of its own making, and prints what is wrong with each and what it measured."""
import json, math, os
import numpy as np
from bodies import Item, TOUCH, cylinder, plugs, printable, read, rounded, run, swept

AIR = 0.15


def judge(case):
    d = json.load(open(os.path.join(case, "device.json")))
    wrong, found = [], {"case": os.path.basename(case)}
    solids = {s["name"]: read(case, s, wrong.append) for s in d["solids"]}
    if None in solids.values():
        return {**found, "wrong": wrong}
    base, lid = solids["base"], solids["lid"]
    plungers = {n[len("button-"):]: s for n, s in solids.items() if n.startswith("button-")}
    printed = list(solids.values())
    items = [Item(d, p) for p in d["parts"]]
    t, spec = d["thickness"], d["case"]
    top, bottom = lid.high[2], base.low[2]

    def apart(a, b, what=""):
        v = a.common(b)
        if v > TOUCH:
            wrong.append(f"{a.name} and {b.name} share {v:.3f} mm3{what}")

    # Outside and inside have the sizes of the contract.
    size = [max(s.high[i] for s in (base, lid)) - min(s.low[i] for s in (base, lid)) for i in range(3)]
    sides = (spec["ears"] or {"sides": []})["sides"]
    ear = 1.5 * spec["ears"]["hole"] + 3.5 if sides else 0
    outer = [d["outer"][0] + ear * sum(s in sides for s in ("left", "right")),
             d["outer"][1] + ear * sum(s in sides for s in ("top", "bottom")), d["outer"][2]]
    if max(abs(a - b) for a, b in zip(size, outer)) > 1e-4:
        wrong.append(f"{size} outside, not {outer}")
    ears(d, base, lid, wrong, found)
    above, below = d["stack"]
    if abs(base.high[2]) > 1e-6 or abs(lid.low[2]) > 1e-6:
        wrong.append("base and lid do not meet at the surface of the board")
    if abs(top - (above + spec["above"] + spec["wall"])) > 1e-6 or abs(bottom + t + spec["below"] + spec["wall"]) > 1e-6:
        wrong.append(f"floor at {bottom}, lid at {top}")
    plan = d["width"] * d["height"]
    for name, body, z in (("floor", base, bottom + spec["wall"]), ("lid", lid, top - spec["wall"])):
        if body.levels().get(round(z, 6), 0) < 0.35 * plan:
            wrong.append(f"the {name} has no inner face at {z}")

    # The board goes in from above and leaves its gap all round, the lid goes on over it.
    w, h, r, g = d["width"], d["height"], d["corner"], spec["gap"]
    slab = lambda by, name: rounded(-by, -by, w + by, h + by, r + by, -t, 0, name)
    apart(swept(slab(g - 0.02, "the board"), True), base)
    apart(swept(slab(g - 0.02, "the board").moved(z=-1e-3), False), lid)
    # Pushed to any side by a little more than the gap, it meets a wall along much of that side.
    inner = slab(g - 0.02, "")
    for half, up in ((base, 0), (lid, t)):
        inside = inner.moved(z=up).common(half)
        for x, y, side in ((0.1, 0, h), (-0.1, 0, h), (0, 0.1, w), (0, -0.1, w)):
            if inner.moved(x, y, up).common(half) - inside < 0.2 * 0.08 * side * t:
                wrong.append(f"a wall of the {half.name} is farther from the board than the gap")
    for i in items:
        for b in i.blocks(AIR):
            apart(swept(b, True), base, " on the way in")
            apart(swept(b, False), lid, " when the lid comes")

    screws(d, base, lid, wrong, found)
    doors(d, solids, base, lid, wrong, found)
    feet(d, base, wrong)
    stand(d, solids, base, lid, wrong, found)
    plugs(d, items, printed, wrong)
    lids(d, items, base, lid, wrong, found)
    for i in items:
        press(i, plungers, items, base, lid, wrong)
    if plungers:
        wrong.append(f"plungers without a button: {sorted(plungers)}")

    longest = 0.0
    for s in printed:
        if s.name == "stand":
            faults, _ = printable(laid(s.mesh, d["case"]["stands"]), False)
            wrong += [f"the stand cannot be printed: {f}" for f in faults]
            continue
        on_its_top = s is lid or s.name in d["upside_down"]
        faults, bridge = printable(s.mesh, on_its_top, float(os.environ.get("NIHILO_PIXEL", 0.1)))
        longest = max(longest, bridge)
        wrong += [f"{s.name} cannot be printed: {f}" for f in faults]
    found["bridge"] = longest
    found["errors"] = [max(s.error[k] for s in printed) for k in (0, 1)]
    return {**found, "wrong": wrong}


OUT = {"left": (-1, 0), "right": (1, 0), "bottom": (0, -1), "top": (0, 1)}


def laid(mesh, side):
    """As it lies on the printer: what looks away from the case is below."""
    (x, y), m = OUT[side], np.eye(4)
    m[:3, :3] = [[-y, x, 0], [0, 0, 1], [-x, -y, 0]]
    if np.linalg.det(m) < 0:
        m[0] *= -1
    out = mesh.copy()
    out.apply_transform(m)
    return out


def feet(d, base, wrong):
    """Something flat and as large as four feet lies 0.4 mm inside of the floor, a foot in each quarter."""
    if not d["case"]["feet"]:
        return
    across, z = d["case"]["feet"][0], base.low[2]
    seats = rounded(*base.low[:2], *base.high[:2], 0, z, z + 0.39).pieces(rounded(*base.low[:2], *base.high[:2], 0, z, z + 0.39).without([base]))
    quarters = set()
    for b in seats:
        x, y, _ = b.middle()
        if cylinder(x, y, across / 2, z, z + 0.4).hits(base) or not cylinder(x, y, across / 2, z + 0.4, z + 0.5).hits(base):
            continue
        if cylinder(x, y, across / 2 + 0.7, z, z + 0.3).common(base) < 0.9 * 0.3 * math.pi * ((across / 2 + 0.7) ** 2 - (across / 2 + 0.1) ** 2):
            continue
        quarters.add((x > d["width"] / 2, y > d["height"] / 2))
    if len(quarters) != 4:
        wrong.append(f"feet of {across} mm find seats in {len(quarters)} corners of the floor")


def stand(d, solids, base, lid, wrong, found):
    """Pushes the closed case into its foot, shakes it there and tilts it."""
    side, body = d["case"]["stands"], solids.get("stand")
    if not side:
        return
    if body is None:
        wrong.append("the foot is missing")
        return
    x, y = OUT[side]
    case = [s for n, s in solids.items() if n != "stand"]
    for k in range(25):
        far = body.moved(x * k * 0.5, y * k * 0.5)
        if any(far.hits(s) for s in case):
            wrong.append(f"the case does not go into its foot, {k / 2} mm before the end")
            break
    for z in (0.3, -0.3):
        if not any(body.moved(z=z).hits(s) for s in (base, lid)):
            wrong.append("the case is loose in its foot")
    if not body.moved(-x * 0.05, -y * 0.05).hits(base):
        wrong.append("the case hangs above its foot")
    # Its lowest edges and the middle of the case, as a level sees them.
    low, high = min(s.low[2] for s in (base, lid)), max(s.high[2] for s in (base, lid))
    ends = [body.low[2], body.high[2]]
    i = 0 if x else 1
    ground = body.high[i] if x + y > 0 else body.low[i]
    up = abs((min(base.low[i], lid.low[i]) + max(base.high[i], lid.high[i])) / 2 - ground)
    tilt = min(abs(e - (low + high) / 2) for e in ends) / up
    found["tilt"] = math.degrees(math.atan(tilt))
    if found["tilt"] < 15 - 1e-6:
        wrong.append(f"it falls over at {found['tilt']:.1f} degrees")


def ears(d, base, lid, wrong, found):
    """Looks along each side for places where a screw goes through and its head lies on plastic."""
    spec = d["case"]
    if not spec["ears"]:
        return
    hole, wall, floor = spec["ears"]["hole"], spec["gap"] + spec["wall"], base.low[2]
    w, h, away = d["width"], d["height"], wall + hole + 0.5
    for side in spec["ears"]["sides"]:
        length = h if side in ("left", "right") else w
        spot = lambda a: {"left": (-away, a), "right": (w + away, a), "bottom": (a, -away), "top": (a, h + away)}[side]
        # Where there is no plastic around there is no ear.
        steps = [k * hole - wall for k in range(int((length + 2 * wall) / hole) + 2)]
        near = [a for a in steps if cylinder(*spot(a), 0.9 * hole, floor, floor + 1).hits(base)]
        fits = []
        for k in range(int((length + 2 * wall) * 5)):
            a = k / 5 - wall
            at = spot(a)
            # Beside such a place, and not in the middle of plastic.
            if min((abs(a - b) for b in near), default=9e9) > hole / 2 or cylinder(*at, 0.01, floor, floor + 1).hits(base):
                continue
            # A tenth of a millimetre is the step between two places that are tried.
            if cylinder(*at, hole / 2 - 0.12, floor - 1, floor + 30).hits(base):
                continue
            ring = cylinder(*at, 0.9 * hole, floor, floor + 3)
            if ring.common(base) > 0.95 * 3 * math.pi * hole ** 2 * (0.81 - 0.25):
                fits.append(a)
                head = cylinder(*at, 0.95 * hole, floor + max(3, spec["wall"]) + 0.01, floor + 60, "the head of a screw in an ear")
                if head.hits(base) or head.hits(lid):
                    wrong.append(f"no screwdriver gets to the ear at {at}")
        places = sum(1 for i, a in enumerate(fits) if i == 0 or a - fits[i - 1] > 1)
        found.setdefault("ears", {})[side] = places
        if places not in (1, 2):
            wrong.append(f"{places} ears on the {side}")


def screws(d, base, lid, wrong, found):
    s, t = d["screws"], d["thickness"]
    if s["count"] != len(d["holes"]):
        wrong.append(f"{s['count']} screws for {len(d['holes'])} holes")
    # The head bears on the lowest level face around the hole that is not the floor.
    wide, high = s["head"]
    for h in d["holes"]:
        at = (h["x"], h["y"])
        seat = seat_of(base, at, wide / 2)
        if seat is None:
            wrong.append(f"no seat for a screw head at {at}")
            continue
        head = cylinder(*at, wide / 2, seat - high, seat, "a screw head")
        shaft = cylinder(*at, h["thread"] / 2, seat, seat + s["length"], "a screw")
        if head.low[2] < base.low[2] - 1e-6:
            wrong.append(f"the screw head stands {base.low[2] - head.low[2]:.2f} out of the floor")
        for part in (head, shaft):
            v = swept(part, False).common(base)
            if v > TOUCH:
                wrong.append(f"{part.name} shares {v:.3f} mm3 with the base on its way in")
        if head.moved(z=0.3).common(base) < 0.3 * 0.5:
            wrong.append("the screw head has nothing to press on")
        if h["drill"] <= h["thread"]:
            wrong.append("the screw does not go through the board")
        # In the lid it cuts its thread: a tube between pilot hole and thread.
        ring = math.pi / 4 * (1 - 0.84 ** 2) * h["thread"] ** 2
        grip = shaft.common(lid) / ring
        found.setdefault("grip", []).append(round(grip / h["thread"], 2))
        if grip < 0.99 * h["thread"]:
            wrong.append(f"the screw holds in only {grip:.2f} mm")
        core = cylinder(*at, 0.42 * h["thread"] - 0.01, seat, seat + s["length"] + 0.2, "the core of a screw")
        if core.hits(lid):
            wrong.append("the screw ends on the ground of its hole")
        if shaft.high[2] > lid.high[2] - 0.8:
            wrong.append("the screw comes out of the lid")
        # Standoff and post hold the board between them.
        for body, low, high in ((base, -t - 0.1, -t), (lid, 0, 0.1)):
            inner, outer = h["drill"] / 2 + 0.2, h["keepout"] / 2
            full = math.pi * (outer ** 2 - inner ** 2) * 0.1
            held = cylinder(*at, outer, low, high).common(body)
            if held < 0.6 * full:
                wrong.append(f"the {body.name} holds the board with {held / full:.0%} of a ring")


def doors(d, solids, base, lid, wrong, found):
    """Takes each door off and looks what one gets at, then screws it on again."""
    board = {True: -d["thickness"], False: 0.0}
    for k, door in enumerate(d["case"]["doors"]):
        below = door["below"]
        half, other = (base, "base") if below else (lid, "lid")
        out = -1 if below else 1
        body = solids.get(f"{other}-door" + (f"-{k + 1}" if k else ""))
        if body is None:
            wrong.append(f"door {k + 1} is missing")
            continue
        face = half.low[2] if below else half.high[2]
        end = body.low[2] if below else body.high[2]
        if abs(face - end) > 1e-6:
            wrong.append(f"{body.name} is not level with the case")
        if swept(body, not below).common(half) > TOUCH:
            wrong.append(f"{body.name} does not come off")
        if not body.moved(z=-out * 0.05).hits(half):
            wrong.append(f"{body.name} falls in")
        (w, h), (x, y) = door["size"], door["at"]
        span = lambda a, b: (min(a, b), max(a, b))
        if rounded(x - w / 2 + 0.01, y - h / 2 + 0.01, x + w / 2 - 0.01, y + h / 2 - 0.01, 0, *span(face, board[below]), "the way in").hits(half):
            wrong.append(f"the hole of {body.name} is not free")
        # All that shows is a line around it.
        plate = rounded(x - w / 2 + 0.25, y - h / 2 + 0.25, x + w / 2 - 0.25, y + h / 2 - 0.25, 0, *span(face, face - out * 0.5))
        if plate.common(body) < 0.999 * plate.volume():
            wrong.append(f"{body.name} does not fill its hole")
        # The screws are where one looks through it, beyond the ends of the hole.
        s = d["door_screws"]
        wide, high = s["head"]
        half_length = max(w, h) / 2
        spot = lambda a: (x + a, y) if w >= h else (x, y + a)
        for way in (-1, 1):
            through = [a for a in (way * (half_length + 0.05 * k) for k in range(200))
                       if not cylinder(*spot(a), 0.02, *span(face, face - out * 20)).hits(body)
                       and cylinder(*spot(a + way * (s["thread"] / 2 + 0.6)), 0.02, *span(face, face - out * 20)).hits(body)
                       and cylinder(*spot(a - way * (s["thread"] / 2 + 0.6)), 0.02, *span(face, face - out * 20)).hits(body)]
            if not through:
                wrong.append(f"{body.name} has no hole for a screw")
                continue
            at = spot((through[0] + through[-1]) / 2)
            seat = next((z for z in (face - out * 0.05 * k for k in range(1, 100))
                         if cylinder(*at, wide / 2, *span(z, z - out * 0.05)).hits(body)), None)
            if seat is None:
                wrong.append(f"no seat for a head in {body.name}")
                continue
            tip = seat - out * s["length"]
            if abs(face - seat) < high - 0.051:
                wrong.append(f"a head stands out of {body.name}")
            shaft = cylinder(*at, s["thread"] / 2, *span(seat, tip), "a screw of a door")
            if shaft.hits(body):
                wrong.append(f"a screw does not go through {body.name}")
            ring = math.pi / 4 * (1 - 0.84 ** 2) * s["thread"] ** 2
            grip = shaft.common(half) / ring
            found.setdefault("door grip", []).append(round(grip / s["thread"], 2))
            if grip < 0.95 * s["thread"]:
                wrong.append(f"a screw holds {body.name} in only {grip:.2f} mm")
            if cylinder(*at, 0.4 * s["thread"], *span(seat, tip - out * 0.1)).hits(half):
                wrong.append(f"a screw of {body.name} ends on the ground of its hole")
            # Round the end there is plastic, and behind it still air before the board.
            if cylinder(*at, 0.4 * s["thread"], *span(tip - out * 0.3, tip - out * 0.9)).common(half) < 0.9 * 0.6 * math.pi * (0.4 * s["thread"]) ** 2:
                wrong.append(f"a screw of {body.name} comes out of its boss")
            if (tip - out * 0.9 - board[below]) * out < 0:
                wrong.append(f"a screw of {body.name} gets to the board")


def seat_of(base, at, wide):
    """Height of the level face that stops a disc which rises from below the floor."""
    levels = sorted(base.levels())
    for low, high in zip(levels, levels[1:]):
        if cylinder(*at, wide, low - 1, (low + high) / 2).hits(base):
            return low if low > levels[0] else None
    return None


def lids(d, items, base, lid, wrong, found):
    for i in items:
        half, face = (base, base.low[2]) if i.below else (lid, lid.high[2])
        outside = abs(face - i.z(0))
        for o in i.p["openings"]:
            if o["kind"] == "plug" and i.faces(o):
                continue
            (x, y, z), (a, b) = o["at"], o["size"]
            if o["kind"] in ("window", "plug"):
                sight = i.box((x, y), (a - 0.01, b - 0.01), min(z, outside) - 0.01, outside + 5, 0, f"the view of {i.name}")
                if sight.hits(half):
                    wrong.append(f"{half.name} covers {sight.common(half):.2f} mm3 of {sight.name}")
                if not i.box((x, y), (a + 1.7, b + 1.7), outside - 0.5, outside - 0.4).hits(half):
                    wrong.append(f"the hole over {i.name} is larger than it has to be")
            else:
                r = min(a, b) / 2
                c = i.at(x, y)
                low, high = sorted((i.z(outside - d["case"]["wall"]), i.z(outside)))
                way = cylinder(*c, r - 0.01, low, high) if o["kind"] != "vent" else i.box((x, y), (a, b), outside - d["case"]["wall"], outside)
                share = 1 - way.common(half) / way.volume()
                least = {"button": 1 - 1e-6, "shaft": 1 - 1e-6, "light": 0.5, "vent": 0.25, "sound": 0.1}[o["kind"]]
                found.setdefault(o["kind"], []).append(round(share, 2))
                if share < least:
                    wrong.append(f"only {share:.0%} of the {o['kind']} of {i.name} is open")


def press(i, plungers, items, base, lid, wrong):
    half, inwards = (base, 1) if i.below else (lid, -1)
    face = base.low[2] if i.below else lid.high[2]
    for nth, o in enumerate(i.openings("button")):
        height = abs(face - i.z(0)) - o["at"][2]
        p = plungers.pop(i.p["refdes"] + (f"-{nth + 1}" if nth else ""), None)
        if (p is not None) != (height > 1):
            wrong.append(f"{i.name} lies {height:.2f} deep and has {'a' if p else 'no'} plunger")
        if p is None:
            continue
        inner, outer = (p.high[2], p.low[2]) if i.below else (p.low[2], p.high[2])
        top = i.z(o["at"][2])
        if abs(abs(inner - top) - 0.2) > 1e-4:
            wrong.append(f"the plunger of {i.name} is {abs(inner - top):.3f} from its button")
        stands_out = (outer - face) * -inwards
        if abs(stands_out - (0 if i.below else 1)) > 1e-4:
            wrong.append(f"the plunger of {i.name} stands {stands_out:.2f} out")
        c = i.at(*o["at"][:2])
        tip = sorted((inner, inner - inwards * 0.05))
        if cylinder(*c, 0.9, *tip).common(p) < 0.99 * math.pi * 0.81 * 0.05:
            wrong.append(f"the plunger of {i.name} does not cover the button")
        others = [half] + [b for j in items if j is not i for b in j.blocks()] + [q for q in plungers.values()]
        for by in (0.0, 0.3, 0.6):
            for other in others:
                if p.moved(z=inwards * by).hits(other):
                    wrong.append(f"the plunger of {i.name} meets {other.name} after {by} mm")
        # It comes from inside and cannot leave outwards, however it is pushed in its hole.
        for x, y in ((0, 0), (0.2, 0), (-0.2, 0), (0, 0.2), (0, -0.2)):
            if not p.moved(x, y, -inwards * 0.2).hits(half):
                wrong.append(f"the plunger of {i.name} falls out")
        for k in range(1, 12):
            if p.moved(z=inwards * k).hits(half):
                wrong.append(f"the plunger of {i.name} does not go into its hole")
                break


if __name__ == "__main__":
    run(judge)
