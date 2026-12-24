"""Computes heat and voltage drops of boards a second time.

Written from docs/PHYSICS.md, not from the program: linear finite elements on triangles
that follow every outline of copper, pads, holes and bodies, small there and larger
further away; prisms between layers of nodes in the laminate. At the edges of thin
copper their error falls like the size of the elements, so every field is solved on two
meshes, one twice as fine as the other, and extrapolated. Reads boards as JSON from the
file named first, takes the length of the finer elements at the outlines for heat and
for voltages from the next two arguments, and prints results as JSON. Prints `missing`
where numpy or scipy are not installed.
"""

import json
import sys

try:
    import numpy as np
    import scipy.sparse as sp
    import scipy.sparse.linalg as spla
    from scipy.spatial import Delaunay, cKDTree
except ImportError:
    print("missing")
    sys.exit(0)

SIGMA = 5.670e-8


def slices(gap, fine):
    """Layers of laminate between two of copper `gap` millimetres apart, thin where the copper is;
    half as many of them for the coarse mesh."""
    if gap > 0.8:
        shares = np.array([0.04, 0.08, 0.13, 0.27, 0.28, 0.28, 0.27, 0.13, 0.08, 0.04]) / 1.6
    elif gap > 0.3:
        shares = np.array([0.04, 0.08, 0.08, 0.08, 0.08, 0.04]) / 0.4
    else:
        shares = np.array([0.2, 0.3, 0.3, 0.2])
    return gap * (shares if fine else shares[::2] + shares[1::2])


class Mesh:
    """Triangles with sides of `h` along the given rings. Millimetres."""

    def __init__(self, width, height, rings, h):
        frame = [(0, 0), (width, 0), (width, height), (0, height)]
        points = thinned(np.concatenate([walk(r, h) for r in [frame, *rings]]), 0.4 * h)
        rim, size = cKDTree(points), h
        while size < 8 * h:
            # Rows of points that make triangles with equal sides, where these have the
            # right size: longer by 0.4 mm per millimetre from the next outline.
            j, i = np.mgrid[0 : height / size / 0.866 + 1, 0 : width / size + 1]
            more = np.stack([(i + j % 2 / 2) * size, j * 0.866 * size], axis=-1).reshape(-1, 2)
            more = more[(more[:, 0] < width) & (more[:, 1] < height)]
            away = rim.query(more)[0]
            last = 1.5 * size >= 8 * h
            fits = (away > 0.7 * size) & (h + 0.4 * away >= size) & ((h + 0.4 * away < 1.5 * size) | last)
            more = more[fits]
            points = np.concatenate([points, more[cKDTree(points).query(more)[0] > 0.6 * size]])
            size *= 1.5
        self.points, self.n = points, len(points)
        self.net = Delaunay(points)
        p = points[self.net.simplices]
        edge = np.roll(p, -1, axis=1) - np.roll(p, 1, axis=1)
        self.areas = 0.5 * np.abs(edge[:, 0, 0] * edge[:, 1, 1] - edge[:, 0, 1] * edge[:, 1, 0])
        self.solid = self.areas > 1e-6 * h * h
        self.edge, self.centres = edge, p.mean(axis=1)

    def nodes(self):
        return self.points[:, 0], self.points[:, 1]

    def nearest(self, points):
        return cKDTree(self.points).query(points)[1]

    def dissected(self):
        """The nodes in an order that keeps factors sparse: halves first, then what
        separates them."""
        ones = np.ones(9 * len(self.areas))
        a = self.net.simplices
        joined = sp.csr_matrix((ones, (np.repeat(a, 3, axis=1).ravel(), np.tile(a, (1, 3)).ravel())), (self.n, self.n))
        order = []

        def cut(nodes):
            if len(nodes) < 40:
                order.extend(nodes)
                return
            at = self.points[nodes]
            x = at[:, np.argmax(np.ptp(at, axis=0))]
            low, high = nodes[x <= np.median(x)], nodes[x > np.median(x)]
            mark = np.zeros(self.n)
            mark[high] = 1
            between = joined[low] @ mark > 0
            cut(low[~between]), cut(high), order.extend(low[between])

        cut(np.arange(self.n))
        return np.array(order)

    def within(self, polygons):
        """Triangles that lie in any of the polygons."""
        return covered(polygons, self.centres) & self.solid

    def assemble(self, used, element):
        c = self.net.simplices[used]
        rows, cols = np.repeat(c, 3, axis=1), np.tile(c, (1, 3))
        return sp.csr_matrix((element.ravel(), (rows.ravel(), cols.ravel())), (self.n, self.n))

    def stiffness(self, used):
        """Of -div grad u in the plane, for a conductance of 1 per square."""
        e = self.edge[used]
        return self.assemble(used, np.einsum("tik,tjk->tij", e, e) / (4 * self.areas[used])[:, None, None])

    def mass(self, used):
        """Square metres that belong to pairs of nodes."""
        return self.assemble(used, (np.ones((3, 3)) + np.eye(3)) / 12 * self.areas[used][:, None, None] * 1e-6)

    def area(self, used):
        """Square metres around every node."""
        return np.bincount(self.net.simplices[used].ravel(), np.repeat(self.areas[used] / 3 * 1e-6, 3), self.n)

    def at(self, values, points):
        """The field at some points."""
        t = self.net.find_simplex(points, tol=1e-9)
        m = self.net.transform[t]
        two = np.einsum("tij,tj->ti", m[:, :2], points - m[:, 2])
        return (values[self.net.simplices[t]] * np.column_stack([two, 1 - two.sum(axis=1)])).sum(axis=1)


def walk(ring, h):
    """Points along a ring, corners included, no further apart than h."""
    a = np.asarray(ring, float)
    out = []
    for p, q in zip(a, np.roll(a, -1, axis=0)):
        n = max(1, int(np.ceil(np.hypot(*(q - p)) / h - 1e-6)))
        out.append(p + (q - p) * (np.arange(n) / n)[:, None])
    return np.concatenate(out)


def thinned(points, least):
    """Without points closer than `least` to an earlier one."""
    keep = np.ones(len(points), bool)
    for i, j in sorted(cKDTree(points).query_pairs(least)):
        if keep[i]:
            keep[j] = False
    return points[keep]


def covered(polygons, points):
    """Whether points lie in any of the polygons: rings, the first one with holes."""
    x, y = points[:, 0], points[:, 1]
    out = np.zeros(len(points), bool)
    for rings in polygons:
        odd = np.zeros(len(points), bool)
        for ring in rings:
            odd ^= within(np.asarray(ring, float), x, y)
        out |= odd
    return out


def circle(x, y, d):
    a = np.arange(24) * np.pi / 12
    return np.column_stack([x + d / 2 * np.cos(a), y + d / 2 * np.sin(a)])


def line(length):
    """Stiffness and mass of a straight element."""
    return np.array([[1, -1], [-1, 1]]) / length, np.array([[2, 1], [1, 2]]) * length / 6


# ----------------------------------------------------------------- heat


def conductivity(t):
    return 0.0263 * (t / 300) ** 0.86


def rayleigh(length, warm, cold):
    t = (warm + cold) / 2
    nu, alpha = 1.589e-5 * (t / 300) ** 1.77, 2.25e-5 * (t / 300) ** 1.85
    return 9.81 * np.abs(warm - cold) * length**3 / (t * nu * alpha)


def open_air(w, d, h):
    """Coefficient of a cuboid lying in the open, sizes in metres."""
    x = h / np.sqrt(w * d)
    s = (3.192 + 1.868 * x**0.76) / np.sqrt(1 + 1.189 * x)
    f = 0.670 / (1 + (0.5 / 0.71) ** (9 / 16)) ** (4 / 9)
    g = 2**0.125 * (h * (w + d) ** 2 / (w * d + h * (w + d)) ** 1.5) ** 0.25
    length = np.sqrt(2 * (w * d + h * (w + d)))

    def coefficient(t, room):
        convection = conductivity((t + room) / 2) / length * (s + f * g * rayleigh(length, t, room) ** 0.25)
        return convection + 0.9 * SIGMA * (t**2 + room**2) * (t + room)

    return coefficient


def layer(s, below, above):
    ra = np.where(below > above, rayleigh(s, below, above), 0.0)
    nu = 1 + 1.44 * np.maximum(0, 1 - 1708 / np.maximum(ra, 1e-9)) + np.maximum(0, (ra / 5830) ** (1 / 3) - 1)
    return conductivity((below + above) / 2) / s * nu


def across(a, b):
    return SIGMA / (2 / 0.9 - 1) * (a**2 + b**2) * (a + b)


class Heat:
    def __init__(self, b, h, fine):
        rings = [r for c in [b["outline"], *b["copper"]] for p in c for r in p] + b["holes"]
        rings += [pad["ring"] for p in b["parts"] for pad in p["pads"]] + [p["shadow"] for p in b["parts"] if p["raised"]]
        rings += [circle(p["x"], p["y"], p["d"]) for p in b["plated"]]
        self.b, self.g = b, Mesh(b["width"], b["height"], rings, h)
        g = self.g
        depths = [f["depth"] for f in b["foils"]]
        # From the solder side up; `planes` has the layer of nodes for each foil.
        gaps = [slices(q - p, fine) for p, q in zip(depths, depths[1:])][::-1]
        self.planes = np.cumsum([0] + [len(s) for s in gaps])[::-1]
        self.slices = np.concatenate(gaps) * 1e-3
        self.layers = len(self.slices)
        self.room = b["ambient"] + 273.15
        board = g.within(b["outline"]) & ~g.within([[r] for r in b["holes"]])
        copper = [g.within(c) & board for c in b["copper"]]
        self.full = g.n * (self.layers + 1)
        self.links, self.exchanges, self.feeds = [], [], []
        self.count = self.full

        kz, mz = sp.lil_matrix((self.layers + 1,) * 2), sp.lil_matrix((self.layers + 1,) * 2)
        for k in range(self.layers):
            stiff, mass = line(self.slices[k])
            kz[k : k + 2, k : k + 2] += stiff
            mz[k : k + 2, k : k + 2] += mass
        self.fixed = 0.81 * sp.kron(mz, g.stiffness(board)) + 0.29 * sp.kron(kz, g.mass(board))
        for foil, plane, c in zip(b["foils"], self.planes, copper):
            face = sp.lil_matrix((self.layers + 1,) * 2)
            face[plane, plane] = 1
            self.fixed = self.fixed + 385 * foil["um"] * 1e-6 * sp.kron(face, g.stiffness(c))
        self.holes()
        self.inside()
        covered = self.parts([copper[0], copper[-1]])
        self.surfaces(board, covered)

    def plane(self, side):
        """Layer of nodes on the component side (0) or the solder side (1)."""
        return self.layers if side == 0 else 0

    def node(self):
        self.count += 1
        return self.count - 1

    def link(self, a, b, g):
        a, b, g = np.broadcast_arrays(a, b, g)
        self.links.append((a.ravel(), b.ravel(), g.ravel()))

    def exchange(self, a, b, area, law):
        """`law` maps the temperatures of both ends to a coefficient. b = -1: room."""
        a, b, area = np.broadcast_arrays(a, b, area)
        keep = area.ravel() > 0
        self.exchanges.append((a.ravel()[keep], b.ravel()[keep], area.ravel()[keep], law))

    def disc(self, x, y, d):
        """Nodes in a hole, or the nearest one, with equal shares."""
        nx, ny = self.g.nodes()
        away = np.hypot(nx - x, ny - y)
        found = np.nonzero(away <= max(d / 2 + 1e-6, away.min() * 1.0001))[0]
        return found, np.full(len(found), 1 / len(found))

    def holes(self):
        for p in self.b["plated"]:
            nodes, share = self.disc(p["x"], p["y"], p["d"])
            r = p["d"] / 2
            g = 385 * np.pi * ((r + 0.018) ** 2 - r**2)
            if p["solder"]:
                g += 50 * np.pi * r**2
            foils = self.b["foils"]
            for k in range(1, len(foils)):
                long = (foils[k]["depth"] - foils[k - 1]["depth"]) * 1e-3
                self.link(nodes + self.planes[k - 1] * self.g.n, nodes + self.planes[k] * self.g.n, g * 1e-6 / long * share)

    def inside(self):
        e = self.b["enclosure"]
        if e is None:
            return
        self.air, self.inner, self.outer = self.node(), self.node(), self.node()
        x, y, z = e["outer"]
        w, d, wall = x - 2 * e["wall"], y - 2 * e["wall"], e["wall"]
        self.height = e["height"] * 1e-3
        outside = (x * y + 2 * (x + y) * z) * 1e-6
        self.link(self.inner, self.outer, e["conductivity"] * outside / (wall * 1e-3))
        self.exchange(self.air, self.inner, (w * d + 2 * (w + d) * e["height"]) * 1e-6, self.film)
        self.exchange(self.outer, -1, outside, open_air(x * 1e-3, y * 1e-3, z * 1e-3))

    def film(self, a, b):
        g = self.g
        top = self.t[self.plane(0) * g.n : (self.plane(0) + 1) * g.n]
        return 2 * layer(self.height, (top * self.weights).sum() / self.weights.sum(), self.t[self.inner])

    def give(self, side, nodes, area, law):
        if self.b["enclosure"] is None:
            self.exchange(nodes, -1, area, law)
        elif side == 0:
            self.exchange(nodes, self.air, area, self.film)
            self.exchange(nodes, self.inner, area, across)

    def parts(self, copper):
        g, covered = self.g, [np.zeros(self.g.n), np.zeros(self.g.n)]
        self.junctions = []
        for p in self.b["parts"]:
            j = self.node()
            pads = []
            for pad in p["pads"]:
                area = g.area(g.within([[pad["ring"]]]) & copper[pad["side"]])
                at = np.nonzero(area)[0]
                pads.append((at + self.plane(pad["side"]) * g.n, area[at]))
            nodes = np.concatenate([n for n, _ in pads]) if pads else np.zeros(0, int)
            share = np.concatenate([a for _, a in pads]) if pads else np.zeros(0)
            share = share / share.sum() if len(share) else share
            self.junctions.append((j, nodes, share))
            if len(nodes):
                self.link(j, nodes, share / p["resistance"])
            self.feeds.append((j, p["watts"]))
            if p["raised"]:
                (w, d, h), gap = p["size"], p["gap"] * 1e-3
                law = open_air(w * 1e-3, d * 1e-3, h * 1e-3)
                self.give(p["side"], j, (w * d + 2 * (w + d) * h) * 1e-6, law)
                area = g.area(g.within([[p["shadow"]]]))
                covered[p["side"]] += area
                at = np.nonzero(area)[0]
                self.exchange(at + self.plane(p["side"]) * g.n, j, area[at], lambda a, b: layer(gap, a, b) + across(a, b))
        return covered

    def surfaces(self, board, covered):
        g, b = self.g, self.b
        self.weights = g.area(board)
        law = open_air(b["width"] * 1e-3, b["height"] * 1e-3, b["thickness"] * 1e-3)
        for side in (0, 1):
            free = np.maximum(self.weights - covered[side], 0)
            self.give(side, np.arange(g.n) + self.plane(side) * g.n, free, law)
        # The narrow sides, sampled along outline and holes.
        rim = np.zeros(g.n)
        for ring in [r for p in b["outline"] for r in p] + b["holes"]:
            a = np.asarray(ring, float)
            for p, q in zip(a, np.roll(a, -1, axis=0)):
                n = max(1, int(np.ceil(np.hypot(*(q - p)) / 0.02)))
                at = p + (q - p) * ((np.arange(n) + 0.5) / n)[:, None]
                np.add.at(rim, g.nearest(at), np.hypot(*(q - p)) / n * 1e-3)
        rim[self.weights == 0] = 0
        for k in range(self.layers + 1):
            tall = self.slices[max(0, k - 1) : k + 1].sum() / 2 if 0 < k < self.layers else self.slices[0] / 2
            if b["enclosure"] is None:
                self.exchange(np.arange(g.n) + k * g.n, -1, rim * tall, law)
            else:
                gap = b["enclosure"]["gap"] * 1e-3
                self.exchange(np.arange(g.n) + k * g.n, self.inner, rim * tall, lambda a, b: conductivity((a + b) / 2) / gap + across(a, b))

    def solve(self):
        n = self.count
        fixed = sp.csr_matrix(sp.block_diag([self.fixed, sp.csr_matrix((n - self.full, n - self.full))]))
        for a, b, g in self.links:
            fixed = fixed + pairs(a, b, g, n)
        q = np.zeros(n)
        for j, w in self.feeds:
            q[j] += w
        columns = self.g.dissected()
        columns = columns[self.weights[columns] > 0]
        used = (columns[:, None] + np.arange(self.layers + 1) * self.g.n).ravel()
        used = np.concatenate([used, np.arange(self.full, n)])
        total = sum(w for _, w in self.feeds)
        t = np.full(n, self.room + 10.0)
        factor = None
        for _ in range(60):
            self.t = t
            m, lost = fixed, 0.0
            for a, b, area, law in self.exchanges:
                g = area * law(t[a], np.where(b < 0, self.room, t[b]))
                g = np.broadcast_to(g, area.shape)
                inner = b >= 0
                m = m + pairs(a[inner], b[inner], g[inner], n)
                m = m + sp.csr_matrix((g[~inner], (a[~inner], a[~inner])), (n, n))
            m = sp.csc_matrix(m)[used][:, used]
            if factor is None:
                factor = spla.splu(m, permc_spec="NATURAL", diag_pivot_thresh=0.0, options={"SymmetricMode": True})
            rise, _ = spla.cg(m, q[used], x0=(t - self.room)[used], rtol=1e-9, M=spla.LinearOperator(m.shape, factor.solve))
            new = np.full(n, self.room)
            new[used] += rise
            step = np.abs(new - t).max()
            t = new
            if step < 1e-3 * max(1e-9, (t - self.room).max()):
                break
        self.t = t
        for a, b, area, law in self.exchanges:
            out = b < 0
            g = np.broadcast_to(area * law(t[a], np.where(b < 0, self.room, t[b])), area.shape)
            lost += (g[out] * (t[a[out]] - self.room)).sum()
        assert abs(lost - total) < 1e-2 * total, (lost, total)

    def report(self):
        g, rise = self.g, self.t - self.room
        parts = [{"board": float((rise[n] * s).sum()) if len(n) else None, "junction": float(rise[j])} for j, n, s in self.junctions]
        columns, rows = int(np.ceil(self.b["width"])), int(np.ceil(self.b["height"]))
        x, y = np.meshgrid((np.arange(columns * 8) + 0.5) / 8, (np.arange(rows * 8) + 0.5) / 8)
        points = np.column_stack([x.ravel(), y.ravel()])
        points = points[covered(self.b["outline"], points) & ~covered([[r] for r in self.b["holes"]], points)]
        cell = points[:, 1].astype(int) * columns + points[:, 0].astype(int)
        count = np.bincount(cell, minlength=columns * rows)
        sides = []
        for side in (0, 1):
            sums = np.bincount(cell, g.at(rise[self.plane(side) * g.n :][: g.n], points), columns * rows)
            sides.append(np.where(count > 0, sums / np.maximum(count, 1), -1))
        inside = float(rise[self.air]) if self.b["enclosure"] else 0.0
        return {"parts": parts, "map": np.maximum(*sides).tolist(), "inside": inside}


def pairs(a, b, g, n):
    rows, cols = np.concatenate([a, b, a, b]), np.concatenate([a, b, b, a])
    return sp.csr_matrix((np.concatenate([g, g, -g, -g]), (rows, cols)), (n, n))


# ------------------------------------------------------------- voltages


def drops(b, rail, h):
    """Volts lost on the way to each pin that takes a current."""
    rims = [circle(p["x"], p["y"], p["d"] + 0.036) for p in rail["holes"]]
    rings = [r for side in rail["copper"] for p in side for r in p] + rims
    g = Mesh(b["width"], b["height"], rings + [pad["ring"] for pin in rail["pins"] for pad in pin["pads"]], h)
    resistivity = 1.724e-8 * (1 + 3.93e-3 * (b["warmest"] - 20))
    foils, layers = b["foils"], len(b["foils"])
    blocks = [f["um"] * 1e-6 / resistivity * g.stiffness(g.within(c)) for f, c in zip(foils, rail["copper"])]
    m = sp.block_diag(blocks, format="csr")
    active = np.asarray(m.diagonal() > 0)
    x, y = g.nodes()
    n = layers * g.n
    group = np.arange(n + len(rail["pins"]) + layers * len(rail["holes"]))

    def find(i):
        while group[i] != i:
            group[i] = group[group[i]]
            i = group[i]
        return i

    def join(nodes, i):
        for k in nodes:
            group[find(k)] = find(i)

    for i, pin in enumerate(rail["pins"]):
        for pad in pin["pads"]:
            ring = np.asarray(pad["ring"], float)
            middle = ring.mean(axis=0)
            on = np.nonzero(within(middle + (ring - middle) * (1 + 1e-6), x, y))[0]
            join(on + pad["side"] * (layers - 1) * g.n, n + i)
    for i, p in enumerate(rail["holes"]):
        away = np.hypot(x - p["x"], y - p["y"])
        on = np.nonzero(away <= max(p["d"] / 2 + 0.018 + 1e-6, away.min() * 1.0001))[0]
        for k in range(layers):
            join(on + k * g.n, n + len(rail["pins"]) + layers * i + k)
    roots = np.array([find(i) for i in range(len(group))])
    names, index = np.unique(roots, return_inverse=True)
    merge = sp.csr_matrix((np.ones(n), (np.arange(n), index[:n])), (n, len(names)))
    m = sp.csr_matrix(merge.T @ m @ merge)
    for i, p in enumerate(rail["holes"]):
        for k in range(1, layers):
            a, c = (index[n + len(rail["pins"]) + layers * i + j] for j in (k - 1, k))
            long = (foils[k]["depth"] - foils[k - 1]["depth"]) * 1e-3
            ohms = resistivity * long / (np.pi * (p["d"] + 0.018) * 0.018 * 1e-6)
            m = m + pairs(np.array([a]), np.array([c]), np.array([1 / ohms]), len(names))
    pins = index[n : n + len(rail["pins"])]
    q = np.zeros(len(names))
    held = np.zeros(len(names), bool)
    for i, pin in zip(pins, rail["pins"]):
        if pin["amps"] > 0:
            q[i] += pin["amps"]
        else:
            held[i] = True
    used = np.asarray(m.diagonal() > 0) & ~held
    free = sp.csc_matrix(m)[used][:, used]
    v = np.zeros(len(names))
    v[used] = spla.splu(free, permc_spec="MMD_AT_PLUS_A", diag_pivot_thresh=0.0, options={"SymmetricMode": True}).solve(q[used])
    return [float(v[i]) for i in pins]


def within(ring, x, y):
    out = np.zeros(len(x), bool)
    for (x0, y0), (x1, y1) in zip(ring, np.roll(ring, -1, axis=0)):
        if y0 != y1:
            cross = (y0 > y) != (y1 > y)
            out ^= cross & (x < x0 + (x1 - x0) * (y - y0) / (y1 - y0))
    return out


def finer(fine, coarse):
    """What infinitely small elements would give, for numbers in the same places."""
    if isinstance(fine, dict):
        return {k: finer(fine[k], coarse[k]) for k in fine}
    if isinstance(fine, list):
        return [finer(a, b) for a, b in zip(fine, coarse)]
    return fine if fine is None or fine < 0 else 2 * fine - coarse


def temperatures(b, h, fine):
    model = Heat(b, h, fine)
    model.solve()
    return model.report()


def main():
    boards = json.load(open(sys.argv[1]))
    heat, copper = float(sys.argv[2]), float(sys.argv[3])
    out = []
    for b in boards:
        t = finer(temperatures(b, heat, True), temperatures(b, 2 * heat, False))
        out.append({"heat": t, "rails": [finer(drops(b, r, copper), drops(b, r, 2 * copper)) for r in b["rails"]]})
    print(json.dumps(out))


main()
