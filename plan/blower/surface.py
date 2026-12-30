"""Smooth surfaces from fields. Millimetres. A field is a function f(x, y, z) of arrays, negative inside; a mesh is
(points, triangles)."""
import fast_simplification
import numpy as np
import scipy.sparse as sp
from manifold3d import Manifold, Mesh


def smin(a, b, k):
    """Union with a transition of width k. Its curvature is continuous, so that a highlight runs across without a kink."""
    h = np.maximum(k - np.abs(a - b), 0) / k
    return np.minimum(a, b) - h**3 * k / 6


def smax(a, b, k):
    return -smin(-a, -b, k)


def rmax(a, b, r):
    """Section with an edge of radius r."""
    return np.minimum(-r, np.maximum(a, b)) + np.hypot(np.maximum(r + a, 0), np.maximum(r + b, 0))


def ramp(x, a, b):
    """From 0 at a to 1 at b, without a kink in slope or curvature."""
    t = np.clip((x - a) / (b - a), 0, 1)
    return t**3 * (t * (6 * t - 15) + 10)


def polygon(x, y, points):
    """Signed distance to a convex polygon, counterclockwise. Its corners may be arrays, one place for every point."""
    near, inside = np.inf, np.inf
    for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
        ex, ey = bx - ax, by - ay
        t = np.clip(((x - ax) * ex + (y - ay) * ey) / (ex * ex + ey * ey), 0, 1)
        near = np.minimum(near, np.hypot(x - ax - ex * t, y - ay - ey * t))
        inside = np.minimum(inside, ex * (y - ay) - ey * (x - ax))
    return np.where(inside > 0, -near, near)


def slope(f, p, e=0.02):
    return np.stack([(f(*(p + d).T) - f(*(p - d).T)) / (2 * e) for d in np.eye(3) * e], axis=1)


def settle(f, p, rounds=4):
    """Moves points onto the surface f = 0."""
    for _ in range(rounds):
        g = slope(f, p)
        p = p - np.clip(f(*p.T) / np.maximum((g * g).sum(1), 0.05), -1, 1)[:, None] * g
    return p


def solid(points, triangles):
    m = Manifold(Mesh(np.asarray(points, np.float32), np.asarray(triangles, np.uint32)))
    assert m.status().name == "NoError", m.status()
    return m


def raw(m):
    q = m.to_mesh64()
    return np.asarray(q.vert_properties)[:, :3], np.asarray(q.tri_verts).astype(int)


def fewer(m, most):
    """The same with no more than so many triangles, large where it is flat."""
    p, t = raw(m)
    if len(t) <= most:
        return m
    return solid(*fast_simplification.simplify(p.astype(np.float32), t.astype(np.int32), target_count=most))


def level(f, low, high, edge, warp=None, cuts=(), grid=1.0, rounds=8):
    """The solid f < 0 between two corners, with triangles of about one size. `warp` maps the even grid, and the corners with it, to
    one that is finer where a radius is small.

    Where the triangles go is decided on samples a `grid` apart, for speed; then every point is moved onto f = 0 itself, and
    `rounds` times to the middle of its neighbours and back onto it. `cuts` are fields that are 0 where the solid is going to be
    cut: points close to such a line are moved onto it. The cut would leave slivers there, and a sliver shades as it likes."""
    w = warp or (lambda p: p)
    low, high = np.array(low, float), np.array(high, float)
    a, b = w(low[None])[0], w(high[None])[0]

    def g(x, y, z):  # the sides of the box belong to it, or `settle` would draw them into the solid
        return np.maximum.reduce([f(x, y, z), a[0] - x, x - b[0], a[1] - y, y - b[1], a[2] - z, z - b[2]])

    low, high = low - edge, high + edge
    n = np.ceil((high - low + 2 * edge) / grid).astype(int) + 2
    axes = [low[k] - edge + grid * np.arange(n[k]) for k in range(3)]
    at = np.stack(np.meshgrid(*axes, indexing="ij"), -1).reshape(-1, 3)
    v = (-g(*w(at).T)).reshape(n).tolist()
    ox, oy, oz = (a[0] for a in axes)

    def value(x, y, z):
        x, y, z = (x - ox) / grid, (y - oy) / grid, (z - oz) / grid
        i, j, k = int(x), int(y), int(z)
        x, y, z = x - i, y - j, z - k
        a, b, c, d = v[i][j], v[i][j + 1], v[i + 1][j], v[i + 1][j + 1]
        near = (a[k] * (1 - z) + a[k + 1] * z) * (1 - y) + (b[k] * (1 - z) + b[k + 1] * z) * y
        far = (c[k] * (1 - z) + c[k + 1] * z) * (1 - y) + (d[k] * (1 - z) + d[k + 1] * z) * y
        return near * (1 - x) + far * x

    u, t = raw(Manifold.level_set(value, [*low, *high], edge))
    sides = np.concatenate([t[:, [0, 1]], t[:, [1, 2]], t[:, [2, 0]]])
    joined = sp.coo_matrix((np.ones(len(sides)), sides.T), (len(u), len(u))).tocsr()
    joined = joined + joined.T
    share = sp.diags(1 / np.asarray(joined.sum(1)).ravel()) @ joined
    p = settle(g, w(u))
    for _ in range(rounds):
        p = settle(g, p + 0.6 * (share @ p - p), 2)
        for c in cuts:
            on = np.abs(c(*p.T)) < 0.15 * edge
            for _ in range(4):
                p[on] = settle(c, settle(g, p[on], 1), 1)
    return solid(p, t)
