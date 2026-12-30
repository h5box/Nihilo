"""What one can put on: a bill that makes the air faster where dust is, and a soft cup for the valve of a storage bag."""
import numpy as np
from manifold3d import CrossSection, Manifold

from size import AXIS, INLET, LIP, placed
from surface import ramp, solid
from tube import arms, pipe, rod, sector, turned

# ---------------------------------------------------------------------------------------------------------------- the bill

START = LIP + 2.9  # in front of the ring of the outlet
LONG, ROUND = 50.0, 95.0  # its length in the middle, and the radius that its end nearly has, seen from above; about
WALL = 1.8
MOUTH = 31.0, 11.6  # half its width and height inside: 12 cm2


def ring(t, start, wide, high):
    """The skin of the bill at t, from 0 where it begins to 1 at its end, as points round the axis."""
    flat = ramp(t, 0, 0.92)
    a = start * (1 - 0.05 * np.sin(np.pi * min(t / 0.8, 1)) ** 2) + (wide - start) * ramp(t, 0.3, 1.1)
    b, n = start + (high - start) * flat, 2 + 0.7 * flat
    f = np.linspace(0, 2 * np.pi, 180, endpoint=False)
    c, s = np.cos(f), np.sin(f)
    r = (np.abs(c) ** n + np.abs(s) ** n) ** (-1 / n)
    x = wide * c * (np.abs(c) ** 2.7 + np.abs(s) ** 2.7) ** (-1 / 2.7)  # where this line ends
    return np.c_[a * r * c, START + t * (LONG - x * x / ROUND), AXIS - 8 * ramp(t, 0.05, 0.95) + 2 * ramp(t, 0.6, 1.2) + b * r * s]


def tube_of(rings):
    """A closed solid from rings of points, the last of which joins the first."""
    n, k = len(rings), len(rings[0])
    i, j = np.meshgrid(np.arange(n), np.arange(k), indexing="ij")
    a, b, c, d = i * k + j, i * k + (j + 1) % k, (i + 1) % n * k + (j + 1) % k, (i + 1) % n * k + j
    return solid(np.concatenate(rings), np.concatenate([np.stack([a, c, b], -1).reshape(-1, 3), np.stack([a, d, c], -1).reshape(-1, 3)]))


def bill():
    """Round where it begins, wide and flat where it ends, and held in the ring of the outlet by six tongues."""
    steps = np.linspace(0, 1, 40)
    out = [ring(t, 29.6, MOUTH[0] + WALL, MOUTH[1] + WALL) for t in steps]
    into = [ring(t, 24.9, *MOUTH) for t in steps]
    middle, half = (out[-1] + into[-1]) / 2, (out[-1] - into[-1]) / 2
    edge = [middle + half * np.cos(a) + [0, WALL / 2 * np.sin(a), 0] for a in np.linspace(0, np.pi, 9)[1:-1]]
    m = tube_of([*out, *edge, *into[::-1]])
    u = START - INLET
    hold = turned([(24.9, u + 1), (24.9, u - 14), (25.6, u - 14), (26.75, u - 12), (26.75, u - 10.5), (26.3, u - 8), (26.3, u - 2.6), (28.6, u + 0.2), (28.6, u + 1)])
    for i in range(6):
        hold -= sector(24, 28, u - 15, u - 3.2, 60 * i, 5)
    return m + placed(hold)


# ----------------------------------------------------------------------------------------------------------------- the cup

def cup(body):
    """Goes over the edge of the inlet, except below, where the neck begins. Three arms like those of the guard keep the film of the
    bag off it. `body` is the blower from outside."""
    f = np.linspace(0, 2 * np.pi, 192, endpoint=False)
    away = np.abs((np.degrees(f) + 90) % 360 - 180)  # degrees from the top
    deep = 9.5 * (1 - ramp(away, 80, 130)) - 0.3
    side = 33.2 + 1.2 * ramp(away, 30, 100)  # the head is wider there
    into = [(37.4, -20.6), (36.2, -18.9), (34.4, -16), (32.2, -11.5), (30.2, -6.5), (29, -2), (29, -0.3)]
    out = [(side, -1.5), (side - 0.3, -5), (33.8, -11), (36.2, -16), (38, -18.6), (38.6, -19.8), (38.4, -20.6)]
    sleeve = [(30, deep), (side - 0.4, deep), (side, deep - 0.5)]
    m = tube_of([np.c_[-r * np.cos(f), INLET + u + 0 * f, AXIS + r * np.sin(f)] for r, u in [*into, *sleeve, *out]])
    film = Manifold.extrude(arms(3, 1.6, 33) ^ CrossSection.circle(32, 192), 5).translate([0, 0, -9])
    m = m + placed(film + pipe(6.6, 8.4, -9, -4)) - placed(rod(29.9, -0.2, 3, n=192)) - body
    return max(m.decompose(), key=lambda p: p.volume())  # crumbs stay where it touches the edge of the inlet
