"""What stands in the tube, in the order in which the air meets it. Axes of the tube, millimetres."""
import numpy as np
from manifold3d import CrossSection, Manifold

import air
from size import *


def outline(points):
    p = np.asarray(points, float)
    q = np.roll(p, -1, 0)
    return CrossSection([p if np.sum(p[:, 0] * q[:, 1] - q[:, 0] * p[:, 1]) > 0 else p[::-1]])


def turned(points, n=192, degrees=360.0):
    """Turned round the axis from an outline of radius and u."""
    return Manifold.revolve(outline(points), n, degrees)


def pipe(inner, outer, u0, u1, n=192):
    return turned([(inner, u0), (outer, u0), (outer, u1), (inner, u1)], n)


def rod(r, u0, u1, x=0.0, y=0.0, n=48):
    return Manifold.cylinder(u1 - u0, r, quality=n).translate([x, y, u0])


def sector(inner, outer, u0, u1, middle, wide):
    """A piece of a pipe, `wide` degrees of it."""
    return turned([(inner, u0), (outer, u0), (outer, u1), (inner, u1)], 192, wide).rotate([0, 0, middle - wide / 2])


def arc(x, u, r, start, stop, n=10):
    return [(x + r * np.cos(a), u + r * np.sin(a)) for a in np.radians(np.linspace(start, stop, n))]


# ------------------------------------------------------------------------------------------------ the guard at the inlet

ARMS, STEP, BAR = 9, 5.5, 0.85  # arms, distance from arm to arm, width of one: 4.65 mm lie open
LUGS = 30.0, 150.0, 270.0  # where it is caught once it is shut
SHUT = 30.0  # degrees that it is turned for that, with the clock for whoever looks at it: there angles grow with the clock
LATCH = 90.0  # a tongue that clicks behind an edge of the shell; a pin through the hole above it opens it


def arms(n=ARMS, bar=BAR, reach=TUBE):
    """Along involutes of one circle: so the gap between two arms is the same everywhere."""
    r0 = ARMS * STEP / (2 * np.pi)
    f = np.linspace(0, 1.03 * np.sqrt((reach / r0) ** 2 - 1), 72)
    middle = r0 * np.c_[np.cos(f) + f * np.sin(f), np.sin(f) - f * np.cos(f)]
    wide = bar + 0.6 * np.clip((13 - np.hypot(*middle.T)) / 4.6, 0, 1)  # near the middle a finger bends them most
    side = np.c_[-np.sin(f), np.cos(f)] * wide[:, None] / 2
    arm = outline(np.concatenate([middle - side, (middle + side)[::-1]]))
    return sum((arm.rotate(360 * i / n) for i in range(1, n)), arm)


def guard():
    back = FACE + 2.4
    ring = turned([(27.55, FACE + 0.35), (27.9, FACE), (29.3, FACE), (29.7, FACE + 0.4), (29.7, back), (TUBE, back), (TUBE, 7.1), (BORE, 7.1),
                   *[(27.55 - 1.05 * np.sin(a), 0.9 + 4.6 * (1 - np.cos(a)) + 0.3) for a in np.linspace(np.pi / 2, 0, 12)]])
    # Behind, the arms follow the spinner, 2 mm away: a finger must not press them against it, and what is deep is stiff.
    m = Manifold.extrude(arms() ^ CrossSection.circle(28.2, 192), 7.1 - FACE).translate([0, 0, FACE])
    m += rod(8.4, FACE, 7, n=128)
    bow = [(r, u - 2) for r, u in (oval(*BOW, a) for a in np.linspace(OPEN, 0.93, 14))]
    m -= turned([(0, 5.7), (6.2, 5.7), (6.2, bow[0][1]), *bow, (15, 9), (0, 9)])  # 2 mm from the nut, too
    m = m + ring - rod(8.15, FACE - 1, FACE + 0.8, n=128) - rod(4.0, 0, 9, n=64)
    for a in LUGS:
        m += sector(BORE + 0.5, TUBE + 0.7, 4.3, 5.9, a, 13)
    # The tongue: free along its upper and lower edge and at one end, where its nose stands out.
    m -= sector(BORE - 1, TUBE + 1, 3.0, 3.7, LATCH, 32) + sector(BORE - 1, TUBE + 1, 3.0, 8, LATCH - 15.5, 2) + sector(BORE - 1, BORE + 0.4, 3.0, 8, LATCH, 33)
    m += turned([(TUBE - 0.5, 4.0), (TUBE, 4.0), (TUBE + 0.6, 4.7), (TUBE + 0.6, 6.4), (TUBE - 0.5, 6.4)], 192, 5).rotate([0, 0, LATCH - 13.5])
    return m - rod(0.8, 0, 3.0, *(28.55 * np.array([np.cos(np.radians(LATCH - 11)), np.sin(np.radians(LATCH - 11))])), n=24)


def core():
    """The orange middle of the guard."""
    return turned([(0, FACE - 0.5), *arc(7.6, FACE, 0.5, -90, 0, 6), (8.1, FACE + 0.75), (3.92, FACE + 0.75), (3.92, FACE + 2.2), (0, FACE + 2.2)], 128)


def catches():
    """What the shell lacks for the guard: three ways in, each with a groove to turn into, and the edge for the tongue."""
    m = Manifold()
    for a in LUGS:
        m += sector(ROOM - 1, TUBE + 0.95, 2, 6.1, a - SHUT, 16) + sector(ROOM - 1, TUBE + 0.95, 4.1, 6.1, a - SHUT / 2, SHUT + 16)
    return m + sector(ROOM - 1, TUBE + 1.1, 2, 6.6, LATCH - 11, 6)


# ------------------------------------------------------------------------------------------------------- what turns

COLLAR = 14.9  # radius on which the spinner sits
BOW = HUB, 16.1, 7.0  # the spinner: its radius and end, and where its tip would be
OPEN = 0.56  # but in front it is open, behind the middle of the guard


def oval(r, base, tip, a):
    """The bow of the spinner."""
    return r * np.sin(a) ** 0.92, tip + (base - tip) * (1 - np.cos(a))


def spinner():
    """The bow, open in front, so that a key reaches the nut and the motor gets air."""
    out = [oval(*BOW, a) for a in np.linspace(OPEN, np.pi / 2, 26)]
    inside = [p for p in (oval(HUB - 1.5, 15.5, 8.5, a) for a in np.linspace(np.pi / 2, OPEN + 0.1, 24)) if p[1] < 13.4]
    return turned(out + [(COLLAR + 0.1, 16.1), (COLLAR + 0.1, 13.6), (inside[0][0], 13.6)] + inside)


def impeller():
    cup = turned([(HUB - 0.35, 16.25), (HUB, 16.6), (HUB, ROTOR), (HUB - 1.15, ROTOR), (HUB - 1.15, CROWN + 0.6), (HUB - 1.85, CROWN - 0.1), (6.9, CROWN - 0.1),
                  (6.9, CROWN), (2.55, CROWN), (2.55, CROWN - 4.6), (6.9, CROWN - 4.6), (7.6, 15.9), (COLLAR - 1.3, 15.9), (COLLAR - 1.3, 13.7), (COLLAR, 13.7),
                  (COLLAR, 16.25)])
    window = outline([(r * np.cos(a), r * np.sin(a)) for r, way in ((8.2, 1), (13.2, -1)) for a in way * np.radians(np.linspace(-23, 23, 24))])
    window = window.offset(-2.0).offset(2.0)  # a sharp corner would double the pull at it
    for i in range(5):
        cup -= Manifold.extrude(window.rotate(72 * i), 8).translate([0, 0, 12])
    return cup + air.wheel().trim_by_plane([0, 0, 1], 16.4)


def nut():
    """M5 with its ring of nylon, DIN 985, in front of a washer of 1 mm."""
    u = CROWN - 10.6
    m = Manifold.cylinder(5.0, 8 / np.sqrt(3), quality=6).translate([0, 0, u])
    return (m ^ turned([(0, u), (3.4, u), (4.0, u + 0.8), (5.2, u + 1.6), (5.2, u + 4.7), (4.1, u + 5), (0, u + 5)], 96)) - rod(2.51, 0, 20)


# ------------------------------------------------------------------------------------------- the motor, as others meet it

def bell():
    """What turns, with its shaft. The maker gives 29.97 mm across, 18.7 mm of height, 13.5 mm of shaft; the rest is a guess."""
    r, edge = 14.985, CROWN + 15.0
    m = turned([(0, SHAFT), (2.1, SHAFT), (2.5, SHAFT + 0.4), (2.5, CROWN), (r - 1.6, CROWN), (r, CROWN + 1.6), (r, edge), (r - 1.1, edge), (r - 1.1, CROWN + 3.2),
                (5.2, CROWN + 3.2), (5.2, CROWN + 4.5), (2.0, CROWN + 4.5), (2.0, BASE + 0.8), (0, BASE + 0.8)])
    for i in range(7):
        a = 360 * i / 7
        m -= sector(6.4, 12.4, CROWN - 1, CROWN + 4, a, 30)
    for u in (22.6, 24.4, 26.2):  # fine grooves, as the bells of such motors have them
        m -= pipe(r - 0.35, r + 1, u, u + 0.7)
    magnet = sector(r - 2.4, r - 1.1, CROWN + 3.6, edge - 0.2, 0, 21)
    return m + sum((magnet.rotate([0, 0, 360 * i / 14]) for i in range(1, 14)), magnet)


def windings():
    """Twelve teeth of iron with their copper."""
    u0, u1 = CROWN + 5.0, CROWN + 14.0
    tooth = Manifold.cube([5.6, 3.3, u1 - u0], True).translate([8.0, 0, (u0 + u1) / 2])
    for k in range(6):  # turns of wire
        tooth += Manifold.cube([0.62, 3.7, u1 - u0 + 0.5], True).translate([5.7 + 0.9 * k, 0, (u0 + u1) / 2])
    shoe = sector(10.4, 12.3, u0 + 0.8, u1 - 0.8, 0, 24)
    one = tooth + shoe
    return sum((one.rotate([0, 0, 30 * i]) for i in range(1, 12)), one) + pipe(3.7, 5.4, u0, u1, 96)


def base():
    """What stands still: foot with four threads M3 on 16 mm, tube of the bearings. The diameter of 26 mm and 3 mm of thread are guesses."""
    m = turned([(2.2, BASE), (13.0, BASE), (13.0, BASE - 1.8), (12.2, BASE - 2.6), (3.6, BASE - 2.6), (3.6, CROWN + 5.0), (2.2, CROWN + 5.0)])
    for i in range(4):
        m -= rod(1.25, BASE - 3, BASE + 1, 8 * np.cos(np.pi / 4 + i * np.pi / 2), 8 * np.sin(np.pi / 4 + i * np.pi / 2))
        m -= sector(6.0, 10.6, BASE - 5, BASE + 1, 90 * i, 38)
    return m


# ------------------------------------------------------------------------------------------------------- what stands still

POSTS = [(-11.8, 0.0), (11.8, 0.0), (0.0, 9.6)]


def stator():
    """Tube, eleven vanes, and the hub with the seat of the motor and three posts for its board. The lowest vane is thicker and
    hollow, for the wires. A thin ring halves the way of the air, so that no finger gets through to the wheel. It is printed on
    its end: there tube, ring, hub and vanes begin together."""
    seat = turned([(4.2, BASE), (HUB - 1, BASE), (HUB - 1, SEAT), (4.2, SEAT)])
    # Air comes through the cone, blows onto the board and leaves in front of the vanes. The wires of the motor take the upper window.
    for inner, outer, middle, wide in ((12.0, HUB, 90, 108), (12.0, HUB, 270, 80), (6.0, 10.6, 270, 38), (6.0, 9.2, 0, 38), (6.0, 9.2, 180, 38)):
        seat -= sector(inner, outer, BASE - 1, SEAT + 1, middle, wide)
    m = pipe(BORE, TUBE, 7.3, END) + seat
    m += turned([(HUB - 0.8, ROTOR + 0.6), (HUB, ROTOR + 0.9), (HUB, END), (HUB - 1.5, END), (HUB - 1.5, SEAT), (HUB - 0.8, BASE)])
    for i in range(4):
        x, y = 8 * np.cos(np.pi / 4 + i * np.pi / 2), 8 * np.sin(np.pi / 4 + i * np.pi / 2)
        m -= rod(1.65, 30, 50, x, y) + rod(3.0, SEAT - 1.4, 50, x, y)
    for x, y in POSTS:
        m += rod(2.2, SEAT - 1, BOARD, x, y)
    m += air.around(air.vane(), VANES, -90) + air.vane(6.2, air.oval).rotate([0, 0, -90])
    m += turned([(21.0, END), (21.0, 47.2), (21.2, 46.3), (21.5, 46.0), (21.8, 46.3), (22.0, 47.2), (22.0, END)])
    for x, y in POSTS:
        m -= rod(0.85, BOARD - 4.4, 50, x, y, 32)
    m -= sector(HUB - 2, HUB - 0.9, END - 2.5, END + 1, KEY, 9)
    return m - channel() - Manifold.cube([4.0, 4, 6.0], True).translate([0, TUBE, END])


def channel():
    """The way of the wires through the lowest vane, from the hub down through the tube, bent as the vane is: 3.4 mm wide, room for
    two wires of 0.75 mm2 behind each other and five thin ones."""
    u = np.linspace(41.2, 49.6, 15)
    half = np.interp(u, [41.2, 41.9, 47.5, 49.6], [1.0, 1.7, 1.7, 1.1])
    r = np.array([HUB - 2.2, HUB, 19.0, 21.5, 24.0, BORE, TUBE + 1.0])
    rows = []
    for ri, into, out in zip(r, *air.vane_angles(r)):
        side, along = air.bend(into, out, np.linspace(0, 1, 200))[0]
        k = (END - air.FRONT) / along[-1]
        middle = np.interp(u, air.FRONT + along * k, (side - side[-1] / 2) * k)
        rows.append([[(ri, m + s * h, z) for s in (-1, 1)] for m, h, z in zip(middle, half, u)])
    m = Manifold()
    for a, b in zip(rows, rows[1:]):
        for i in range(len(u) - 1):
            m += Manifold.hull_points(a[i] + a[i + 1] + b[i] + b[i + 1])
    return m.rotate([0, 0, -90])


KEY = 45.0  # where a tooth of the cone goes into the hub: its holes have to meet the parts of the board
JETS = 2.5, [(x, y) for x in (-5.9, 0.0, 5.9) for y in (-6.6, 2.2, 6.4)]  # the six transistors of the motor board and its three shunts


def tail():
    """The cone behind the hub. Out in the open the air is slower than between the vanes, so its pressure is higher there: some of
    it comes back in through nine slots near the tip, and nine holes in the front plate blow it onto what gets hot on the board."""
    def bow(x, r, tip):
        return tip + (r - tip) * (1 - x**1.75) ** 1.12

    x = np.linspace(0, 1, 48)
    long = LIP - INLET + 0.5 - END
    out = [(bow(q, HUB, 2.6), END + long * q) for q in x[:-1]] + [(2.6, END + long - 0.5), (2.1, END + long), (0, END + long)]
    inside = [(bow(q, HUB - 2.0, 0.6), END + (long - 2.2) * q) for q in x[::-1]]
    m = turned([(HUB - 2.8, END), (HUB - 2.8, END - 2.2), (HUB - 1.62, END - 2.2), (HUB - 1.62, END), *out, *[(0, inside[0][1])], *inside])
    m += rod(HUB - 2.5, END - 2.2, END - 1.2, n=128) + sector(HUB - 2.5, HUB - 1.1, END - 2.2, END + 0.5, KEY, 7)
    m -= sum((rod(JETS[0] / 2, END - 3, END, x, y) for x, y in JETS[1]), Manifold())
    slot = Manifold()
    at = np.linspace(0.40, 0.85, 16)
    for q0, q1 in zip(at, at[1:]):
        p = []
        for q in (q0, q1):
            wide = 0.75 * np.sin(np.pi * np.clip((q - at[0] + 0.015) / (at[-1] - at[0] + 0.03), 0, 1)) ** 0.35
            r = bow(q, HUB, 2.6)
            for rr in (max(r - 4, 1.2), r + 3):
                for side in (-wide, wide):
                    a = -0.9 * q + side / max(rr, 1.0)
                    p.append((rr * np.cos(a), rr * np.sin(a), END + long * q))
        slot += Manifold.hull_points(p)
    return m - air.around(slot, 9)


def lip():
    """The dark ring at the outlet, glued into the shell."""
    u = LIP - INLET
    return turned([(BORE, u - 4.6), (TUBE, u - 4.6), (TUBE, u), (29.35, u), (29.35, u + 2.1), (29.0, u + 2.5), (28.0, u + 2.5), (BORE, u + 0.4)])
