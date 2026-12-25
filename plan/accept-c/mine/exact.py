"""The shoulder turns, the exact solids of Stand and of the elbow's drive are cut with each other (OpenCASCADE, no triangles)."""
import sys, math, numpy as np
from OCP.STEPCAFControl import STEPCAFControl_Reader
from OCP.TDocStd import TDocStd_Document
from OCP.TCollection import TCollection_ExtendedString
from OCP.XCAFApp import XCAFApp_Application
from OCP.XCAFDoc import XCAFDoc_DocumentTool, XCAFDoc_ShapeTool
from OCP.TDF import TDF_Label
from OCP.collections import Sequence_TDF_Label
from OCP.TDataStd import TDataStd_Name
from OCP.TopLoc import TopLoc_Location
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common
from OCP.BRepExtrema import BRepExtrema_DistShapeShape
from OCP.GProp import GProp_GProps
from OCP.BRepGProp import BRepGProp
from OCP.gp import gp_Trsf, gp_Ax1, gp_Pnt, gp_Dir
from OCP.BRepBuilderAPI import BRepBuilderAPI_Transform
from OCP.Bnd import Bnd_Box
from OCP.BRepBndLib import BRepBndLib
def name(l):
    n = TDataStd_Name(); return n.Get().ToExtString() if l.FindAttribute(TDataStd_Name.GetID_s(), n) else "?"
app = XCAFApp_Application.GetApplication_s(); doc = TDocStd_Document(TCollection_ExtendedString("x"))
r = STEPCAFControl_Reader(); r.SetNameMode(True); r.ReadFile("examples/arm6/build/solids/machine.step"); r.Transfer(doc)
st = XCAFDoc_DocumentTool.ShapeTool_s(doc.Main()); free = Sequence_TDF_Label(); st.GetFreeShapes(free)
parts = []
def walk(label, loc, link):
    comps = Sequence_TDF_Label(); XCAFDoc_ShapeTool.GetComponents_s(label, comps, False)
    for i in range(1, comps.Length() + 1):
        c = comps.Value(i); ref = TDF_Label(); XCAFDoc_ShapeTool.GetReferredShape_s(c, ref)
        l2 = loc.Multiplied(XCAFDoc_ShapeTool.GetLocation_s(c)); n = name(ref)
        if XCAFDoc_ShapeTool.IsAssembly_s(ref): walk(ref, l2, n)
        else: parts.append((link, n, XCAFDoc_ShapeTool.GetShape_s(ref).Moved(l2)))
for i in range(1, free.Length() + 1): walk(free.Value(i), TopLoc_Location(), "?")
def one(link, n): return [s for l, m, s in parts if m == n and l == link][0]
stand = one("turret", "Stand")
def turned(s, deg):
    t = gp_Trsf(); t.SetRotation(gp_Ax1(gp_Pnt(0, 0, 199.5), gp_Dir(1, 0, 0)), math.radians(-deg)); return BRepBuilderAPI_Transform(s, t, True).Shape()
def volume(s): g = GProp_GProps(); BRepGProp.VolumeProperties_s(s, g); return g.Mass()
for q in (55, 60, 61, 62, 65, 69, 73, 76, 77, 80, 90, -69):
    res = []
    for n in ("Housing", "BackPlate"):
        s = turned(one("upper", n), q); d = BRepExtrema_DistShapeShape(stand, s).Value()
        v = volume(BRepAlgoAPI_Common(stand, s).Shape()) if d < 1e-6 else 0
        b = Bnd_Box(); BRepBndLib.Add_s(s, b)
        res.append(f"{n}: distance {d:.2f} mm, common {v:.0f} mm3")
    print(q, "deg:", "; ".join(res), flush=True)
