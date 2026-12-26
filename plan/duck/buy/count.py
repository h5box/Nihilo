#!/usr/bin/env python3
"""Counts the screws, inserts and bearings of the walking duck from the files that ask for them.

    python3 count.py REPOSITORY            # counts, from JSON and the READMEs; standard library only
    python3 count.py REPOSITORY --holes    # also measures in the STL files whether heads and lengths fit; needs numpy, a minute or two

REPOSITORY is the directory that holds plan/duck and examples/duck. All lengths are millimetres.
The output is Markdown and the same for the same files.
"""
import json
import math
import re
import sys
from collections import Counter, OrderedDict
from pathlib import Path


# Decided on 26 December 2026, after the whole duck had been put together in the computer; what `--holes` measures says why.
# The files named above do not hold it yet. Once they do, a line here finds nothing to change and changes nothing.
SHELLS_NOW = [  # name of the screw in skin.json, size there, size now
    (r"shank (inner, left|outer, right)", "M2x8 self-tapping", "M2x10 self-tapping"),  # M2x12 would leave 0.3 mm of a hole whose depth is an estimate
    (r"shank ", "M2x8 self-tapping", "M2x12 self-tapping"),
    (r"neck, left", "M2x10 self-tapping", "M2x14 self-tapping"),
    (r"neck, right", "M2x10 self-tapping", "M2x12 self-tapping"),
    (r"thigh outside", "M3x8 countersunk", "M3x10 countersunk"),
    (r"wing, \w+ 1", "M2x4 countersunk self-tapping", "M2x3 countersunk self-tapping"),
]
FEWER = {("roll_motor_bottom", "M2x6 self-tapping"): (2, 1)}  # for each copy: there, now
# Heads: ISO 7380, low and round, unless the recess is too narrow for its 5.7 mm; then ISO 4762, 5.5 mm wide and 3 mm high.
CYLINDER = {"M3x4"}
CASE_HOLE = 5.0  # depth of the holes in the case of a servo, registry/link/sts3215: an estimate


def text(path):
    return Path(path).read_text(encoding="utf-8")


def table(head, rows):
    print("| " + " | ".join(head) + " |")
    print("|" + "---|" * len(head))
    for row in rows:
        print("| " + " | ".join(str(cell) for cell in row) + " |")
    print()


def size_order(name):
    """M2x5 before M2x12 before M3x4; countersunk after the others."""
    thread, length = re.match(r"M?([\d.]+)x([\d.]+)", name).groups()
    return float(thread), "countersunk" in name, float(length), name


def frame_name(kind, length):
    """`M2 self-tapping`, 6 -> `M2x6 self-tapping`, as the README of the shells writes it."""
    thread, _, rest = kind.partition(" ")
    return f"{thread}x{length} {rest}".strip()


def shell_name(words):
    """`M2x4 countersunk, self-tapping` and `2.2x6.5 countersunk, self-tapping`, the same in one spelling."""
    return re.sub(r",?\s+", " ", words.strip())


# ---- the frame

def frame_screws(frame):
    """Per printed part: (part, copies, size, for each copy, what it goes into)."""
    for part in frame["prints"]:
        for s in part.get("screws", []):
            yield part["name"], part["count"], frame_name(s["kind"], s["length_mm"]), s["count_each"], s["into"]


def frame_own_sum(frame):
    """The sums that frame.json states itself; the button heads of keel and gate stand only there."""
    out = Counter()
    for words, n in frame["screws"].items():
        kind, length, rest = re.match(r"(M\d(?: self-tapping)?) x (\d+)(.*)", words).groups()
        out[frame_name(kind, length) + (" button" if "button" in rest else "")] += n
    return out


# ---- the shells

def shell_now(s):
    """Size of a shell screw after the changes."""
    size = shell_name(s["screw"])
    for name, old, new in SHELLS_NOW:
        if size == old and re.match(name, s["name"]):
            return new
    return size


def shells_in_words(readme):
    """`To buy for them: 16 M3x6 countersunk, 11 M3x8, ...` of plan/duck/skin/README.md, and its inserts."""
    line = re.search(r"To buy for them: (.*?);\s*(\d+) threaded inserts", readme, re.S)
    out = Counter()
    for n, words in re.findall(r"(\d+)\s+(M?[\d.]+x[\d.]+.*?)(?=,\s+\d+\s+M?[\d.]+x|$)", " ".join(line.group(1).split())):
        out[shell_name(words)] += int(n)
    return out, int(line.group(2))


def screw_axis(s):
    """Place of a shell screw and the way it goes in: the JSON names the way out."""
    out = s["out"]
    long = math.sqrt(sum(v * v for v in out))
    return s["at"], [-v / long for v in out]


def frame_places(frame):
    """Each screw of the frame where it sits in the standing duck: (part, link, size, x y z)."""
    for part in frame["prints"]:
        for where in part["at"]:
            rows = where["standing"]["matrix"]
            for s in part.get("screws", []):
                for p in s["at_in_file"]:
                    at = [sum(r[k] * p[k] for k in range(3)) + r[3] for r in rows]
                    yield part["name"], where["link"], frame_name(s["kind"], s["length_mm"]), at


def shared_holes(frame, skin):
    """Shell screws whose axis runs through the hole of a frame screw of the same thread: only one of the two can stay."""
    places = list(frame_places(frame))
    for s in skin["screws"]:
        at, way = screw_axis(s)
        for part, link, name, p in places:
            if name.split("x")[0] != s["screw"].split("x")[0]:
                continue
            v = [p[k] - at[k] for k in range(3)]
            along = sum(v[k] * way[k] for k in range(3))
            beside = math.sqrt(max(0.0, sum(c * c for c in v) - along * along))
            if beside < 0.8 and -3 < along < 15:
                yield s["name"], shell_name(s["screw"]), name, part, link


# ---- what the STL files say

def measure(root, frame, skin):
    """Heads and tips. Rays along the axis of each screw; what they meet tells where the head sits and what is beside and beyond it."""
    import numpy as np

    def stl(path):
        data = Path(path).read_bytes()
        n = int.from_bytes(data[80:84], "little")
        if len(data) != 84 + 50 * n:
            raise SystemExit(f"{path.name} is no binary STL")
        rows = np.frombuffer(data, dtype=[("n", "<f4", 3), ("v", "<f4", (3, 3)), ("a", "<u2")], offset=84, count=n)
        return rows["v"].astype(float)

    def hits(tri, o, d):
        """Where the line o + t d crosses the surface, all t in order (Moeller and Trumbore)."""
        a = tri[:, 0]
        e1, e2 = tri[:, 1] - a, tri[:, 2] - a
        p = np.cross(d, e2)
        det = (e1 * p).sum(1)
        ok = np.abs(det) > 1e-12
        inv = np.where(ok, 1 / np.where(ok, det, 1), 0)
        s = o - a
        u = (s * p).sum(1) * inv
        q = np.cross(s, e1)
        v = (q * d).sum(1) * inv
        t = (e2 * q).sum(1) * inv
        return np.sort(t[ok & (u >= 0) & (v >= 0) & (u + v <= 1)])

    def around(o, d, r, n=16):
        """n points on a circle of radius r round the axis; the odd start keeps rays off the edges of round holes."""
        side = np.array([1.0, 0, 0]) if abs(d[0]) < 0.8 else np.array([0, 1.0, 0])
        x = np.cross(d, side)
        x /= np.linalg.norm(x)
        y = np.cross(d, x)
        if r == 0:
            return [o + 0.011 * x + 0.007 * y]
        return [o + r * (math.cos(w) * x + math.sin(w) * y) for w in (2 * math.pi * (k + 0.37) / n for k in range(n))]

    def bodies(tri, o, d, r):
        """Stretches (from, to) of the axis that are inside the part for most rays of radius r, in steps of 0.05."""
        grid = np.arange(-18, 18, 0.05)
        inside = np.zeros(len(grid))
        points = around(o, d, r)
        for p in points:
            inside += np.searchsorted(hits(tri, p, d), grid) % 2
        on = np.concatenate([[False], inside >= len(points) / 2, [False]])
        turn = np.flatnonzero(on[1:] != on[:-1])
        return [(float(grid[i]), float(grid[min(j, len(grid) - 1)])) for i, j in zip(turn[::2], turn[1::2])]

    files, parts = {}, []
    for part in frame["prints"]:
        files[part["name"]] = tri = stl(root / "plan/duck/frame" / part["file"])
        for where in part["at"]:
            m = np.array(where["standing"]["matrix"], float)
            parts.append((part["name"], where["link"], tri @ m[:, :3].T + m[:, 3]))
    for name, piece in skin["pieces"].items():
        parts.append((name, piece["link"], stl(root / "examples/duck/skins" / f"{name}.stl")))
    boxes = [(t.min((0, 1)), t.max((0, 1))) for _, _, t in parts]

    def near(o, d, r=4, back=18, ahead=18):
        a, b = o - d * back, o + d * ahead
        lo, hi = np.minimum(a, b) - r, np.maximum(a, b) + r
        return [p for p, (bl, bh) in zip(parts, boxes) if not ((bl > hi).any() or (bh < lo).any())]

    def nearest(stretches):
        """The stretch in which 0 lies, or the one closest to it."""
        return min(stretches, key=lambda b: 0 if b[0] <= 0 <= b[1] else min(abs(b[0]), abs(b[1])))

    def way_of(tri, p):
        """The axis of a hole of the frame: along it the middle is free, and round it the wall of the hole is closest."""
        free = [d for d in np.eye(3) if not any(a < 0.4 and b > -0.4 for a, b in bodies(tri, p, d, 0.5))]
        return max(free, key=lambda v: max([min(b, 1) - max(a, -1) for a, b in bodies(tri, p, v, 1.9) if a < 1 and b > -1] or [0]))

    # The head of a countersunk screw is taken 6 mm wide for M3 (DIN 7991) and 3.8 mm for M2 and 2.2; its length counts from its top.
    print("### How deep the screws of the shells go\n")
    print("Along the axis of each screw. `holds` is how much of the screw is in what it is screwed into: an insert (5.7 mm long), a disc, the case of a servo or the")
    print("print; below 0 it ends before. `spare` is what is free beyond its tip, `-` if the hole is open; in a servo it counts on holes 5 mm deep, an estimate.\n")
    rows = OrderedDict()
    for s in skin["screws"]:
        o, d = (np.array(v, float) for v in screw_axis(s))
        was, now = shell_name(s["screw"]), shell_now(s)
        thread, length = (float(v) for v in re.match(r"M?([\d.]+)x([\d.]+)", was).groups())
        longer = float(re.match(r"M?[\d.]+x([\d.]+)", now).group(1)) - length
        r = {3.0: 3.0, 2.0: 1.9, 2.2: 1.9}[thread] if "countersunk" in was else {3.0: 2.3, 2.0: 1.5}[thread]
        close = {n: t for n, _, t in near(o, d)}
        # In most the head sits in the piece that skin.json names first; three are screwed from the other side.
        holder = {"wing": "trunk_back", "head": "head_roll_mount", "bill": "head_top"}.get(s["name"].split(",")[0], s["pieces"][0])
        seat = min(bodies(close[holder], o, d, r), key=lambda b: abs(b[0]) if b[1] < 6 else 99)[0]
        tip, holds, spare, into = seat + length, None, None, ""
        if s["into"].startswith("case"):
            into, ends = next((n, b) for n, b in ((n, bodies(t, o, d, 1.5)) for n, t in close.items() if n.endswith("_sheet")) if b)
            holds, into = tip - ends[-1][1], f"case behind {into}"
            spare = CASE_HOLE - holds
        elif s["into"].startswith("disc"):
            holds, into = tip - bodies(close[holder], o, d, 2.25)[-1][1], "disc"
        else:
            wide, narrow = (2.25, 1.85) if "insert" in s["into"] else (1.5, 0.65)
            for n, t in close.items():
                for a, b in bodies(t, o, d, wide):
                    if n == holder or b < seat + 1 or b - a < 3 or any(x < a + 1 < y for x, y in bodies(t, o, d, narrow)):
                        continue
                    floor = [x for x, _ in bodies(t, o, d, 0) if x > a + 1]
                    holds, into = tip - a, f"insert in {n}" if wide > 2 else n
                    spare = min(floor) - tip if floor else None
        place = re.sub(r", x -\d+| \d$", "", re.sub(r"\b(left|right)\b", "*", s["name"]))
        if place.startswith("wing"):
            place += ", ahead" if s["name"].endswith("1") else ", behind"
        same = now == was

        def tell(v):
            return "-" if v is None else f"{v + 0.0:.1f}".replace("-0.0", "0.0")
        key = (place, re.sub(r"_(left|right)$", "", into), was, tell(holds), tell(spare),
               "" if same else now, "" if same else tell(holds + longer), "" if same else tell(None if spare is None else spare - longer))
        rows[key] = rows.get(key, 0) + 1
    table(["screws", "place", "into", "size in the files", "holds", "spare", "size now", "holds", "spare"], [(n, *key) for key, n in rows.items()])

    # Heads of the frame screws: the seat is the floor of the recess; above it stands whatever other print is nearest.
    print("### How high the heads of the frame may be\n")
    print("Free height above the seat of the head up to the next print, over the whole width of the head, in the standing duck with its shells on. More than 4 mm is left out.\n")
    low = OrderedDict()
    for part in frame["prints"]:
        tri = files[part["name"]]
        for s in part.get("screws", []):
            m3 = s["kind"] == "M3"
            for p in (np.array(q, float) for q in s["at_in_file"]):
                d = way_of(tri, p)
                seat = nearest(bodies(tri, p, d, 2.3 if m3 else 1.5))
                for where in part["at"]:
                    m = np.array(where["standing"]["matrix"], float)
                    for way, z in ((1, seat[1]), (-1, seat[0])):
                        o, out = m[:, :3] @ (p + d * z) + m[:, 3], m[:, :3] @ (d * way)
                        best = (99.0, "")
                        for n, link, t in near(o, out, back=0, ahead=6):
                            if (n, link) == (part["name"], where["link"]):
                                continue
                            for r in (0, 1.4, 2.2, 2.85) if m3 else (0, 1.0, 1.9):
                                for q in around(o, out, r, 12):
                                    hit = hits(t, q, out)
                                    hit = hit[hit > 0.02]
                                    if len(hit) and hit[0] < best[0]:
                                        best = (float(hit[0]), n)
                        # The other end of the hole looks at what the screw goes into: a spacer, or the bottom under the top of the trunk.
                        if best[1] in ("leg_spacer", "trunk_bottom") or best[0] > 4:
                            continue
                        key = (part["name"], where["link"], frame_name(s["kind"], s["length_mm"]), best[1])
                        old = low.get(key, (0, 99.0))
                        low[key] = (old[0] + 1, min(old[1], best[0]))
    table(["screws", "part", "on", "size", "free height", "up to"], [(n, *key[:3], f"{h:.2f}", key[3]) for key, (n, h) in low.items()])

    print("### How wide the recesses for the heads are\n")
    wide = OrderedDict()
    for part in frame["prints"]:
        tri = files[part["name"]]
        for s in part.get("screws", []):
            if s["kind"] != "M3" or not s["head_recess_mm"]:
                continue
            for p in (np.array(q, float) for q in s["at_in_file"]):
                d = way_of(tri, p)
                a, b = nearest(bodies(tri, p, d, 2.3))
                # 0.4 above the floor on both sides; the side of the head is the one with a wall round it.
                got = 0.0
                for z in (a - 0.4, b + 0.4):
                    r = 0.0
                    for r2 in np.arange(2.3, 4.0, 0.05):
                        if any((np.searchsorted(hits(tri, q, d), z) % 2) for q in around(p, d, r2, 24)):
                            break
                        r = r2
                    if 0 < r < 3.9:
                        got = max(got, 2 * r)
                key = (part["name"], frame_name(s["kind"], s["length_mm"]), s["head_recess_mm"])
                n, lo = wide.get(key, (0, 99.0))
                wide[key] = (n + part["count"], min(lo, got))
    table(["screws", "part", "size", "frame.json says", "free all round, at least"], [(n, *key, f"{lo:.1f}") for key, (n, lo) in wide.items()])


def main(args):
    if not args or args[0].startswith("-"):
        raise SystemExit(__doc__)
    root = Path(args[0])
    plan = root / "plan/duck"
    frame = json.loads(text(plan / "frame/frame.json"))
    skin = json.loads(text(plan / "skin/skin.json"))
    inside = json.loads(text(plan / "inside/inside.json"))
    skin_readme = text(plan / "skin/README.md")
    wrong = []

    def same(what, a, b):
        def short(v):
            if isinstance(v, Counter):
                return f"{sum(v.values())} in {len(v)} sizes"
            return str(v)
        if a == b:
            print(f"- {what}: {short(a)}, they agree")
        else:
            wrong.append(what)
            shown = [dict(sorted(v.items())) if isinstance(v, Counter) else v for v in (a, b)]
            print(f"- {what}: **they differ**, {shown[0]} and {shown[1]}")

    print("### Frame, per printed part (frame.json, `prints`)\n")
    by_size, rows = Counter(), []
    for part, copies, name, each, into in frame_screws(frame):
        by_size[name] += copies * each
        rows.append((part, copies, name, each, copies * each, into))
    table(["part", "copies", "screw", "for each", "in all", "into"], rows)
    printed_sum = sum(by_size.values())
    own = frame_own_sum(frame)
    ours = own - by_size
    carrier = Counter({k: v for k, v in own.items() if k.endswith(" button")})
    print("Keel and gate have no `screws` of their own; frame.json names their button heads in its sums: " + ", ".join(f"{n} {k}" for k, n in sorted(carrier.items(), key=lambda q: size_order(q[0]))) + ".\n")

    print("### Shells, per piece (skin.json, `screws`)\n")
    shells, rows = Counter(), OrderedDict()
    for s in skin["screws"]:
        name = shell_name(s["screw"])
        shells[name] += 1
        key = (re.sub(r"_(left|right)$", "", s["pieces"][0]), name, re.sub(r"_(left|right)\b", "", s["into"].split(",")[0].split(";")[0]))
        rows[key] = rows.get(key, 0) + 1
    table(["piece", "screw", "in all", "into"], [(p, name, n, into) for (p, name, into), n in rows.items()])

    print("### By size\n")
    rows = []
    for name in sorted(set(own) | set(shells), key=size_order):
        rows.append((name, own.get(name, "") or "", shells.get(name, "") or "", own[name] + shells[name]))
    rows.append(("**all**", sum(own.values()), sum(shells.values()), sum(own.values()) + sum(shells.values())))
    table(["screw", "frame", "shells", "in all"], rows)

    inserts = [(p["name"], p["count"] * i["count_each"]) for p in frame["prints"] for i in p.get("inserts", [])]
    inserts += [(n, p["inserts_M3"]) for n, p in skin["pieces"].items() if p.get("inserts_M3")]
    together = OrderedDict()
    for name, n in inserts:
        together[name] = together.get(name, 0) + n
    frame_inserts = sum(p["count"] * i["count_each"] for p in frame["prints"] for i in p.get("inserts", []))
    skin_inserts = sum(p.get("inserts_M3") or 0 for p in skin["pieces"].values())
    print("Threaded inserts M3 from the parts: " + ", ".join(f"{name} {n}" for name, n in together.items()) + f"; {frame_inserts} in the frame and {skin_inserts} in the shells.")
    print("Bought besides (frame.json): " + ", ".join(f"{n} x {what}" for what, n in frame["bought"].items()) + ".\n")

    print("### Do the files agree\n")
    words, words_inserts = shells_in_words(skin_readme)
    same("screws of the `prints` in frame.json, and the sums it states without keel and gate", by_size, own - carrier)
    same("screws of the shells in skin.json and in their README", shells, words)
    same("inserts of the shells in skin.json and in their README", skin_inserts, words_inserts)
    feet = sum(1 for s in skin["screws"] if s["name"].startswith("foot"))
    steps = [s["screws"] for s in inside["order_of_assembly"]]
    same("screws in the steps of inside.json, and those of the frame with the 16 of the feet", sum(steps), sum(own.values()) + feet)
    in_words = [int(n) for n in re.findall(r"\((\d+) screws\)", text(plan / "inside/README.md"))]
    same("screws in the steps of plan/duck/inside/README.md, and in inside.json", sum(in_words), sum(steps))
    said = re.search(r"each of the (\d+) screws", text(plan / "frame/README.md"))
    if said:
        same("screws in plan/duck/frame/README.md, and in the steps", int(said.group(1)), sum(steps))
    bought = next(n for what, n in frame["bought"].items() if "insert" in what)
    listed = sum(n for name, n in together.items() if name in {p["name"] for p in frame["prints"]})
    same("inserts that frame.json says to buy, and those of its parts with the 6 of the keel and the 4 of the gate", bought, listed + 10)
    said = re.search(r"frame\.json has (\d+) screws", text(root / "examples/duck/README.md"))
    if said:
        same("screws of frame.json as examples/duck/README.md counts them, and in frame.json", int(said.group(1)), sum(own.values()))
    print()

    print("### Two screws for one hole\n")
    print("A shell screw that runs through the hole of a frame screw takes its place; the frame screw is left over when the shells are on.\n")
    pairs = Counter()
    for a, size, name, part, _ in shared_holes(frame, skin):
        place = re.sub(r", (?:x -\d+|behind|ahead)$| \d$", "", re.sub(r"\b(left|right)\b", "*", a))
        pairs[place, size, name, part] += 1
    table(["shell screw", "size", "in place of", "of", "how many"], [(*k, n) for k, n in sorted(pairs.items())])
    over = Counter()
    for (_, _, name, _), n in pairs.items():
        over[name] += n
    print("Left over in the end: " + ", ".join(f"{n} {name}" for name, n in sorted(over.items(), key=lambda q: size_order(q[0]))) + ".\n")

    print("### What has changed since\n")
    need = own + shells
    moved = Counter((shell_name(s["screw"]), shell_now(s)) for s in skin["screws"])
    rows = []
    for (was, now), n in moved.items():
        if was != now:
            need[was] -= n
            need[now] += n
            rows.append((n, was, now, "shells"))
    for part, copies, name, each, _ in frame_screws(frame):
        there, now = FEWER.get((part, name), (0, 0))
        if there and each == there:
            need[name] -= copies * (there - now)
            rows.append((copies * (there - now), name, "none", part))
    table(["screws", "in the files", "now", "of"], rows)

    print("### To buy\n")
    buy = Counter()
    for name, n in need.items():
        plain = name.replace(" button", "")
        head = "" if "countersunk" in name or "tapping" in name else (" cylinder head" if plain in CYLINDER else " button head")
        buy[plain + head] += n
    rows = [(name, n) for name, n in sorted(buy.items(), key=lambda q: size_order(q[0])) if n]
    rows.append(("**all**", sum(buy.values())))
    table(["screw", "pieces"], rows)
    print(f"Inserts M3 for holes of 4.0 mm: {bought + skin_inserts}.\n")

    if "--holes" in args[1:]:
        measure(root, frame, skin)
    if printed_sum + sum(carrier.values()) != sum(own.values()):
        wrong.append("sum of the frame")
    print("The files differ in: " + "; ".join(wrong) + "." if wrong else "All comparisons agree.")


if __name__ == "__main__":
    main(sys.argv[1:])
