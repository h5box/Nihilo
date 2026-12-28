"""Shell, tray, foot, button and lights: what holds the tube and what a hand touches. Axes of the machine, millimetres."""
import numpy as np
from manifold3d import CrossSection, Manifold

import skin
from size import *
from surface import fewer, level, ramp, slope, smax, solid
from tube import arc, catches, pipe, turned

BORDER = 1.2  # what the foot shows of itself where it meets the shell
CONE = 5.0  # head of a screw M2.5, countersunk


def back(z):
    """Where the skin is behind, at x = 0."""
    lo, hi = INLET - 1, 0.0
    for _ in range(40):
        y = (lo + hi) / 2
        lo, hi = (lo, y) if skin.outside(0.0, y, z) < 0 else (y, hi)
    return hi


def block(x0, x1, y0, y1, z0, z1):
    return Manifold.cube([x1 - x0, y1 - y0, z1 - z0]).translate([x0, y0, z0])


def up(cs, z0, z1):
    return Manifold.extrude(cs, z1 - z0).translate([0, 0, z0])


def through(cs, y0, y1):
    """A form drawn in x and z, seen from behind, from y0 to y1."""
    return Manifold.extrude(cs, y1 - y0).rotate([90, 0, 0]).translate([0, y1, 0])


def pill(r, length, x=0.0, y=0.0):
    ends = CrossSection.circle(r, 64).translate([-length / 2, 0]) + CrossSection.circle(r, 64).translate([length / 2, 0])
    return ends.hull().translate([x, y])


def layer(inset, z0, z1, like=None, n=160):
    """All that lies `inset` or more behind the skin, between two heights of the handle; or upright, everywhere as wide as at the
    height `like`."""
    a = np.arange(n) * 2 * np.pi / n
    z = np.linspace(z0, z1, max(2, int(np.ceil((z1 - z0) / 2.5)) + 1))
    zz, aa = np.meshgrid(z, a, indexing="ij")
    lo, hi = 0 * aa, 0 * aa + 40
    for _ in range(40):
        r = (lo + hi) / 2
        ok = skin.outside(r * np.cos(aa), r * np.sin(aa), zz if like is None else like) + inset < 0
        lo, hi = np.where(ok, r, lo), np.where(ok, hi, r)
    ring = np.stack([lo * np.cos(aa), lo * np.sin(aa), zz], -1).reshape(-1, 3)
    j, k, last = np.arange(n), np.roll(np.arange(n), -1), (len(z) - 1) * n
    side = [np.concatenate([np.c_[j, k, j + n], np.c_[k, k + n, j + n]]) + i for i in range(0, last, n)]
    caps = [np.c_[k, j, 0 * j + last + n], np.c_[j + last, k + last, 0 * j + last + n + 1]]
    return solid(np.concatenate([ring, [[0, 0, z0], [0, 0, z1]]]), np.concatenate(side + caps))


def screw_way(r, z0, z1):
    return sum((Manifold.cylinder(z1 - z0, r, quality=48).translate([x, y, z0]) for x, y in SCREWS), Manifold())


def bosses(grow, z0, z1):
    """Where the screws of the foot find their thread: between the cells, grown together with the wall."""
    out = Manifold()
    for x, y in SCREWS:
        c = CrossSection.circle(2.6 + grow, 48).translate([x, y])
        out += up((c + c.translate([np.sign(x) * 2.25, 1.3])).hull(), z0, z1)
    return out


# --------------------------------------------------------------------------------------------------------------- button

TILT = slope(skin.outside, np.array([[0.0, back(BUTTON), BUTTON]]))[0]
TILT = TILT / np.linalg.norm(TILT)


def pressed(m):
    """From the axes of the button, out of the shell along its third, to those of the machine."""
    _, ny, nz = TILT
    return m.transform([[1, 0, 0, 0], [0, nz, ny, back(BUTTON)], [0, -ny, nz, BUTTON]])


def button():
    """An orange disc, a little hollow, so that a thumb finds it. Its rim lies between ring and shell: it can go in by 0.5 mm and
    not come out. Its stem ends 0.1 mm in front of the switch, with a slope below: solder joints of the board pass it when the tray
    goes in, and one that stands too high lifts the button instead of catching."""
    hollow = [(r, -0.25 + 0.75 * (r / 5.9) ** 2) for r in np.linspace(0, 5.6, 16)]
    m = turned(hollow + arc(5.9, 0.1, 0.4, 80, 0, 6) + [(6.3, -0.75), (7.1, -0.75), (7.1, -1.75), (5.0, -1.75), (2.0, -4.6), (2.0, -9), (0, -9)], 128)
    end = SLIM_AT[1] - 1.6
    slope = block(-3, 3, 0, 3, -2.3, 3).rotate([-28, 0, 0]).translate([0, end, BUTTON - 0.9])
    return pressed(m) - block(-9, 9, end, 0, BUTTON - 12, BUTTON + 12) - slope


def ring():
    return pressed(turned([(6.55, -0.55), (6.55, 0.25), *arc(6.85, 0.15, 0.3, 170, 90, 5), *arc(8.0, 0.1, 0.35, 90, 0, 6), (8.35, -2.25), (7.35, -2.25), (7.35, -0.55)], 128))


# --------------------------------------------------------------------------------------------------------------- lights

SEAT = back(LIGHTS + 2.3) + 2.2  # the dark strip ends here, the clear piece begins


def lamps(r, y0, y1):
    return sum((through(CrossSection.circle(r, 32).translate([PITCH * i, LIGHTS]), y0, y1) for i in range(-2, 3)), Manifold())


def strip(skin_body):
    """The dark strip with five holes; its face is the skin itself."""
    return (through(pill(2.15, 14.2, 0, LIGHTS), INLET - 5, SEAT) ^ skin_body) - lamps(1.0, INLET - 5, 0)


def lights(skin_body):
    """One clear piece: five rods that bring the light of the board to the strip."""
    out = lamps(0.92, INLET - 5, SEAT + 0.5) ^ skin_body.translate([0, 0.1, 0])
    return out + through(pill(1.3, 14.2, 0, LIGHTS), SEAT + 0.05, SEAT + 1.6) + lamps(1.15, SEAT + 1, SLIM_AT[1] - 0.95)


# ---------------------------------------------------------------------------------------------------------------- shell

def cuts():
    """Where the skin is going to be cut, as fields: around the button, the lights and the guard."""
    at = np.array([0.0, back(BUTTON), BUTTON])

    def button(x, y, z):
        d = np.stack([x, y, z], 1) - at
        h = d @ TILT
        return np.where(np.abs(h) < 6, np.linalg.norm(d - h[:, None] * TILT, axis=1) - 8.45, 9.0)

    return [button, lambda x, y, z: np.where(y < 0, np.hypot(np.maximum(np.abs(x) - 7.1, 0), z - LIGHTS) - 2.25, 9.0),
            lambda x, y, z: np.where(y < INLET + 4, np.hypot(x, z - AXIS) - 29.85, 9.0)]


def room(x, y, z):
    """What is empty in the shell: a wall behind the skin, except for a ring at the inlet, which holds the stator and the guard, and
    for the outlet, in front of which it is full. Below, the wires need room up to the end of the lowest vane."""
    u, r = y - INLET, np.hypot(x, z - AXIS)
    inlet = np.maximum(r - 30.6, u - 10.5)
    wires = 4.4 * (1 - ramp(np.abs(x), 5, 9)) * (1 - ramp(z, AXIS - 25, AXIS - 10))
    return smax(smax(skin.hollow(x, y, z), -inlet, 3), u - 46 - wires, 3)


def shell(body):
    u = LIP - INLET
    m = body - fewer(level(room, (-34, INLET, FOOT - 4), (34, LIP, AXIS + 34), 2.6), 6000)
    inner = pressed(turned([(0, -3.3), (10.2, -3.3), (12.6, 2), (0, 2)], 96))  # where the button moves the wall is thicker
    seat = through(pill(4.0, 14.2, 0, LIGHTS), INLET, SEAT + 1.5)
    boss = bosses(0, FOOT + GAP, 16.5) + sum((Manifold.cylinder(2.0, 2.6, 0.9, quality=48).translate([x, y, 16.5]) for x, y in SCREWS), Manifold())
    m += (inner + seat + boss) ^ body
    m -= pressed(turned([(0, -9), (5.7, -9), (5.7, -2.3), (8.45, -2.3), (8.45, 5), (0, 5)], 128))
    m -= through(pill(2.25, 14.2, 0, LIGHTS), INLET - 5, SEAT + 0.02) + through(pill(1.45, 14.2, 0, LIGHTS), INLET - 5, 0)
    m -= screw_way(1.02, FOOT, 15.6)
    m -= placed(turned([(0, -5), (29.85, -5), (29.85, 2.85), (ROOM, 2.85), (ROOM, END + 0.1), (BORE, END + 0.1), (BORE, u - 4.7), (TUBE + 0.1, u - 4.7),
                        (TUBE + 0.1, u + 5), (0, u + 5)]) + catches())
    key = pipe(BORE + 0.05, ROOM + 1, END - 2.7, END + 0.2) ^ Manifold.cube([3.7, 6, 9], True).translate([0, TUBE, END])
    return m + placed(key)


# ----------------------------------------------------------------------------------------------------------------- tray

FLOOR = 2.2, 3.8  # of the tray


def slim(grow, y0, y1):
    """The board in the handle, or the room for it."""
    w, h, r = SLIM
    cs = CrossSection.square([w - 2 * r, h - 2 * r]).offset(r + grow)
    return through(cs.translate([r - w / 2, r + SLIM_AT[0]]), y0, y1)


def tray():
    """Three cells stand in it, the board slides into its two rails from below. Shell and foot hold its rim between them; so nothing
    of the wires is where the foot comes."""
    m = layer(BORDER + 0.15, FOOT - 1.85, FOOT + GAP - 0.05, FOOT) + layer(3.6, FLOOR[0], FOOT, FOOT - 1.9) - layer(5.0, FLOOR[1], 9)
    m -= sum((Manifold.cylinder(9, 9.45, quality=128).translate([x, y, CELLS_AT]) for x, y in CELLS), Manifold())
    top = layer(skin.WALL + 0.45, CELLS_AT + CELL[1] + 0.7, 75.0) - layer(5.0, 60, 73.4)
    crown = layer(skin.WALL + 0.45, 74.0, 81.0) - layer(skin.WALL + 2.2, 70, 90)
    m += top + (crown ^ block(-8, 8, 5, 40, 70, 90))
    rail = block(9.0, 13.5, -19.4, -15.7, FLOOR[0], 105.6) + block(10.4, 13.5, -16, -12.5, 73.0, 105.6)
    m += (rail + rail.mirror([1, 0, 0])) ^ (layer(3.6, 0, FOOT - 1.5, FOOT - 1.9) + layer(skin.WALL + 0.35, FOOT - 1.6, 110))
    m += block(-10, 10, -18.4, -12.5, 104.2, 105.6) + block(-11, 11, -15.6, -12.5, 98.8, 105.6)
    # Walls between the tabs: below, one cell is by itself and two are joined; above, the other way round.
    centre = np.array([0.0, sum(c[1] for c in CELLS) / 3])
    valley = [np.array([np.sin(a), -np.cos(a)]) * 14.2 + centre for a in np.radians([0, 120, -120])]
    for ends, z0, z1 in ((valley[::2], FLOOR[0] + 1, CELLS_AT), (valley[1:], CELLS_AT + CELL[1] + 0.7, 74.0)):
        for e in ends:
            a, b = (CrossSection.circle(0.8, 24).translate(list(p)) for p in (centre, e))
            m += up((a + b).hull(), z0, z1)
    # The board, its parts, its wires.
    lo, hi = SLIM_AT[1] - 0.12, SLIM_AT[1] + SLIM_AT[2] + 0.1
    m -= slim(0.12, lo, hi) + slim(0.12, lo, hi).translate([0, 0, -20])
    m -= block(-9.25, 9.25, -30, lo + 0.01, 7, 104.2) + block(-9.25, 9.25, -21.6, lo + 0.01, 0, 8) + block(-9, 9, hi - 0.01, -15.7, 0, 98.8)
    m -= block(-9, 9, -20, -10.5, 70.9, 80)
    return m - bosses(0.4, 70, 76) - screw_way(3.6, 0, FOOT - 1.85) - screw_way(1.5, 0, 9)


def foot():
    """Closes the handle. Two screws from below, a hole for the plug."""
    m = skin.foot() - layer(BORDER, FOOT - 1.9, 9, FOOT) - layer(3.4, FLOOR[0] - 0.1, 9, FOOT - 1.9)
    m += screw_way(3.4, 1, FOOT - 1.9)
    m -= up(pill(3.5, 5.8, 0, SLIM_AT[1] - 1.6), -1, 9) + block(-8.2, 8.2, SLIM_AT[1] - 0.2, SLIM_AT[1] + 1.2, SLIM_AT[0] - 0.05, 9)
    for x, y in SCREWS:
        m -= Manifold.cylinder(1.4, CONE / 2, 1.4, quality=48).translate([x, y, -0.05]) + Manifold.cylinder(9, 1.4, quality=48).translate([x, y, 0])
    return m


def cells():
    return [Manifold.cylinder(CELL[1], CELL[0], quality=96).translate([x, y, CELLS_AT]) for x, y in CELLS]
