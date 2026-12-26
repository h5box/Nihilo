"""Writes files that a CAD program or a modeller of free forms could have written, and says what is in them.

drawn.py DIR writes shapes into DIR; the STL that lie there already it only reads."""
import faulthandler, json, os, sys

faulthandler.enable()
try:
    import numpy as np
    import trimesh
    from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse
    from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeWire, BRepBuilderAPI_MakeEdge
    from OCP.BRepFilletAPI import BRepFilletAPI_MakeFillet
    from OCP.BRepGProp import BRepGProp
    from OCP.BRepOffsetAPI import BRepOffsetAPI_ThruSections
    from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder, BRepPrimAPI_MakeSphere
    from OCP.gp import gp_Ax2, gp_Circ, gp_Dir, gp_Elips, gp_Pnt
    from OCP.GProp import GProp_GProps
    from OCP.Interface import Interface_Static
    from OCP.STEPControl import STEPControl_AsIs, STEPControl_Writer
    from OCP.TopAbs import TopAbs_EDGE
    from OCP.TopExp import TopExp_Explorer
    from OCP.TopoDS import TopoDS
except ImportError:
    print("missing")
    sys.exit()

DIR = sys.argv[1]


def rounded(size, radius):
    shape = BRepPrimAPI_MakeBox(*size).Shape()
    fillet = BRepFilletAPI_MakeFillet(shape)
    e = TopExp_Explorer(shape, TopAbs_EDGE)
    while e.More():
        fillet.Add(radius, TopoDS.Edge(e.Current()))
        e.Next()
    return fillet.Shape()


def loft(scale):
    """An egg-like tube through ellipses: free-form sides, flat ends."""
    make = BRepOffsetAPI_ThruSections(True, False)
    for z, a, b in ((0, 30, 20), (15, 42, 28), (40, 36, 30), (60, 18, 15)):
        make.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(gp_Elips(gp_Ax2(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1)), a - scale, b - scale)).Edge()).Wire())
    make.Build()
    return make.Shape()


def hollow():
    """Two lofts in one another, open at the top and the bottom."""
    return BRepAlgoAPI_Cut(loft(0), loft(2.5)).Shape()


def cup():
    ball = BRepPrimAPI_MakeSphere(gp_Pnt(0, 0, 40), 40).Shape()
    ball = BRepAlgoAPI_Cut(ball, BRepPrimAPI_MakeSphere(gp_Pnt(0, 0, 40), 37).Shape()).Shape()
    ball = BRepAlgoAPI_Cut(ball, BRepPrimAPI_MakeBox(gp_Pnt(-50, -50, 55), 100, 100, 50).Shape()).Shape()
    post = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 1.5), gp_Dir(0, 0, 1)), 5, 30).Shape()
    return BRepAlgoAPI_Fuse(ball, post).Shape()


def exact(shape):
    g, a = GProp_GProps(), GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, g, 1e-9)
    BRepGProp.SurfaceProperties_s(shape, a, 1e-9)
    c, m = g.CentreOfMass(), g.MatrixOfInertia()
    return {"volume": g.Mass(), "area": a.Mass(), "centre": [c.X(), c.Y(), c.Z()],
            "inertia": [m.Value(*i) for i in ((1, 1), (2, 2), (3, 3), (1, 2), (1, 3), (2, 3))]}


def mesh(m):
    i = m.moment_inertia
    return {"volume": m.volume, "area": m.area, "centre": m.center_mass.tolist(), "closed": bool(m.is_watertight),
            "inertia": [i[0][0], i[1][1], i[2][2], i[0][1], i[0][2], i[1][2]]}


out = {}
for name, shape, unit in (("rounded", rounded((60, 40, 20), 4), "MM"), ("egg", loft(0), "MM"), ("hollow", hollow(), "MM"),
                          ("cup", cup(), "MM"), ("inches", rounded((60, 40, 20), 4), "INCH")):
    Interface_Static.SetCVal_s("write.step.unit", unit)
    writer = STEPControl_Writer()
    writer.Transfer(shape, STEPControl_AsIs)
    writer.Write(os.path.join(DIR, name + ".step"))
    out[name + ".step"] = exact(shape)

for name in sorted(os.listdir(DIR)):
    if name.endswith(".stl"):
        out[name] = mesh(trimesh.load(os.path.join(DIR, name)))

# As a modeller of free forms writes them: a knot, and a shell with a hollow that nothing opens.
knot = trimesh.creation.torus(30, 8, major_sections=90, minor_sections=30)
knot.vertices[:, 2] += 6 * np.sin(knot.vertices[:, 0] / 9)
shell = trimesh.util.concatenate([trimesh.creation.icosphere(4, 25), trimesh.creation.icosphere(4, 22)])
half = len(shell.faces) // 2
shell.faces[half:] = shell.faces[half:, ::-1]
for name, m in (("knot", knot), ("shell", shell)):
    m.export(os.path.join(DIR, name + ".stl"))
    with open(os.path.join(DIR, name + "-text.stl"), "w") as f:
        f.write(trimesh.exchange.stl.export_stl_ascii(m))
    out[name + ".stl"] = out[name + "-text.stl"] = mesh(m)
# Before the end: what a library does there may cost what still waits to be written.
print(json.dumps(out), flush=True)
