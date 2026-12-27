"""Writes the pieces of the blower to examples/blower/skins, STL in millimetres, each where it stands in the machine.
python make.py [name ..]   needs numpy, scipy, fast_simplification and manifold3d 4"""
import sys
from pathlib import Path

import numpy as np

import extra
import handle
import skin
import tube
from size import placed
from surface import fewer, raw

SKINS = Path(__file__).resolve().parents[2] / "examples/blower/skins"
MOST = 24000  # triangles of one piece: `nihilo view` shows a coarser one of more than 25 000
SMOOTH = "shell", "foot", "bill"  # no two triangles of theirs lie in one plane, except by chance


def pieces():
    body = skin.shell(handle.cuts())
    for name in "guard core spinner nut impeller bell windings base stator tail lip".split():
        yield name, placed(getattr(tube, name)())
    for name in "shell strip lights".split():
        yield name, getattr(handle, name)(body)
    for name in "ring button tray foot".split():
        yield name, getattr(handle, name)()
    yield "bill", extra.bill()
    yield "cup", extra.cup(body)


def write(path, m):
    p, t = raw(m)
    q = p.astype("<f4")[t]
    q = q[(q[:, 0] != q[:, 1]).any(1) & (q[:, 1] != q[:, 2]).any(1) & (q[:, 2] != q[:, 0]).any(1)]
    n = np.cross(q[:, 1] - q[:, 0], q[:, 2] - q[:, 0])
    n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)
    out = np.zeros(len(q), [("n", "<f4", 3), ("p", "<f4", (3, 3)), ("more", "<u2")])
    out["n"], out["p"] = n, q
    path.write_bytes(b"blower, mm".ljust(80) + np.uint32(len(q)).tobytes() + out.tobytes())


if __name__ == "__main__":
    SKINS.mkdir(parents=True, exist_ok=True)
    total = 0
    for name, m in pieces():
        if sys.argv[1:] and name not in sys.argv[1:]:
            continue
        m = fewer(m.simplify(0.001 if name in SMOOTH else 0.01), MOST)
        assert m.status().name == "NoError" and len(m.decompose()) == 1, name
        write(SKINS / f"{name}.stl", m)
        total += m.volume() / 1000
        print(f"{name:9} {m.num_tri():6} triangles {m.volume() / 1000:6.2f} cm3")
