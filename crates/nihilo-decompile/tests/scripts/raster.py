"""Compares areas and holes read by this crate with what gerbonara and gerbv see.

Argument: a JSON file with a list of {name, path, kind, step, window, rings}: `kind`
is gerber or drill, `step` the size of a pixel and `window` x0 y0 x1 y1 in mm, `rings`
the area as closed lines, outer ones counter-clockwise and holes clockwise. Prints a
JSON list of {name, gerbonara, gerbv}, each [pixels that differ, pixels that differ
away from all edges], a text when the referee cannot read the file, or null when gerbv is
not installed."""
import json, math, os, re, shutil, subprocess, sys, tempfile, warnings

try:
    import numpy as np
    from PIL import Image
    from gerbonara import ExcellonFile, GerberFile, MM
    from gerbonara import graphic_primitives as gp
except ImportError:
    print("missing")
    sys.exit(0)

Image.MAX_IMAGE_PIXELS = None


class Grid:
    """A picture. A pixel is set when its centre is covered."""

    def __init__(self, window, step):
        self.origin, self.step = window[:2], step
        self.shape = (max(1, round((window[3] - window[1]) / step)), max(1, round((window[2] - window[0]) / step)))
        self.on = np.zeros(self.shape, bool)

    def cover(self, rings):
        """Where the rings go around a pixel at least once more one way than the other."""
        rows, columns = self.shape
        if not rings:
            return np.zeros(self.shape, bool)
        a = np.concatenate([np.asarray(r, float) for r in rings])
        b = np.concatenate([np.roll(np.asarray(r, float), -1, axis=0) for r in rings])
        a, b = ((p - self.origin) / self.step - 0.5 for p in (a, b))  # pixel n has its centre at n
        rises = a[:, 1] <= b[:, 1]
        low, high = np.where(rises[:, None], a, b), np.where(rises[:, None], b, a)
        first = np.clip(np.ceil(low[:, 1]), 0, rows).astype(int)
        last = np.clip(np.ceil(high[:, 1]), 0, rows).astype(int)
        n = np.maximum(last - first, 0)
        edge = np.repeat(np.arange(len(n)), n)
        row = np.arange(n.sum()) - np.repeat(np.cumsum(n) - n, n) + first[edge]
        slope = (high[edge, 0] - low[edge, 0]) / np.maximum(high[edge, 1] - low[edge, 1], 1e-30)
        column = np.clip(np.ceil(low[edge, 0] + (row - low[edge, 1]) * slope), 0, columns).astype(int)
        turns = np.bincount(row * (columns + 1) + column, np.where(rises[edge], 1.0, -1.0), rows * (columns + 1))
        winding = np.cumsum(turns.reshape(rows, columns + 1), axis=1)[:, :columns]
        return np.abs(winding) > 0.5

    def difference(self, other):
        wrong = self.on ^ other.on
        rows, columns = np.nonzero(wrong)
        near = [(rows + y).clip(0, self.shape[0] - 1) * self.shape[1] + (columns + x).clip(0, self.shape[1] - 1) for y in (-1, 0, 1) for x in (-1, 0, 1)]
        around = self.on.ravel()[np.array(near)]
        return [len(rows), int((around.all(axis=0) | ~around.any(axis=0)).sum())]


def around(centre, radius, start, sweep):
    """Points on an arc with both ends, so close that chords err by 0.1 um."""
    steps = max(1, math.ceil(abs(sweep) / (2 * math.acos(1 - 1e-4 / max(radius, 1e-3)))))
    return [(centre[0] + radius * math.cos(start + sweep * k / steps), centre[1] + radius * math.sin(start + sweep * k / steps)) for k in range(steps + 1)]


def turn(a, b, centre, clockwise):
    start, end = (math.atan2(p[1] - centre[1], p[0] - centre[0]) for p in (a, b))
    sweep = (end - start) % (2 * math.pi) or 2 * math.pi
    return math.dist(a, centre), start, sweep - 2 * math.pi if clockwise else sweep


def outlines(p):
    """Closed lines around a primitive of gerbonara, whose own conversion skews turned
    rectangles."""
    if isinstance(p, gp.Circle):
        return [around((p.x, p.y), p.r, 0, 2 * math.pi)]
    if isinstance(p, gp.Line):
        across = math.atan2(p.y2 - p.y1, p.x2 - p.x1) + math.pi / 2
        return [around((p.x1, p.y1), p.width / 2, across, math.pi) + around((p.x2, p.y2), p.width / 2, across - math.pi, math.pi)]
    if isinstance(p, gp.Arc):
        centre, r = (p.cx, p.cy), p.width / 2
        radius, start, sweep = turn((p.x1, p.y1), (p.x2, p.y2), centre, p.clockwise)
        pieces, step = [], math.pi / 3
        for k in range(math.ceil(abs(sweep) / step)):  # so that no piece covers itself
            begin, part = start + math.copysign(k * step, sweep), min(step, abs(sweep) - k * step)
            part = math.copysign(part, sweep)
            pieces.append(around(centre, radius + r, begin, part) + around(centre, max(radius - r, 0), begin + part, -part))
        return pieces + [around(end, r, 0, 2 * math.pi) for end in ((p.x1, p.y1), (p.x2, p.y2))]
    if isinstance(p, gp.Rectangle):
        s, c = math.sin(p.rotation), math.cos(p.rotation)
        corners = [(x * p.w / 2, y * p.h / 2) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        return [[(p.x + c * x - s * y, p.y + s * x + c * y) for x, y in corners]]
    if isinstance(p, gp.ArcPoly):
        points = []
        for a, b, (clockwise, centre) in p.segments:
            points += [a] if clockwise is None else around(centre, *turn(a, b, centre, clockwise))
        return [points]
    raise TypeError(p)


def counterclockwise(ring):
    x, y = np.asarray(ring, float).T
    area = (x * np.roll(y, -1) - np.roll(x, -1) * y).sum()
    return ring if area >= 0 else ring[::-1]


def by_gerbonara(path, kind, window, step):
    with open(path, encoding="latin-1") as file:
        text = file.read()
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        if kind == "drill":
            image = ExcellonFile.from_string(text)
        else:
            image = GerberFile.from_string(re.sub(r"(?m)^G04 #@! (T[FAOD].*)\*$", r"%\1*%", text))
        grid, rings, dark = Grid(window, step), [], True
        for thing in image.objects:
            for p in thing.to_primitives(MM):
                if bool(p.polarity_dark) != dark:
                    grid.on[grid.cover(rings)] = dark
                    rings, dark = [], bool(p.polarity_dark)
                rings += [counterclockwise(o) for o in outlines(p) if len(o) > 2]
        grid.on[grid.cover(rings)] = dark
    return grid


def by_gerbv(path, window, step):
    grid = Grid(window, step)
    dpi = round(25.4 / step)
    size = "x".join(f"{(n + 0.5) / dpi:.6f}" for n in reversed(grid.shape))
    with tempfile.TemporaryDirectory() as folder:
        out = os.path.join(folder, "out.png")
        origin = "x".join(f"{v / 25.4:.6f}" for v in window[:2])
        picture = ["-x", "png", f"-D{dpi}", "-B0", "-b#000000", "-f#ffffff", f"-O{origin}", f"-W{size}"]
        run = subprocess.run(["gerbv", *picture, "-o", out, path], capture_output=True, text=True)
        if not os.path.exists(out):
            return f"{run.stdout}{run.stderr}"
        seen = np.asarray(Image.open(out))[::-1, :, 0] > 127
    grid.on = seen[: grid.shape[0], : grid.shape[1]]
    return grid if grid.on.shape == grid.shape else f"picture of {seen.shape} pixels"


def picture(path, grids):
    """Red: only here, green: only the referee, white: both."""
    layers = [g.on if isinstance(g, Grid) else np.zeros(grids[0].shape, bool) for g in grids]
    Image.fromarray((np.dstack(layers + layers[-1:])[::-1] * 255).astype(np.uint8)).save(path)


def main():
    answer, sys.stdout = sys.stdout, sys.stderr  # gerbonara prints
    with open(sys.argv[1]) as file:
        jobs = json.load(file)
    out = []
    for job in jobs:
        mine = Grid(job["window"], job["step"])
        mine.on = mine.cover(job["rings"])
        result = {"name": job["name"], "covered_mm2": float(mine.on.sum() * job["step"] ** 2)}
        for name, draw in (("gerbonara", lambda: by_gerbonara(job["path"], job["kind"], job["window"], job["step"])), ("gerbv", lambda: by_gerbv(job["path"], job["window"], job["step"]))):
            if name == "gerbv" and not shutil.which(name):
                result[name] = None
                continue
            try:
                grid = draw()
            except Exception as e:
                grid = f"{type(e).__name__}: {e}"
            result[name] = mine.difference(grid) if isinstance(grid, Grid) else grid[:300]
            if "picture" in job and result[name] != [0, 0]:
                picture(f"{job['picture']}-{name}.png", [mine, grid])
        out.append(result)
    json.dump(out, answer)


main()
