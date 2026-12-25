"""Reads machine.step with OpenCASCADE, gives every part of every link as a mesh in the frame of the table (all joints at 0)."""
import sys, pickle, numpy as np
from OCP.STEPCAFControl import STEPCAFControl_Reader
from OCP.TDocStd import TDocStd_Document
from OCP.TCollection import TCollection_ExtendedString
from OCP.XCAFApp import XCAFApp_Application
from OCP.XCAFDoc import XCAFDoc_DocumentTool, XCAFDoc_ShapeTool
from OCP.TDF import TDF_Label
from OCP.collections import Sequence_TDF_Label as TDF_LabelSequence
from OCP.TDataStd import TDataStd_Name
from OCP.TopLoc import TopLoc_Location
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.TopExp import TopExp_Explorer
from OCP.TopAbs import TopAbs_FACE, TopAbs_REVERSED
from OCP.TopoDS import TopoDS
from OCP.BRep import BRep_Tool
import trimesh

def name(l):
    n = TDataStd_Name()
    return n.Get().ToExtString() if l.FindAttribute(TDataStd_Name.GetID_s(), n) else "?"

def mesh(shape, tol=0.1):
    BRepMesh_IncrementalMesh(shape, tol, False, 0.3, True)
    vs, fs, off = [], [], 0
    ex = TopExp_Explorer(shape, TopAbs_FACE)
    while ex.More():
        f = TopoDS.Face_s(ex.Current()) if hasattr(TopoDS, "Face_s") else TopoDS.Face(ex.Current())
        loc = TopLoc_Location()
        t = BRep_Tool.Triangulation_s(f, loc)
        if t is not None:
            tr = loc.Transformation()
            for i in range(1, t.NbNodes()+1):
                p = t.Node(i).Transformed(tr); vs.append((p.X(), p.Y(), p.Z()))
            rev = f.Orientation() == TopAbs_REVERSED
            for i in range(1, t.NbTriangles()+1):
                a, b, c = t.Triangle(i).Get()
                fs.append((off+a-1, off+c-1, off+b-1) if rev else (off+a-1, off+b-1, off+c-1))
            off += t.NbNodes()
        ex.Next()
    return trimesh.Trimesh(np.array(vs), np.array(fs), process=True)

app = XCAFApp_Application.GetApplication_s()
doc = TDocStd_Document(TCollection_ExtendedString("x"))
r = STEPCAFControl_Reader(); r.SetNameMode(True)
r.ReadFile(sys.argv[1]); r.Transfer(doc)
st = XCAFDoc_DocumentTool.ShapeTool_s(doc.Main())
free = TDF_LabelSequence(); st.GetFreeShapes(free)
out = []
cache = {}
def walk(label, loc, link, depth):
    comps = TDF_LabelSequence()
    XCAFDoc_ShapeTool.GetComponents_s(label, comps, False)
    for i in range(1, comps.Length()+1):
        c = comps.Value(i)
        ref = TDF_Label(); XCAFDoc_ShapeTool.GetReferredShape_s(c, ref)
        l2 = loc.Multiplied(XCAFDoc_ShapeTool.GetLocation_s(c))
        n = name(ref)
        if XCAFDoc_ShapeTool.IsAssembly_s(ref):
            walk(ref, l2, n, depth+1)
        else:
            if n not in cache:
                cache[n] = mesh(XCAFDoc_ShapeTool.GetShape_s(ref))
            t = l2.Transformation()
            m = np.eye(4)
            for a in range(3):
                for b in range(4): m[a, b] = t.Value(a+1, b+1)
            out.append((link, n, m))
for i in range(1, free.Length()+1):
    walk(free.Value(i), TopLoc_Location(), "?", 0)
pickle.dump((out, {k: (v.vertices, v.faces) for k, v in cache.items()}), open(sys.argv[2], "wb"))
for link, n, m in out:
    if n in ("InsertM3", "Roller", "OutputPin", "InsertM4"): continue
    v = trimesh.transform_points(cache[n].vertices, m)
    print(link, n, np.round(v.min(0), 2), np.round(v.max(0), 2))
