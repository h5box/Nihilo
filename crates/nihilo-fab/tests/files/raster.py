"""Pictures of boards: polygons drawn on a grid, and what gerbonara and gerbv make of
a file. Shared by the scripts beside it."""
import json, math, os, re, subprocess, sys, warnings

try:
    import numpy as np
    from PIL import Image
    from gerbonara import ExcellonFile, GerberFile, MM
    from gerbonara import graphic_primitives as gp
    from gerbonara.graphic_objects import Region
    from scipy import ndimage
except ImportError:
    print("missing")
    sys.exit(0)

Image.MAX_IMAGE_PIXELS = None
MARGIN = 1.27  # mm around the board, as sockets reach over its edge; 0.05 inches


class Grid:
    """A picture; a pixel is set when its centre is covered."""

    def __init__(self, size, step):
        self.step, self.size = step, size
        self.columns = round((size[0] + 2 * MARGIN) / step)
        self.rows = round((size[1] + 2 * MARGIN) / step)
        self.on = np.zeros((self.rows, self.columns), bool)

    def fill(self, rings, dark=True):
        """Even-odd: rings inside each other are holes."""
        a = np.concatenate([np.asarray(r, float) for r in rings]) + MARGIN
        b = np.concatenate([np.roll(np.asarray(r, float), -1, axis=0) for r in rings]) + MARGIN
        a, b = a / self.step - 0.5, b / self.step - 0.5  # centre of pixel n is at n
        up = np.where((a[:, 1] <= b[:, 1])[:, None], a, b)
        down = np.where((a[:, 1] <= b[:, 1])[:, None], b, a)
        first, last = np.ceil(up[:, 1]).astype(int), np.ceil(down[:, 1]).astype(int)
        first, last = np.clip(first, 0, self.rows), np.clip(last, 0, self.rows)
        n = np.maximum(last - first, 0)
        if n.sum() == 0:
            return
        edge = np.repeat(np.arange(len(n)), n)
        row = np.arange(n.sum()) - np.repeat(np.cumsum(n) - n, n) + first[edge]
        slope = (down[edge, 0] - up[edge, 0]) / (down[edge, 1] - up[edge, 1])
        column = np.ceil(up[edge, 0] + (row - up[edge, 1]) * slope).astype(int)
        column = np.clip(column, 0, self.columns)
        r0, r1, c0, c1 = row.min(), row.max() + 1, column.min(), column.max() + 1
        turns = np.zeros((r1 - r0, c1 - c0), np.uint8)
        np.add.at(turns, (row - r0, column - c0), 1)
        inside = np.logical_xor.accumulate(turns & 1, axis=1).astype(bool)[:, : self.columns - c0]
        self.on[r0:r1, c0 : c0 + inside.shape[1]][inside] = dark

    def difference(self, other):
        """Pixels that differ, and those that differ away from the edges of `self`."""
        rows, columns = np.nonzero(self.on ^ other.on)
        near = [(rows + dy).clip(0, self.rows - 1) * self.columns + (columns + dx).clip(0, self.columns - 1) for dy in (-1, 0, 1) for dx in (-1, 0, 1)]
        around = self.on.ravel()[np.array(near)]
        return len(rows), int((around.all(axis=0) | ~around.any(axis=0)).sum())


def around(centre, radius, start, sweep):
    """Points on an arc with both ends, so close that chords err by 0.05 um."""
    steps = max(1, math.ceil(abs(sweep) / (2 * math.acos(1 - 5e-5 / max(radius, 1e-3)))))
    return [(centre[0] + radius * math.cos(start + sweep * k / steps), centre[1] + radius * math.sin(start + sweep * k / steps)) for k in range(steps + 1)]


def turn(a, b, centre, clockwise):
    """Radius, begin and sweep of an arc; without a sweep it is a full circle (4.7.2)."""
    start, end = (math.atan2(p[1] - centre[1], p[0] - centre[0]) for p in (a, b))
    sweep = (end - start) % (2 * math.pi) or 2 * math.pi
    return math.dist(a, centre), start, sweep - 2 * math.pi if clockwise else sweep


def outlines(p):
    """Polygons that cover a primitive of gerbonara, whose own conversion skews
    rectangles."""
    if isinstance(p, gp.Circle):
        return [around((p.x, p.y), p.r, 0, 2 * math.pi)]
    if isinstance(p, gp.Line):
        across = math.atan2(p.y2 - p.y1, p.x2 - p.x1) + math.pi / 2
        return [around((p.x1, p.y1), p.width / 2, across, math.pi) + around((p.x2, p.y2), p.width / 2, across - math.pi, math.pi)]
    if isinstance(p, gp.Arc):
        centre, r = (p.cx, p.cy), p.width / 2
        radius, start, sweep = turn((p.x1, p.y1), (p.x2, p.y2), centre, p.clockwise)
        band = around(centre, radius + r, start, sweep) + around(centre, radius - r, start + sweep, -sweep)
        return [band] + [around(end, r, 0, 2 * math.pi) for end in ((p.x1, p.y1), (p.x2, p.y2))]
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


def strict(parse, *args):
    """Runs a reader of gerbonara and returns its warnings as well."""
    with warnings.catch_warnings(record=True) as said:
        warnings.simplefilter("always")
        return parse(*args), [str(w.message) for w in said]


def contents(path):
    with open(path, encoding="ascii") as file:
        return file.read()


def read(path):
    """A file as gerbonara sees it. Attributes in comments mean the same as attributes in
    commands (5.1.1), but gerbonara only knows the latter."""
    text = contents(path)
    if path.endswith(".drl"):
        return strict(ExcellonFile.from_string, text)
    _, said = strict(GerberFile.from_string, text)
    image, more = strict(GerberFile.from_string, re.sub(r"(?m)^G04 #@! (T[FAOD].*)\*$", r"%\1*%", text))
    return image, said + more


def draw(image, size, step):
    """In the order of the file, dark and clear."""
    grid = Grid(size, step)
    for thing in image.objects:
        for p in thing.to_primitives(MM):
            for polygon in outlines(p):
                grid.fill([polygon], p.polarity_dark)
    return grid


def gerbv(path, size, step):
    """The same file drawn by gerbv, and what it had to say."""
    out, grid = f"{path}.png", Grid(size, step)
    dpi = round(25.4 / step)
    window = "x".join(f"{(pixels + 0.5) / dpi:.6f}" for pixels in (grid.columns, grid.rows))
    picture = ["-x", "png", f"-D{dpi}", "-B0", "-b#000000", "-f#ffffff", "-O-0.05x-0.05", f"-W{window}"]
    run = subprocess.run(["gerbv", *picture, "-o", out, path], capture_output=True, text=True)
    if not os.path.exists(out):
        raise SystemExit(f"gerbv {path}: {run.stdout}{run.stderr}")
    seen = np.asarray(Image.open(out))[::-1, :, 0] > 127
    os.remove(out)
    grid.on = seen[: grid.rows, : grid.columns]
    assert grid.on.shape == (grid.rows, grid.columns)
    return grid, (run.stdout + run.stderr).split("\n")
