"""The outside of the blower: a head that grows out of its neck. Only this file knows what it looks like; a look of another
kind needs another one. Everything inside asks it for two fields: `outside`, and `hollow`, the same a wall further in."""
import numpy as np

from size import AXIS, FOOT, GAP, INLET, LIP
from surface import level, polygon, ramp, rmax, smax, smin

SOFT = 32.0  # width of the transition from neck to head
WALL = 2.0


def tube(x, y, z):
    """A head that is widest in the middle and narrows to where it blows; rounded where it breathes in."""
    t = (y - INLET) / 73
    r = 31.4 - 1.6 * ramp(t, 0.25, 1.1) + np.maximum(np.sin(np.pi * np.clip(t, 0, 1) ** 0.85), 0) ** 2
    return rmax(np.hypot(x, z - AXIS) - r, INLET - y, 4.0)


def handle(x, y, z):
    """A soft triangle with its flat side to the thumb. Above the cells the neck goes back: a place for the first finger."""
    neck = ramp(z, 63, 106)
    belly = np.exp(-(((z - 44.5) / 28) ** 2))
    foot = 1 - ramp(z, 0, 15)
    wide = 9.7 - 1.0 * neck
    back = -10.8 - 3.0 * neck + 0.6 * belly
    front = 9.6 - 9.0 * neck
    d = polygon(x, y, [(-wide, back), (wide, back), (0 * z, front)])
    # Flat sides would look hollow: each is 1 mm higher in its middle.
    a = np.degrees(np.arctan2(y - back - 9, np.abs(x)))
    a = np.where(a > 24, (a - 24) / 66, np.where(a > -33, (24 - a) / 57, (a + 90) / 57))
    swell = np.cos(np.pi / 2 * a) ** 2
    return d - (12.45 - 3.6 * neck + 0.7 * belly + 1.2 * foot) - swell


def outside(x, y, z):
    grip = smax(handle(x, y, z), z - AXIS + 12, 16)
    return rmax(smin(tube(x, y, z), grip, SOFT), INLET - y, 4.0)


def hollow(x, y, z):
    return outside(x, y, z) + WALL


def fold(p):
    """Finer along y at the round edge of the inlet."""
    y = p[:, 1] - INLET
    return np.c_[p[:, 0], INLET + np.where(y < 0, 0.35 * y, np.where(y < 13, 0.35 * y + 0.025 * y * y, y - 4.225)), p[:, 2]]


def shell(cuts=()):
    """The outside as one full body, from the foot to the lip. `cuts`: see `level`."""
    ends = [lambda x, y, z: z - FOOT - GAP, lambda x, y, z: y - LIP]
    m = level(outside, (-36, INLET - 6, -4), (36, LIP + 14, AXIS + 36), 1.6, fold, [*ends, *cuts])
    return m.trim_by_plane([0, 0, 1], FOOT + GAP).trim_by_plane([0, -1, 0], -LIP)


def foot():
    """The full body of the foot, with a round edge below."""
    end = [lambda x, y, z: z - FOOT]
    m = level(lambda x, y, z: rmax(outside(x, y, z), -z, 2.4), (-26, -28, -1), (26, 28, FOOT + 5), 1.2, None, end)
    return m.trim_by_plane([0, 0, -1], -FOOT)
