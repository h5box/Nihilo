"""Reads STEP files with OpenCASCADE and prints what it thinks of them."""
import json, sys

try:
    from OCP.Bnd import Bnd_Box
    from OCP.BRepBndLib import BRepBndLib
    from OCP.BRepCheck import BRepCheck_Analyzer
    from OCP.BRepGProp import BRepGProp
    from OCP.GProp import GProp_GProps
    from OCP.IFSelect import IFSelect_RetDone
    from OCP.STEPControl import STEPControl_Reader
    from OCP.TopAbs import TopAbs_FACE, TopAbs_SOLID
    from OCP.TopExp import TopExp_Explorer
except ImportError:
    print("missing")
    sys.exit()


# Same numbers as nihilo-mech/tests/step.py, and what a body weighs.

def count(shape, kind):
    n, e = 0, TopExp_Explorer(shape, kind)
    while e.More():
        n += 1
        e.Next()
    return n


out = []
for path in sys.argv[1:]:
    reader = STEPControl_Reader()
    if reader.ReadFile(path) != IFSelect_RetDone:
        out.append({"valid": False})
        continue
    reader.TransferRoots()
    shape = reader.OneShape()
    g = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, g, 1e-10)  # at 1e-6 the inertia is off by 3e-6
    a = GProp_GProps()
    BRepGProp.SurfaceProperties_s(shape, a, 1e-10)
    centre, m = g.CentreOfMass(), g.MatrixOfInertia()
    box = Bnd_Box()
    BRepBndLib.AddOptimal_s(shape, box, False, False)
    out.append({
        "valid": BRepCheck_Analyzer(shape).IsValid(),
        "volume": g.Mass(),
        "area": a.Mass(),
        "centre": [centre.X(), centre.Y(), centre.Z()],
        "inertia": [m.Value(*i) for i in ((1, 1), (2, 2), (3, 3), (1, 2), (1, 3), (2, 3))],
        "solids": count(shape, TopAbs_SOLID),
        "faces": count(shape, TopAbs_FACE),
        "box": [v() for p in (box.CornerMin(), box.CornerMax()) for v in (p.X, p.Y, p.Z)],
    })
print(json.dumps(out))
