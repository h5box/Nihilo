"""What the referees share: files read with OpenCASCADE, simple bodies built with it,
and a printer that looks at the triangles. Nothing here knows how the parts were made."""
import json, math, os, sys

try:
    import numpy as np
    import trimesh
    from scipy import ndimage
    from OCP.Bnd import Bnd_Box
    from OCP.BRepAdaptor import BRepAdaptor_Surface
    from OCP.BRepAlgoAPI import BRepAlgoAPI_Common, BRepAlgoAPI_Cut
    from OCP.BRepBndLib import BRepBndLib
    from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeFace, BRepBuilderAPI_MakePolygon, BRepBuilderAPI_Transform
    from OCP.BRepCheck import BRepCheck_Analyzer
    from OCP.BRepGProp import BRepGProp
    from OCP.BRepPrimAPI import BRepPrimAPI_MakeCylinder, BRepPrimAPI_MakePrism
    from OCP.GeomAbs import GeomAbs_Plane
    from OCP.gp import gp_Ax1, gp_Ax2, gp_Dir, gp_Pnt, gp_Trsf, gp_Vec
    from OCP.GProp import GProp_GProps
    from OCP.IFSelect import IFSelect_RetDone
    from OCP.STEPControl import STEPControl_Reader
    from OCP.TopAbs import TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID
    from OCP.TopExp import TopExp_Explorer
    from OCP.TopoDS import TopoDS
except ImportError:
    print("missing")
    sys.exit()

# Where two bodies share less than this many cubic millimetres they only touch.
TOUCH = 1e-3


class Body:
    """A shape and the box around it."""

    def __init__(self, shape, name=""):
        self.shape, self.name = shape, name
        b = Bnd_Box()
        BRepBndLib.AddOptimal_s(shape, b, False, False)
        lo, hi = b.CornerMin(), b.CornerMax()
        self.low, self.high = (lo.X(), lo.Y(), lo.Z()), (hi.X(), hi.Y(), hi.Z())

    def moved(self, x=0.0, y=0.0, z=0.0):
        t = gp_Trsf()
        t.SetTranslation(gp_Vec(x, y, z))
        return Body(BRepBuilderAPI_Transform(self.shape, t, True).Shape(), self.name)

    def turned(self, centre, degrees, axis=(0, 0, 1)):
        """About an upright axis, or any other."""
        t = gp_Trsf()
        t.SetRotation(gp_Ax1(gp_Pnt(*centre, *(0,) * (3 - len(centre))), gp_Dir(*axis)), math.radians(degrees))
        return Body(BRepBuilderAPI_Transform(self.shape, t, True).Shape(), self.name)

    def without(self, others):
        shape = self.shape
        for o in others:
            shape = BRepAlgoAPI_Cut(shape, o.shape).Shape()
        return Body(shape, self.name)

    def pieces(self, other):
        """What both fill, one body for each piece of it."""
        out, e = [], TopExp_Explorer(BRepAlgoAPI_Common(self.shape, other.shape).Shape(), TopAbs_SOLID)
        while e.More():
            out.append(Body(e.Current(), self.name))
            e.Next()
        return out

    def middle(self):
        g = GProp_GProps()
        BRepGProp.VolumeProperties_s(self.shape, g)
        c = g.CentreOfMass()
        return c.X(), c.Y(), c.Z()

    def volume(self):
        g = GProp_GProps()
        BRepGProp.VolumeProperties_s(self.shape, g, 1e-6)
        return g.Mass()

    def common(self, other):
        """Volume that both fill."""
        if any(self.low[i] >= other.high[i] or other.low[i] >= self.high[i] for i in range(3)):
            return 0.0
        op = BRepAlgoAPI_Common(self.shape, other.shape)
        if not op.IsDone():
            raise RuntimeError(f"no common of {self.name} and {other.name}")
        g = GProp_GProps()
        BRepGProp.VolumeProperties_s(op.Shape(), g)
        return abs(g.Mass())

    def hits(self, other):
        return self.common(other) > TOUCH

    def levels(self):
        """Heights of its level faces, with the area at each."""
        out, e = {}, TopExp_Explorer(self.shape, TopAbs_FACE)
        while e.More():
            face = as_face(e.Current())
            s = BRepAdaptor_Surface(face)
            if s.GetType() == GeomAbs_Plane and abs(abs(s.Plane().Axis().Direction().Z()) - 1) < 1e-9:
                g, z = GProp_GProps(), round(s.Plane().Location().Z(), 6)
                BRepGProp.SurfaceProperties_s(face, g)
                out[z] = out.get(z, 0) + abs(g.Mass())
            e.Next()
        return out


def as_face(shape):
    """The name of this changed between versions."""
    return TopoDS.Face_s(shape) if hasattr(TopoDS, "Face_s") else TopoDS.Face(shape)


def count(shape, kind):
    n, e = 0, TopExp_Explorer(shape, kind)
    while e.More():
        n += 1
        e.Next()
    return n


def prism(points, low, high, name=""):
    p = BRepBuilderAPI_MakePolygon()
    for x, y in points:
        p.Add(gp_Pnt(x, y, low))
    p.Close()
    face = BRepBuilderAPI_MakeFace(p.Wire()).Face()
    return Body(BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, high - low)).Shape(), name)


def cylinder(x, y, radius, low, high, name=""):
    axis = gp_Ax2(gp_Pnt(x, y, low), gp_Dir(0, 0, 1))
    return Body(BRepPrimAPI_MakeCylinder(axis, radius, high - low).Shape(), name)


def rounded(x0, y0, x1, y1, r, low, high, name=""):
    """An upright box with round corners, as a fine polygon that lies outside of them."""
    points, n = [], 24
    for cx, cy, start in ((x1 - r, y1 - r, 0), (x0 + r, y1 - r, 90), (x0 + r, y0 + r, 180), (x1 - r, y0 + r, 270)):
        for k in range(n):
            a = math.radians(start + 90 * (k + 0.5) / n)
            points.append((cx + r / math.cos(math.pi / 4 / n) * math.cos(a), cy + r / math.cos(math.pi / 4 / n) * math.sin(a)))
    if r < 1e-6:
        points = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    return prism(points, low, high, name)


def read(case, solid, complain):
    """One STEP file, with everything it has to be on its own."""
    name = solid["name"]
    path = os.path.join(case, name)
    reader = STEPControl_Reader()
    if reader.ReadFile(path + ".step") != IFSelect_RetDone:
        complain(f"{name}: OpenCASCADE cannot read it")
        return None
    reader.TransferRoots()
    shape = reader.OneShape()
    if not BRepCheck_Analyzer(shape).IsValid():
        complain(f"{name}: not a valid shape")
    solids, shells = count(shape, TopAbs_SOLID), count(shape, TopAbs_SHELL)
    if (solids, shells) != (1, 1):
        complain(f"{name}: {solids} solids and {shells} shells")
    body = Body(shape, name)
    volume = body.volume()
    if abs(volume / solid["volume"] - 1) > 1e-6:
        complain(f"{name}: {volume} mm3, but Solid::volume says {solid['volume']}")
    mesh = trimesh.load(path + ".stl")
    if not mesh.is_watertight or not mesh.is_winding_consistent or mesh.body_count != 1:
        complain(f"{name}: the triangles are not one closed body")
    if abs(mesh.volume / volume - 1) > 0.005:
        complain(f"{name}: {mesh.volume} mm3 in triangles, {volume} mm3 exactly")
    body.mesh = mesh
    body.error = abs(volume / solid["volume"] - 1), abs(mesh.volume / volume - 1)
    return body


# --- The board and what stands on it ---------------------------------------------------


class Item:
    """A part in its place. Those on the solder side are mirrored before they are turned."""

    def __init__(self, device, p):
        self.t, self.p, self.name, self.below = device["thickness"], p, p["name"], p["below"]

    def at(self, x, y):
        if self.below:
            x = -x
        a = math.radians(self.p["rot"])
        return self.p["x"] + x * math.cos(a) - y * math.sin(a), self.p["y"] + x * math.sin(a) + y * math.cos(a)

    def z(self, height):
        return -self.t - height if self.below else height

    def box(self, centre, size, low, high, air=0.0, name=""):
        w, h = size[0] / 2 + air, size[1] / 2 + air
        corners = [self.at(centre[0] + a, centre[1] + b) for a, b in ((-w, -h), (w, -h), (w, h), (-w, h))]
        a, b = sorted((self.z(low), self.z(high)))
        return prism(corners, a, b, name or self.name)

    def body(self, air=0.0):
        (w, d, h), (x, y, z) = self.p["size"], self.p["offset"]
        return self.box((x, y), (w, d), max(z - air, 0), z + h + air, air) if h > 0 else None

    def leads(self, air=0.0):
        if self.p["leads"] <= self.t:
            return []
        pads = [q for q in self.p["pads"] if q["drill"]]
        return [self.box(q["at"], q["size"], -self.p["leads"] - air, -self.t, air, f"a lead of {self.name}") for q in pads]

    def shafts(self):
        """What comes out of the body, as wide as its hole but for a quarter of a millimetre all round."""
        out = []
        for o in self.openings("shaft"):
            low, high = sorted((self.z(self.p["offset"][2] + self.p["size"][2]), self.z(o["at"][2])))
            out.append(cylinder(*self.at(*o["at"][:2]), min(o["size"]) / 2 - 0.25, low, high, f"the shaft of {self.name}"))
        return out

    def blocks(self, air=0.0):
        return [b for b in [self.body(air)] if b] + self.leads(air) + self.shafts()

    def openings(self, kind):
        return [o for o in self.p["openings"] if o["kind"] == kind]

    def faces(self, o):
        """Unit vector to where the plug comes from, in the frame of the part."""
        side = self.p["faces"]
        if side:
            return {"left": (-1, 0), "right": (1, 0), "top": (0, 1), "bottom": (0, -1)}[side]
        x, y = o["at"][0] - self.p["offset"][0], o["at"][1] - self.p["offset"][1]
        l = math.hypot(x, y)
        return (x / l, y / l) if l > 0.1 else None


# The largest overmould of a USB-C cable, and how close to the socket it may come.
OVERMOULD = (12.35, 6.5)
CLOSEST = 0.15
# What a hand needs around it, and how much of an opening's height a case may give up on each side.
AIR = 0.2
TRIM = 0.1


def grip(opening):
    """The plug that an opening is for. That of USB-C is known, all others fill it but for the air."""
    if tuple(opening) == (13, 7.2):
        return OVERMOULD
    return opening[0] - 2 * AIR, opening[1] - 2 * (AIR + TRIM)


def plugs(d, items, printed, wrong):
    """The widest cable there is reaches every socket, and has its gap all round."""
    w, h, t = d["width"], d["height"], d["thickness"]
    board = prism([(0, 0), (w, 0), (w, h), (0, h)], -t, 0, "the board")
    for i in items:
        for o in i.openings("plug"):
            way = i.faces(o)
            if way is None:
                continue
            x, y, z = o["at"]
            across = (-way[1], way[0])
            wide, high = grip(o["size"])
            for air, name in ((0.0, "a plug"), (AIR, "the air around a plug")):
                a, b = wide / 2 + air, CLOSEST
                corners = [(x + way[0] * s + across[0] * u, y + way[1] * s + across[1] * u) for s, u in ((b, -a), (40, -a), (40, a), (b, a))]
                low, high_ = sorted((i.z(z - high / 2 - air), i.z(z + high / 2 + air)))
                plug = prism([i.at(*c) for c in corners], low, high_, f"{name} in {i.name}")
                for s in printed:
                    if plug.hits(s):
                        wrong.append(f"{plug.name} does not get past the {s.name}: {plug.common(s):.2f} mm3")
                if air == 0:
                    for other in [board] + [b for j in items if j is not i for b in j.blocks()]:
                        if plug.hits(other):
                            wrong.append(f"{plug.name} runs into {other.name}")


def swept(b, up):
    """What an upright prism passes on its way from its place upwards, or downwards."""
    z = b.low[2] if up else b.high[2]
    e = TopExp_Explorer(b.shape, TopAbs_FACE)
    while e.More():
        face = as_face(e.Current())
        s = BRepAdaptor_Surface(face)
        if s.GetType() == GeomAbs_Plane and abs(abs(s.Plane().Axis().Direction().Z()) - 1) < 1e-9 and abs(s.Plane().Location().Z() - z) < 1e-7:
            return Body(BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 80 if up else -80)).Shape(), b.name)
        e.Next()
    raise RuntimeError(f"{b.name} is no prism")


# --- The printer -----------------------------------------------------------------------


def rasters(mesh, pixel):
    """Cross-sections between all heights at which something changes, from the triangles."""
    z = np.unique(np.round(mesh.vertices[:, 2], 4))
    lo, hi = mesh.bounds
    # Two sides meet in a corner that each of them knows with an error of its own. If a row of
    # pixels ran right through it, both or none of them could count there and the row would be
    # lost: corners are rounded, and rows run beside all that is round.
    origin = lo[:2] - 4 * pixel - 3.7e-5
    shape = tuple(int(math.ceil((hi[i] - lo[i]) / pixel)) + 8 for i in (0, 1))
    layers = []
    for a, b in zip(z[:-1], z[1:]):
        lines = trimesh.intersections.mesh_plane(mesh, (0, 0, 1), (0, 0, (a + b) / 2))
        layers.append((a, b, fill(np.round(lines[:, :, :2], 4), origin, shape, pixel)))
    return origin, layers


def fill(lines, origin, shape, pixel):
    """Even-odd filling: every side of the outline flips all pixels to its right, row by row."""
    p = (lines - origin) / pixel - 0.5
    a, b = p[:, 0], p[:, 1]
    swap = a[:, 0] > b[:, 0]
    a, b = np.where(swap[:, None], b, a), np.where(swap[:, None], a, b)
    first, last = np.ceil(a[:, 0]).astype(int), np.ceil(b[:, 0]).astype(int)
    count = last - first
    a, b, first, count = (v[count > 0] for v in (a, b, first, count))
    side = np.repeat(np.arange(len(count)), count)
    row = first[side] + np.arange(len(side)) - np.repeat(np.cumsum(count) - count, count)
    y = a[side, 1] + (row - a[side, 0]) * (b[side, 1] - a[side, 1]) / (b[side, 0] - a[side, 0])
    flips = np.zeros((shape[0], shape[1] + 1), dtype=np.int32)
    np.add.at(flips, (row, np.ceil(y).astype(int)), 1)
    return (np.cumsum(flips, axis=1)[:, :-1] % 2).astype(bool)


def distance(a):
    """From every pixel of the area to the nearest outside of it."""
    return ndimage.distance_transform_edt(a)


def window(m, margin):
    """The part of an image around everything that is set."""
    x, y = np.nonzero(m)
    lo = (max(x.min() - margin, 0), max(y.min() - margin, 0))
    return slice(lo[0], x.max() + margin + 1), slice(lo[1], y.max() + margin + 1)


def printable(mesh, upside_down, pixel=0.1, wall=0.8, bridge=10.0, layer=0.2):
    """Complaints about walls, floors and overhangs, each with a place, and the longest
    strand that hangs in the air."""
    out = []
    origin, layers = rasters(mesh, pixel)
    place = lambda m, z: "%.1f %.1f %.1f" % (*(origin + (np.argwhere(m).mean(0) + 0.5) * pixel), z)
    # Walls: a disc one pixel smaller than the wall goes everywhere but into corners.
    r = (wall / 2 - pixel) / pixel
    for a, b, m in layers:
        inside = distance(m)
        core = inside > r
        rest = m & ~core
        rest[rest] = ndimage.distance_transform_edt(~core)[rest] > r * 2.7 + 1
        if ndimage.binary_opening(rest, np.ones((2, 2))).any():
            out.append(f"thinner than {wall} at {place(rest, a)}")
            break
        if ndimage.label(core)[1] != ndimage.label(m)[1]:
            out.append(f"hangs together by less than {wall} at height {a}")
            break
    # Floors and ceilings: filled heights above every pixel.
    run = np.zeros(layers[0][2].shape)
    for a, b, m in layers + [(0, 0, np.zeros_like(layers[0][2]))]:
        ends = ~m & (run > 0) & (run < wall - 1e-3)
        if ends.any() and ndimage.binary_erosion(ends, np.ones((3, 3))).any():
            out.append(f"flatter than {wall} at {place(ends, a)}")
            break
        run = np.where(m, run + (b - a), 0)
    # Overhangs: every height against what was printed one layer before.
    longest = 0.0
    for a, b, above in layers:
        z, before = (b, b + layer - 1e-4) if upside_down else (a, a - layer + 1e-4)
        below = next((m for low, high, m in layers if low < before < high), above)
        open_ = above & ~below
        if not open_.any():
            continue
        view = window(open_, int(bridge / pixel) + 4)
        open_, held, low = open_[view], (above & below)[view], below[view]
        far = open_ & (ndimage.distance_transform_edt(~low) > layer / pixel + 1)
        far = ndimage.binary_opening(far, np.ones((2, 2)))
        pieces, n = ndimage.label(far)
        for k in range(1, n + 1):
            best = min(span(pieces == k, open_, held, turn) * pixel for turn in range(4))
            if best <= bridge + 2 * pixel:
                longest = max(longest, best)
            else:
                x, y = np.argwhere(pieces == k).mean(0) + (view[0].start, view[1].start)
                at = origin + (np.array((x, y)) + 0.5) * pixel
                out.append("hangs in the air at %.1f %.1f %.1f" % (*at, z))
                break
    return out, longest


def span(piece, open_, held, turn):
    """Longest strand in one direction over the opening that covers the piece; endless if one
    has nothing to hold on to."""
    dx, dy = ((1, 0), (0, 1), (1, 1), (1, -1))[turn]
    longest, seen = 0.0, np.zeros_like(piece)
    for x, y in np.argwhere(piece):
        if seen[x, y]:
            continue
        n, ends = 1, []
        for s in (1, -1):
            i, j = x, y
            while True:
                i, j = i + s * dx, j + s * dy
                if open_[i, j]:
                    seen[i, j] = True
                    n += 1
                    continue
                # A step over the rim of a slanted side.
                ends.append(held[i, j] or held[i + s * dx, j + s * dy])
                break
        if not all(ends):
            return math.inf
        longest = max(longest, n * math.hypot(dx, dy))
    return longest


def run(judge):
    """Judges every directory named on the command line, in as many processes as there are
    processors, and prints the lot."""
    import time

    def timed(case):
        start = time.process_time()
        return {**judge(case), "seconds": round(time.process_time() - start, 1)}

    from concurrent.futures import ProcessPoolExecutor
    cases = sys.argv[1:]
    workers = min(int(os.environ.get("NIHILO_JOBS", os.cpu_count() or 1)), len(cases))
    if workers > 1:
        with ProcessPoolExecutor(workers) as pool:
            found = list(pool.map(judge, cases))
    else:
        found = [timed(c) for c in cases]
    print(json.dumps(found))
