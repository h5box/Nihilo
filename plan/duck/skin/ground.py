#!/usr/bin/env python3
"""Where the shells of the duck meet the ground when it lies or falls: `pad` for the links of examples/duck/hw/main.nhl.

    ground.py [PROJECT]

For each link with shells the point of them that lies farthest out in each of 26 directions, evenly round about; of two that are less than APART
from each other the one that is farther out. A pad is a ball just within that point. Between the points the shells bulge by a few millimetres
more than the balls tell. Prints one line for each link. Needs numpy.
"""
import itertools
import re
import sys
from pathlib import Path

import numpy as np

RADIUS, APART = 4.0, 18.0  # mm
WAYS = [np.array(w) / np.linalg.norm(w) for w in itertools.product((-1, 0, 1), repeat=3) if any(w)]
LINKS = {"trunk": "Trunk", "head": "Head", "left_thigh": "LeftThigh", "left_shank": "LeftShank", "right_thigh": "RightThigh", "right_shank": "RightShank"}


def corners(path):
    """The corners of a binary STL, mm."""
    data = path.read_bytes()
    n = int.from_bytes(data[80:84], "little")
    kind = np.dtype([("normal", "<f4", 3), ("at", "<f4", (3, 3)), ("rest", "<u2")])
    return np.frombuffer(data, kind, n, 84)["at"].reshape(-1, 3).astype(float)


def shells(project, source, assembly):
    """All shells of a link where its frame has them."""
    text = source[source.index(f"assembly {assembly} {{"):]
    text = text[:text.index("\n}")]
    files = dict(re.findall(r'^solid (\w+) \{ file "(skins/[^"]+)"', source, re.M))
    puts = re.findall(r"put (Skin\w+) at (\S+)mm (\S+)mm (\S+)mm", text)
    return np.vstack([corners(project / files[name]) + [float(x) for x in at] for name, *at in puts])


def main(project):
    source = (project / "hw/main.nhl").read_text()
    for link, assembly in LINKS.items():
        cloud, kept = shells(project, source, assembly), []
        middle = (cloud.min(axis=0) + cloud.max(axis=0)) / 2
        found = [(cloud[np.argmax(cloud @ way)], way) for way in WAYS]
        for at, way in sorted(found, key=lambda f: -np.linalg.norm(f[0] - middle)):
            if all(np.linalg.norm(at - other) >= APART for other, _ in kept):
                kept.append((at, way))
        places = [" ".join(f"{x:.1f}mm" for x in at - RADIUS * way + 0.0) for at, way in kept]
        print(link, "; ".join(f"pad {RADIUS:g}mm at {p}" for p in places) + ";")


if __name__ == "__main__":
    main(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[3] / "examples/duck")
