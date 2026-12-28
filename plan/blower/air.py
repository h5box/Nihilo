"""Blades and vanes from triangles of velocity. The air comes without swirl; the wheel gives it the same work at every radius (a
free vortex); the vanes behind it take the swirl out again. Speed, power and axial speed are the first guess that all three
who build the blower count with: nobody has measured any of it. Axes of the tube, millimetres."""
import numpy as np

from size import BLADES, BORE, END, HUB, TIP, VANES
from surface import solid

SPEED = 25000 * np.pi / 30  # rad/s, against +u: a nut with a usual thread stays tight then
POWER = 55.0  # W, at the shaft
AXIAL = 30.0  # m/s
FLOW = 1.2 * AXIAL * np.pi * (BORE**2 - HUB**2) * 1e-6  # kg/s
WORK = POWER / FLOW  # J/kg


def angles(r):
    """At radius r, from the axis: how the air meets the blades, how it leaves them, how it meets the vanes."""
    u = SPEED * r * 1e-3
    swirl = WORK / u
    return np.arctan(u / AXIAL), np.arctan((u - swirl) / AXIAL), np.arctan(swirl / AXIAL)


def turned_further(into, out, gap):
    """The angle of the trailing edge that lets the air leave at `out`: it follows the blade not quite (Carter's rule, blades
    bent like a circle; gap: distance of the blades over their chord)."""
    m = (0.23 + np.degrees(np.abs(out)) / 500) * np.sqrt(gap)
    return into - (into - out) / (1 - m)


def naca(x):
    """Half the thickness of a NACA 00xx along its chord, as a share of the thickness."""
    return 5 * (0.2969 * np.sqrt(x) - 0.1260 * x - 0.3516 * x**2 + 0.2843 * x**3 - 0.1036 * x**4)


def oval(x):
    return np.sqrt(x * (1 - x))


def bend(into, out, x):
    """The middle line of a blade of length 1, and its angle, at the shares x of its length."""
    a = into + (out - into) * x
    way = np.stack([np.sin(a), np.cos(a)])
    return np.cumsum((way + np.roll(way, 1, 1)) / 2 * np.diff(x, prepend=0), 1), a


def blade(r, into, out, chord, thick, front, walls, form=naca, fillet=0.8, least=0.6, longer=0, n=24):
    """One blade from sections on cylinders of the radii r; angles from the axis, positive from x to y. Its thickness is that
    of `form`, never below `least`; next to the walls, two radii, it grows by a fillet, and its two edges, too, `longer` times it."""
    x = (1 - np.cos(np.linspace(0, np.pi, n))) / 2
    ends = np.minimum(1, np.sqrt(np.minimum(x, 1 - x) * 25))
    points = []
    for i, ri in enumerate(r):
        line, a = bend(into[i], out[i], x)
        h = np.clip(min(abs(ri - w) if w is not None else fillet for w in walls), 0, fillet)
        if walls[0] is not None and ri < walls[0] or walls[1] is not None and ri > walls[1]:
            h = 0
        more = fillet - np.sqrt(fillet**2 - (fillet - h) ** 2)
        line = line * (chord[i] + 2 * longer * more)
        half = np.maximum(form(x) * thick[i], least / 2 * ends) + more * ends
        side = np.stack([np.cos(a), -np.sin(a)]) * half
        loop = np.concatenate([(line + side).T, (line - side).T[-2:0:-1]])
        q = (loop[:, 0] - line[0, -1] / 2) / ri
        first = front[i] - line[1, -1] * longer * more / (chord[i] + 2 * longer * more)
        points.append(np.c_[ri * np.cos(q), ri * np.sin(q), first + loop[:, 1]])
    m = 2 * n - 2
    j = np.arange(m)
    k = (j + 1) % m
    t = [np.concatenate([np.c_[j, k, j + m], np.c_[k, k + m, j + m]]) + i * m for i in range(len(r) - 1)]
    a, b = j[: n - 1], j[1:n]
    cap = np.concatenate([np.c_[a, b, -a % m], np.c_[b, -b % m, -a % m]])
    cap = cap[(cap[:, 0] != cap[:, 1]) & (cap[:, 1] != cap[:, 2]) & (cap[:, 2] != cap[:, 0])]
    t = np.concatenate(t + [cap[:, ::-1], cap + (len(r) - 1) * m])
    p = np.concatenate(points)
    if np.einsum("ij,ij->", p[t[:, 0]], np.cross(p[t[:, 1]], p[t[:, 2]])) < 0:
        t = t[:, ::-1]
    return solid(p, t)


def around(m, n, start=0.0):
    out = m.rotate([0, 0, start])
    for i in range(1, n):
        out += m.rotate([0, 0, start + 360 * i / n])
    return out


def near_wall(wall, way, fillet=0.8):
    return wall + way * fillet * np.array([0, 0.12, 0.3, 0.6, 1.0])


def wheel():
    r = np.concatenate([[HUB - 0.7], near_wall(HUB, 1, 1.4), np.linspace(HUB + 2.2, TIP, 9)])
    into, out, _ = angles(r)
    chord = np.interp(r, [HUB, TIP], [12.0, 13.5])
    out = turned_further(into, out, 2 * np.pi * r / BLADES / chord)
    length = chord * (np.sin(into) - np.sin(out)) / (into - out)
    return around(blade(r, into, out, chord, np.interp(r, [HUB, TIP], [1.7, 0.9]), 22.9 - length / 2, (HUB, None), fillet=1.4, longer=1), BLADES)


FRONT = 34.5  # of the vanes; they end with the stator


def vane_angles(r):
    into = -angles(np.clip(r, HUB, BORE))[2]
    return into, turned_further(into, 0 * r, 2 * np.pi * r / VANES / 20)


def vane(thick=2.2, form=naca):
    r = np.concatenate([[HUB - 0.9], near_wall(HUB, 1), np.linspace(HUB + 1.8, BORE - 1.8, 6), near_wall(BORE, -1)[::-1], [BORE + 0.7]])
    into, out = vane_angles(r)
    chord = (END - FRONT) * (into - out) / (np.sin(into) - np.sin(out))
    return blade(r, into, out, chord, 0 * r + thick, 0 * r + FRONT, (HUB, BORE), form, least=0.8)
