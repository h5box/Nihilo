"""Two cameras of a machine, one beside a lever and one on it. What stands where in their pictures is compared with a pinhole, computed here."""

import math
import sys
import time
from pathlib import Path

from guest import Guest, save

brain = Guest(sys.argv[1])
MODE, WIDE, HIGH = 1, 1280, 720
FOCUS = WIDE / 2 / math.tan(math.radians(66 / 2))

cameras = brain.hello["cameras"]
assert {name: c["on"] for name, c in cameras.items()} == {"aside": "stand", "aboard": "arm"}, cameras
assert [m["size"] for m in cameras["aside"]["modes"]] == [[1920, 1080], [WIDE, HIGH]] and cameras["aside"]["modes"][MODE]["rate"] == 100
assert abs(cameras["aside"]["modes"][MODE]["focus"] - FOCUS) < 1e-9, cameras
assert brain.refused(do="sees", of=["pivot"])[0] == "T013"
assert brain.refused(do="sees", of=["aside"], mode=2)[0] == brain.refused(do="sees", of=["aside"], one_in=0)[0] == "T016"
assert brain.refused(do="sees", of=[])[0] == "T016"

brain.ask(do="play", scenario="falls")
brain.ask(do="rows", of=["angle pivot"], every=0.005)
sees = brain.ask(do="sees", of=["aside", "aboard"], mode=MODE, one_in=10)
assert sees["columns"] == ["aside", "aboard"], sees
for i in range(1, 11):
    # A step to the moment of a picture has it before its answer.
    brain.ask(do="step", seconds=0.1)
    assert len(brain.seen) == 2 * (i + 1), (i, len(brain.seen))
first = brain.seen
assert [(which, i) for which, i, *_ in first] == [(sees["rows"], i) for _ in range(11) for i in range(2)]
assert all(abs(p[2] - k // 2 * 0.1) < 1e-6 and p[3:6] == (3, WIDE, HIGH) for k, p in enumerate(first)), [p[2:6] for p in first]


def turned(p, angle):
    """About y, as the lever."""
    x, y, z = p
    s, c = math.sin(angle), math.cos(angle)
    return c * x + s * z, y, c * z - s * x


def on_picture(p):
    """x, y from the upper left corner of what is `p` to the right, up and ahead of the glass."""
    right, up, ahead = p
    return WIDE / 2 + FOCUS * right / ahead, HIGH / 2 - FOCUS * up / ahead


def hull(points):
    """Of a few points, in order."""
    points = sorted(points)
    out = []
    for way in (points, points[::-1]):
        side = []
        for p in way:
            while len(side) > 1 and cross(side[-2], side[-1], p) <= 0:
                side.pop()
            side.append(p)
        out += side[:-1]
    return out


def cross(a, b, p):
    return (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])


def inside(polygon, p):
    """How many pixels within its nearest edge; less than 0 outside."""
    edges = zip(polygon, polygon[1:] + polygon[:1])
    return min(cross(a, b, p) / math.dist(a, b) for a, b in edges)


def box(x, y, z):
    return [(a, b, c) for a in x for b in y for c in z]


def is_solid(pixels, x, y):
    """Behind everything is a grey that is the same all along a row, and in every picture; at the left edge of the first one nothing hides it, above its middle."""
    at, sky = 3 * (y * WIDE + x), 3 * y * WIDE
    return max(abs(a - b) for a, b in zip(pixels[at : at + 3], first[0][-1][sky : sky + 3])) > 12


def compared(pixels, bodies, leans, others=()):
    """Every fifth pixel of the upper half above the horizon against the outlines of bodies; `others` hide some of it. How many lie on a body. `leans`: the camera, to its
    right."""
    hulls, hidden = [hull([on_picture(p) for p in b]) for b in bodies], [hull([on_picture(p) for p in b]) for b in others]
    count = 0
    for y in range(0, HIGH // 2 - 5, 5):
        for x in range(0, WIDE, 5):
            p = (x + 0.5, y + 0.5)
            if (HIGH / 2 - p[1]) * math.cos(leans) - (p[0] - WIDE / 2) * math.sin(leans) < 5 or any(inside(h, p) > -2 for h in hidden):
                continue
            deep = max(inside(h, p) for h in hulls)
            if abs(deep) < 1.5:
                continue
            assert is_solid(pixels, x, y) == (deep > 0), (x, y, deep, pixels[3 * (y * WIDE + x) :][:3])
            count += deep > 0
    return count


GLASS = 6.98, 2.469  # above the middle of its board, and beside it, as its package says
if len(sys.argv) > 2:
    Path(sys.argv[2]).write_bytes(b"".join(b"P6 1280 720 255\n" + p[6] for p in first[:8]))
angles = {round(t, 3): v[0] for _, t, v in brain.rows}
# Behind the lever: the board at its tip, and the other camera, whose size nobody has told.
REST = [box((-10, 10), (6, 24), (155, 205)), box((-30, 30), (6, 16), (70, 130))]
# It hangs in the world and is no link of the machine.
SHELF = box((-400, -200), (485, 515), (300, 320))
counts = []
for which, i, seconds, _, _, _, pixels in first[2:]:
    angle = angles[round(seconds, 3)]
    if i == 0:
        # It stands at (0, -500, 160) and looks along +y. Upwards from the horizon, for below is the ground.
        ahead = lambda p: (p[0], p[2] + 60 - (160 - GLASS[1]), p[1] + 500 - GLASS[0])
        arm = [ahead(turned(p, angle)) for p in box((-10, 10), (-6, 6), (0, 200))]
        rest = [[ahead(turned(p, angle)) for p in b] for b in REST]
        post = [ahead((x, y, z - 60)) for x, y, z in box((280, 320), (480, 520), (0, 800))]
        shelf = [ahead((x, y, z - 60)) for x, y, z in SHELF]
        counts.append(compared(pixels, [arm, post, shelf], 0, rest))
    else:
        # It rides on the lever, 100 mm up, and looks along +y at the post, which leans as much as the lever does.
        def ahead(p):
            x, y, z = turned(p, -angle)
            return x, z - (100 - GLASS[1]), y - 6 - GLASS[0]

        post = [ahead((x, y, z - 60)) for x, y, z in box((280, 320), (480, 520), (0, 800))]
        shelf = [ahead((x, y, z - 60)) for x, y, z in SHELF]
        counts.append(compared(pixels, [post, shelf], angle))
print(counts)
assert all(n > 100 for n in counts[::2]) and sum(n > 100 for n in counts[1::2]) >= 3, counts
assert angles[1.0] - angles[0.1] > math.radians(20), "it has not moved"

# The same once more has the same bytes.
brain.seen = []
brain.ask(do="play", scenario="falls")
for _ in range(10):
    brain.ask(do="step", seconds=0.1)
assert [p[2:] for p in brain.seen] == [p[2:] for p in first]

# Whoever moves a camera sees that in the next picture, and no time has gone by unseen.
main = Path("hw/main.nhl")
brain.ask(do="listen")
brain.seen = []
save(main, main.read_text().replace("at 0mm -500mm 160mm", "at 40mm -500mm 160mm"))
brain.wait("new", 60)
brain.ask(do="step", seconds=0.05)
which, i, seconds, *_, pixels = brain.seen[0]
assert i == 0 and abs(seconds - 1.0) < 1e-6, brain.seen[0][:4]
ahead = lambda p: (p[0] - 40, p[2] + 60 - (160 - GLASS[1]), p[1] + 500 - GLASS[0])
arm = [ahead(turned(p, angles[1.0])) for p in box((-10, 10), (-6, 6), (0, 200))]
rest = [[ahead(turned(p, angles[1.0])) for p in b] for b in REST]
post = [ahead((x, y, z - 60)) for x, y, z in box((280, 320), (480, 520), (0, 800))]
assert compared(pixels, [arm, post, [ahead((x, y, z - 60)) for x, y, z in SHELF]], 0, rest) > 100

began = time.monotonic()
brain.ask(do="step", seconds=1)
print(f"{(time.monotonic() - began) / 20:.3f} s for a picture of {WIDE} x {HIGH} and 0.05 s of the machine")
brain.ask(do="stop", rows=sees["rows"])

# Time stands still for somebody who fetches no picture, but not for ever: he is told, and remains.
idle = Guest(sys.argv[1], max_queue=1, ping_interval=None)
number = idle.ask(do="sees", of=["aside"], mode=MODE, one_in=5)["rows"]
began = time.monotonic()
brain.ask(do="step", seconds=1)
waited = time.monotonic() - began
assert 5 < waited < 60, waited
ended = idle.wait("ended", 60)
assert ended["rows"] == number and "fetched" in ended["why"], ended
assert 0 < len(idle.seen) < 21, len(idle.seen)
assert idle.ask(do="step", seconds=0)["seconds"] == brain.ask(do="step", seconds=0)["seconds"]
# He may ask again, and whoever fetches them gets them all.
idle.seen = []
idle.ask(do="sees", of=["aside"], mode=MODE, one_in=50)
request = brain.send(do="step", seconds=1)
while len(idle.seen) < 3:
    assert idle.take(60) is None
brain.answer(request)
print(f"{waited:.1f} s for somebody who fetches nothing")
