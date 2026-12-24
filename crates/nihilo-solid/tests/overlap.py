"""Cubic millimetres that two bodies share, by OpenCASCADE, for each pair of [file, 3 x 4 matrix]."""
import json, sys

try:
    from OCP.BRepAlgoAPI import BRepAlgoAPI_Common
    from OCP.BRepBuilderAPI import BRepBuilderAPI_Transform
    from OCP.BRepGProp import BRepGProp
    from OCP.GProp import GProp_GProps
    from OCP.gp import gp_Trsf
    from OCP.STEPControl import STEPControl_Reader
except ImportError:
    print("missing")
    sys.exit()

files = {}


def body(path, m):
    if path not in files:
        r = STEPControl_Reader()
        r.ReadFile(path)
        r.TransferRoots()
        files[path] = r.OneShape()
    t = gp_Trsf()
    t.SetValues(*(v for row in m for v in row))
    return BRepBuilderAPI_Transform(files[path], t, True).Shape()


out = []
for (a, ma), (b, mb) in json.load(sys.stdin):
    common = BRepAlgoAPI_Common(body(a, ma), body(b, mb))
    g = GProp_GProps()
    if common.IsDone() and not common.Shape().IsNull():
        BRepGProp.VolumeProperties_s(common.Shape(), g)
    out.append(g.Mass() if common.IsDone() else None)
print(json.dumps(out))
