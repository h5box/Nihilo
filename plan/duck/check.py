"""check.py DIR: do the real parts of the walking duck fit into these skins, and do the skins get in each other's way?

DIR holds one closed STL a link, the OUTER form as a solid (not hollowed), in millimetres, in the axes of the trunk, in the standing pose:
  trunk.stl head.stl left_thigh.stl left_foot.stl     needed
  neck.stl left_shank.stl left_hip.stl                if there are any (left_hip moves with yaw and roll: hip cover, wing)
The right leg is the mirror image of the left one. A file may hold several closed bodies that overlap. Takes about half a minute.
"""
import json, os, sys, time
import numpy as np, trimesh
from scipy import ndimage
HERE = os.path.dirname(os.path.abspath(__file__)); DIR = sys.argv[1]; P = 2.0; WALL = 2.0
rows = json.load(open(HERE + '/bones.json')); JOINT = {r['joint']: r for r in rows if 'joint' in r}; FRAME = {r['link']: np.array(r['frame']) for r in rows if 'link' in r}
faults = 0
def say(ok, text):
    global faults
    faults += not ok; print(('ok    ' if ok else 'FAULT ') + text)

class Grid:
    """Which points of a grid lie in one or more closed shells that may overlap; winding counts, not even and odd."""
    def __init__(self, mesh, margin=16.0, lo=None, hi=None):
        b = mesh.bounds; self.lo = (b[0] if lo is None else np.asarray(lo, float)) - margin; hi = (b[1] if hi is None else np.asarray(hi, float)) + margin
        self.size = n = np.ceil((hi - self.lo) / P).astype(int); self.inside = np.zeros(n, bool)
        t = (mesh.triangles - self.lo) / P - 0.5; shift = np.array([1.7e-4, 2.9e-4]); xy = t[:, :, :2] - shift
        a = np.maximum(np.ceil(xy.min(1)).astype(int), 0); z = np.minimum(np.floor(xy.max(1)).astype(int), n[:2] - 1); w = np.maximum(z - a + 1, 0); many = w[:, 0] * w[:, 1]
        keep = many > 0; t, xy, a, w, many = t[keep], xy[keep], a[keep], w[keep], many[keep]; i = np.repeat(np.arange(len(t)), many); k = np.arange(many.sum()) - np.repeat(np.cumsum(many) - many, many)
        X, Y = a[i, 0] + k // w[i, 1], a[i, 1] + k % w[i, 1]; p, q, r = xy[i, 0], xy[i, 1], xy[i, 2]
        d = (q[:, 1] - r[:, 1]) * (p[:, 0] - r[:, 0]) + (r[:, 0] - q[:, 0]) * (p[:, 1] - r[:, 1])
        with np.errstate(divide='ignore', invalid='ignore'):
            u = ((q[:, 1] - r[:, 1]) * (X - r[:, 0]) + (r[:, 0] - q[:, 0]) * (Y - r[:, 1])) / d; v = ((r[:, 1] - p[:, 1]) * (X - r[:, 0]) + (p[:, 0] - r[:, 0]) * (Y - r[:, 1])) / d
            on = (np.abs(d) > 1e-12) & (u >= 0) & (v >= 0) & (u + v <= 1)
        i, X, Y, u, v, d = i[on], X[on], Y[on], u[on], v[on], d[on]; h = u * t[i, 0, 2] + v * t[i, 1, 2] + (1 - u - v) * t[i, 2, 2]; s = -np.sign(d).astype(int); c = X * n[1] + Y
        o = np.lexsort((h, c)); c, h, s = c[o], h[o], s[o]
        if not len(c): return
        total = np.cumsum(s); first = np.r_[True, c[1:] != c[:-1]]; before = np.where(first, total - s, 0); start = np.maximum.accumulate(np.where(first, np.arange(len(c)), 0)); wind = total - before[start]
        open_ = np.r_[(wind[:-1] > 0) & (c[1:] == c[:-1]), False]; j = np.flatnonzero(open_); lo_, hi_ = np.maximum(np.ceil(h[j]).astype(int), 0), np.minimum(np.floor(h[j + 1]).astype(int), n[2] - 1); k = hi_ >= lo_
        m = np.zeros((n[0] * n[1], n[2] + 1), np.int32); np.add.at(m, (c[j][k], lo_[k]), 1); np.add.at(m, (c[j][k], hi_[k] + 1), -1); self.inside = (m.cumsum(1)[:, :-1] > 0).reshape(n)
        self.odd = int((wind[np.r_[first[1:], True]] != 0).sum())
    def field(self):
        """Millimetres inside (+) or outside (-)."""
        if not hasattr(self, 'deep'): self.deep = (ndimage.distance_transform_edt(self.inside) - ndimage.distance_transform_edt(~self.inside)) * P
        return self.deep
    def at(self, points, far=-99.0):
        i = np.floor((points - self.lo) / P).astype(int); ok = ((i >= 0) & (i < self.size)).all(1); out = np.full(len(points), far); out[ok] = self.field()[tuple(i[ok].T)]; return out

def load(name):
    f = os.path.join(DIR, name + '.stl')
    if not os.path.exists(f): return None
    m = trimesh.load(f, process=True); m.merge_vertices(); return m
def points(m, step=3.0): return np.vstack([m.vertices, trimesh.sample.sample_surface(m, int(m.area / step ** 2) + 200, seed=1)[0]])
def mirror(m): m = m.copy(); m.apply_transform(np.diag([1, -1, 1, 1.0])); return m

t0 = time.time(); skin = {}
for name in ('trunk', 'neck', 'head', 'left_hip', 'left_thigh', 'left_shank', 'left_foot'):
    m = load(name)
    if m is None: say(name in ('neck', 'left_hip', 'left_shank'), f"{name}.stl is not there" + ('' if name in ('neck', 'left_hip', 'left_shank') else ', it is needed')); continue
    skin[name] = m; say(m.is_watertight and m.volume > 0, f"{name}: {len(m.faces)} faces, {'closed' if m.is_watertight else 'NOT CLOSED'}, box {np.round(m.bounds).astype(int).tolist()}, as a {WALL:g} mm shell of PLA about {m.area * WALL * 1.24e-3:.0f} g")
if faults: sys.exit(1)
both = [m for n, m in skin.items()] + [mirror(m) for n, m in skin.items() if n.startswith('left_')]
whole = Grid(trimesh.util.concatenate(both)); print(f"      the whole duck: box {np.round(trimesh.util.concatenate(both).bounds).astype(int).tolist()}, shells together about {sum(m.area for m in both) * WALL * 1.24e-3:.0f} g")

def ahead(m, x):
    "The part of a convex body ahead of x."
    a, b = m.vertices[m.edges_unique[:, 0]], m.vertices[m.edges_unique[:, 1]]; k = (a[:, 0] - x) * (b[:, 0] - x) < 0; s = ((x - a[k, 0]) / (b[k, 0] - a[k, 0]))[:, None]
    return trimesh.convex.convex_hull(np.vstack([m.vertices[m.vertices[:, 0] >= x], a[k] + s * (b[k] - a[k])]))
print('\nReal parts in the standing pose, how far they stick out of all skins together:')
bones = {}
for link, frame in FRAME.items():
    m = trimesh.load(f'{HERE}/bones/{link}.stl'); f = frame.copy(); f[:3, 3] *= 1000; m.apply_transform(f)
    if link == 'trunk':
        # Servos and their mounts stay. The shelf behind them and the holder of two cells give way to our board and our pack.
        kept = [b for b in m.split(only_watertight=False) if b.bounds[1][0] > -50]
        m = trimesh.util.concatenate([b if b.bounds[0][0] > -56 else ahead(b, -56) for b in kept])
        # The two plates of the frame take room inside, but may be redrawn at their corners: only servos and bearings must be covered.
        plates = [np.array(r['box_mm']) for r in rows if r.get('part') in ('trunk_bottom', 'trunk_top')]
        must = trimesh.util.concatenate([b for b in kept if not any(np.abs(b.bounds - p).max() < 3 for p in plates)])
    bones[link] = m
    # Feet have no bone; what crosses from the body to the leg and between leg and foot may be seen.
    seen = link in ('left_hip', 'right_hip', 'left_yaw', 'right_yaw', 'neck', 'nod', 'left_shank', 'right_shank')
    if link.startswith('right_'): continue
    if link == 'trunk': m = must
    d = -whole.at(points(m)); worst = d.max(); share = (d > 1).mean() * 100
    w = points(m)[d.argmax()].round().astype(int).tolist(); say(seen or worst <= 2.5, f"{link}: {share:.0f} % of its surface is outside, at most {max(worst, 0):.0f} mm at {w}" + (' (may be seen)' if seen and worst > 2.5 else ''))

def turn(j, deg):
    a = np.array(JOINT[j]['axis'], float); p = np.array(JOINT[j]['at_mm'], float); return trimesh.transformations.rotation_matrix(np.radians(deg), a, p)
LEG = [('left_hip_yaw', None), ('left_hip_roll', 'left_hip'), ('left_hip_pitch', 'left_thigh'), ('left_knee', 'left_shank'), ('left_ankle', 'left_foot')]
NECK = [('neck_pitch', 'neck'), ('head_pitch', None), ('head_yaw', None), ('head_roll', 'head')]
def limits(j): return [v - JOINT[j]['stands_deg'] for v in JOINT[j]['range_deg']]
def move(chain, turns):
    at, out = np.eye(4), {}
    for (j, link), a in zip(chain, turns):
        at = at @ turn(j, a)
        if link in skin: out[link] = at
    return out
cloud = {n: points(m, 4.0) for n, m in skin.items()}; field = {n: Grid(m) for n, m in skin.items()}
SOCKET = {('trunk', 'left_hip'): ('left_hip_roll', 48), ('left_hip', 'left_thigh'): ('left_hip_pitch', 45), ('left_thigh', 'left_shank'): ('left_knee', 40), ('left_shank', 'left_foot'): ('left_ankle', 40), ('trunk', 'neck'): ('neck_pitch', 50), ('neck', 'head'): ('head_pitch', 50)}
def away(p, j):
    a = np.array(JOINT[j]['axis'], float); d = p - np.array(JOINT[j]['at_mm'], float)
    return np.linalg.norm(d, axis=1) if j == 'left_hip_roll' else np.linalg.norm(d - np.outer(d @ a, a), axis=1)
def deep(a, b, ab):
    p = cloud[a] @ ab[:3, :3].T + ab[:3, 3]; return field[b].at(p)
def pairs(chain):
    n = ['trunk'] + [l for _, l in chain if l in skin]; return [(a, b) for i, a in enumerate(n) for b in n[i + 1:]]
WATCH, REST = {}, {}
for a, b in pairs(LEG) + pairs(NECK):
    j = SOCKET.get((a, b))
    for x, y in ((a, b), (b, a)):
        r = deep(x, y, np.eye(4)); WATCH[x, y] = (away(cloud[x], j[0]) > j[1]) & (r < 0.5) if j else np.ones(len(r), bool); REST[x, y] = r.max()
def worst(chain, turns):
    """Deepest point in mm that one skin has inside another; between neighbours only what is new and away from their joint."""
    at = move(chain, turns); at['trunk'] = np.eye(4); out = {}
    for a, b in pairs(chain):
        ab = np.linalg.inv(at[b]) @ at[a]; out[a, b] = max(np.where(WATCH[a, b], deep(a, b, ab), -99).max(), np.where(WATCH[b, a], deep(b, a, np.linalg.inv(ab)), -99).max())
    return out

print('\nSkins against each other. Neighbours may lie in one another around their joint, as a ball does in its socket.')
for a, b in pairs(LEG) + pairs(NECK):
    d = max(REST[a, b], REST[b, a])
    if d > 0: say((a, b) in SOCKET or d <= 2, f"standing still {a} and {b} share up to {d:.0f} mm" + (' (neighbours)' if (a, b) in SOCKET else ''))
WALK = {'left_hip_yaw': 12, 'left_hip_roll': 12, 'left_hip_pitch': 30, 'left_knee': 30, 'left_ankle': 30, 'neck_pitch': 15, 'head_pitch': 20, 'head_yaw': 45, 'head_roll': 12}
for chain in (LEG, NECK):
    for k, (j, _) in enumerate(chain):
        lo, hi = limits(j); reached = []
        for sign, end in ((-1, lo), (1, hi)):
            stop = None
            for a in range(5, int(abs(end)) + 1, 5):
                new = {p: d for p, d in worst(chain, [sign * a if i == k else 0 for i in range(len(chain))]).items() if d > 2.0}
                if new: stop = (sign * a, *max(new.items(), key=lambda x: x[1])); break
            reached.append(stop)
        need = WALK[j]; bad = any(s and abs(s[0]) <= need for s in reached)
        say(not bad, f"{j} alone ({lo:+.0f}..{hi:+.0f} deg from standing, walking needs +-{need}): " + '; '.join('free to the end' if s is None else f"from {s[0]:+d} deg {s[1][0]} and {s[1][1]} meet ({s[2]:.0f} mm)" for s in reached))
rng = np.random.default_rng(7); hits = {}
for i in range(160):
    for chain in (LEG, NECK):
        turns = [rng.uniform(max(-WALK[j], limits(j)[0]), min(WALK[j], limits(j)[1])) for j, _ in chain]
        for p, d in worst(chain, turns).items():
            if d > 2.0 and d > hits.get(p, (0,))[0]: hits[p] = (d, [round(t) for t in turns])
        if chain is LEG:
            for n, at in move(LEG, turns).items():
                y = (cloud[n] @ at[1, :3] + at[1, 3]).min()
                if y < 1 and -y > hits.get((n, 'the other leg'), (-9,))[0]: hits[(n, 'the other leg')] = (-y, [round(t) for t in turns])
say(not hits, '160 mixed poses of a walk: ' + ('nothing meets' if not hits else '; '.join(f"{a} and {b} {d:.0f} mm at {t}" for (a, b), (d, t) in hits.items())))

print('\nRoom in the body:')
g = field['trunk']; cells = np.argwhere(g.inside); mid = g.lo + (cells + 0.5) * P; free = g.field() > WALL + 2.0
busy = np.zeros(g.size, bool)
def fill(m, at=np.eye(4)):
    q = m.copy(); q.apply_transform(at); k = Grid(q, margin=2.0); c = np.argwhere(k.inside)
    if len(c): i = np.floor((k.lo + (c + 0.5) * P - g.lo) / P).astype(int); i = i[((i >= 0) & (i < g.size)).all(1)]; busy[tuple(i.T)] = True
fill(bones['trunk'])
for y in (-30, 0, 30):
    for r in (-25, 0, 25):
        t = turn('left_hip_yaw', y); fill(bones['left_yaw'], t); fill(bones['left_hip'], t @ turn('left_hip_roll', r))
m2 = np.diag([1, -1, 1, 1.0]); left = busy.copy(); ys = np.floor((-(g.lo[1] + (np.arange(g.size[1]) + 0.5) * P) - g.lo[1]) / P).astype(int); ok = (ys >= 0) & (ys < g.size[1]); busy[:, ok] |= left[:, ys[ok]]
free &= ~ndimage.binary_dilation(busy, iterations=1)
def places(free, box):
    n = [int(np.ceil(v / P)) for v in box]
    if any(a > b for a, b in zip(n, free.shape)): return np.zeros((0, 3), int)
    c = np.zeros(np.array(free.shape) + 1, np.int64); c[1:, 1:, 1:] = (~free).cumsum(0).cumsum(1).cumsum(2); a, b, h = n
    return np.argwhere(c[a:, b:, h:] - c[:-a, b:, h:] - c[a:, :-b, h:] - c[a:, b:, :-h] + c[:-a, :-b, h:] + c[:-a, b:, :-h] + c[a:, :-b, :-h] - c[:-a, :-b, :-h] == 0)
BOARD = [(65, 100, 33), (100, 65, 33), (33, 100, 65), (100, 33, 65)]; PACK = [(22, 58, 72), (72, 58, 22), (58, 72, 22), (22, 72, 58), (58, 22, 72), (72, 22, 58)]; found = None
for bd in BOARD:
    spots = places(free, bd)
    for s in spots[:: max(len(spots) // 12, 1)][:14]:
        rest_ = free.copy(); n = [int(np.ceil(v / P)) + 1 for v in bd]; rest_[s[0]:s[0]+n[0], s[1]:s[1]+n[1], s[2]:s[2]+n[2]] = False
        for pk in PACK:
            q = places(rest_, pk)
            if len(q): found = (bd, (g.lo + s * P).round().astype(int).tolist(), pk, (g.lo + q[len(q) // 2] * P).round().astype(int).tolist()); break
        if found: break
    if found: break
if found: say(True, f"main board with its small computer {found[0]} mm at corner {found[1]}, and a pack of three cells {found[2]} mm at corner {found[3]}")
else: say(False, f"no place for the main board (100 x 65 x 33 mm) together with a pack of three cells (72 x 58 x 22 mm); board alone: {'yes' if any(len(places(free, b)) for b in BOARD) else 'no'}")
print(f"\n{'All of this fits.' if not faults else str(faults) + ' faults.'}  ({time.time() - t0:.0f} s)"); sys.exit(1 if faults else 0)
