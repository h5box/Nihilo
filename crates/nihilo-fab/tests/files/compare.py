"""Compares board files with the geometry they were made from.

    compare.py <directory of the files> <expected.json> <step in mm>

Prints for every file: warnings of the readers, attributes, and by how much the pictures
of gerbonara and of gerbv differ from the expected polygons."""
import shutil
from concurrent.futures import ThreadPoolExecutor

from gerbonara.graphic_objects import Region
from raster import *


def plain(field):
    """Characters that are written as \\uXXXX or \\UXXXXXXXX (3.4.3)."""
    return re.sub(r"\\u([0-9A-F]{4})|\\U([0-9A-F]{8})", lambda m: chr(int(m[1] or m[2], 16)), field)


def tag(o):
    """What an object says about itself: kind, polarity, function, pin, net, part, end."""
    said = [[plain(field) for field in o.attrs.get(k, "-")] for k in (".P", ".N", ".C")]
    end = [o.x, o.y] if hasattr(o, "x") else [o.x2, o.y2]
    return [type(o).__name__, o.polarity_dark, list(dict(o.aperture.attrs).get(".AperFunction", "-"))] + said + [round(v, 6) for v in end]


def regions(path):
    """Polarity, function and net of every region, which gerbonara does not keep."""
    said, dark, out = {}, True, []
    for line in contents(path).splitlines(keepends=True):
        if m := re.fullmatch(r"G04 #@! T[AO](\.\w+),(.*)\*\n", line):
            said[m[1]] = m[2]
        elif m := re.fullmatch(r"G04 #@! TD(\.\w+)\*\n", line):
            del said[m[1]]
        elif line == "G04 #@! TD*\n":
            said = {}
        elif line.startswith("%LP"):
            dark = line[3] == "D"
        elif line == "G36*\n":
            out.append([dark, said.get(".AperFunction", "-"), plain(said.get(".N", "-"))])
    return out


def tight(path):
    """Corners of regions that are closer than 1 um to a side they do not belong to:
    a reader need not understand such a contour (4.10.3, 4.14.2)."""
    out = []
    for region in re.findall(r"G36\*\n(.*?)G37\*", contents(path), re.S):
        for contour in region.split("D02*\n")[1:]:
            a = np.array(re.findall(r"X(-?\d+)Y(-?\d+)D01", contour), float)
            along = np.roll(a, -1, axis=0) - a
            for i, corner in enumerate(a):
                t = ((corner - a) * along).sum(1) / (along**2).sum(1)
                apart = np.hypot(*(corner - a - along * np.clip(t, 0, 1)[:, None]).T)
                apart[[i, i - 1]] = np.inf
                if apart.min() < 1000:
                    out.append([*corner / 1e6, apart.min() / 1e6])
    return out


folder, expected, step = sys.argv[1], json.load(open(sys.argv[2])), float(sys.argv[3])
size = expected["size"]


def judge(name, polygons, image, said):
    path = os.path.join(folder, name)
    want = Grid(size, step)
    for p in polygons:
        want.fill(p)
    report = {"covered_mm2": float(want.on.sum() * step * step), "gerbonara": want.difference(draw(image, size, step))}
    if shutil.which("gerbv"):
        picture, words = gerbv(path, size, step)
        report["gerbv"] = want.difference(picture)
        said += [w for w in words if w.strip()]
    report["warnings"] = said
    if name.endswith(".drl"):
        report["attributes"] = [c[4:] for c in image.comments if c.startswith("#@! ")]
        ends = lambda o: [o.x, o.y, o.x, o.y] if hasattr(o, "x") else [o.x1, o.y1, o.x2, o.y2]
        report["holes"] = sorted([round(v, 4) for v in ends(o)] + [round(o.tool.diameter, 4)] for o in image.objects)
    else:
        report["attributes"] = {k: list(v) for k, v in image.file_attrs.items()}
        report["tags"] = [tag(o) for o in image.objects if not isinstance(o, Region)]
        report["regions"] = regions(path)
        report["tight"] = tight(path)
    return report


# Warnings are caught one file at a time. After that it is gerbv that computes most of
# the time, so two files at once take little longer than one.
work = [(name, polygons, *read(os.path.join(folder, name))) for name, polygons in expected["files"].items()]
with ThreadPoolExecutor(2) as pool:
    print(json.dumps(dict(zip(expected["files"], pool.map(lambda w: judge(*w), work)))))
