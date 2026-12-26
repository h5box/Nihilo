"""Subtracts one body from another, both STL, as somebody does in a CAD program: cut.py SKIN BODIES OUT. Says what it has cut."""
import json, sys

try:
    import trimesh
    from OCP.BRep import BRep_Builder
    from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
    from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeSolid, BRepBuilderAPI_Sewing
    from OCP.BRepMesh import BRepMesh_IncrementalMesh
    from OCP.StlAPI import StlAPI_Reader, StlAPI_Writer
    from OCP.TopAbs import TopAbs_SHELL
    from OCP.TopExp import TopExp_Explorer
    from OCP.TopoDS import TopoDS, TopoDS_Compound, TopoDS_Shape
except ImportError:
    print("missing")
    sys.exit()


def solids(file):
    read = TopoDS_Shape()
    StlAPI_Reader().Read(read, file)
    sewing = BRepBuilderAPI_Sewing(1e-4)
    sewing.Add(read)
    sewing.Perform()
    shells = TopExp_Explorer(sewing.SewedShape(), TopAbs_SHELL)
    while shells.More():
        yield BRepBuilderAPI_MakeSolid(TopoDS.Shell(shells.Current())).Solid()
        shells.Next()


skin, bodies, out = sys.argv[1:4]
[shape] = solids(skin)
for body in solids(bodies):
    shape = BRepAlgoAPI_Cut(shape, body).Shape()
BRepMesh_IncrementalMesh(shape, 0.1)
StlAPI_Writer().Write(shape, out)
body = trimesh.load(bodies)
print(json.dumps({"closed": bool(body.is_watertight), "volume": float(body.volume), "ends": body.bounds.tolist(), "cut": float(trimesh.load(skin).volume - trimesh.load(out).volume)}))
