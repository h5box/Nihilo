"""Lists all cylindrical faces of a STEP file: axis, radius, place, length - read with OpenCASCADE."""
import sys, math
from OCP.STEPControl import STEPControl_Reader
from OCP.TopExp import TopExp_Explorer
from OCP.TopAbs import TopAbs_FACE, TopAbs_SOLID
from OCP.TopoDS import TopoDS
from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.GeomAbs import GeomAbs_Cylinder, GeomAbs_Cone, GeomAbs_Plane
from OCP.BRepBndLib import BRepBndLib
from OCP.Bnd import Bnd_Box

def load(path):
    r = STEPControl_Reader(); r.ReadFile(path); r.TransferRoots(); return r.OneShape()

def cyl(shape):
    out = []
    ex = TopExp_Explorer(shape, TopAbs_FACE)
    while ex.More():
        f = TopoDS.Face_s(ex.Current()) if hasattr(TopoDS, "Face_s") else TopoDS.Face(ex.Current())
        s = BRepAdaptor_Surface(f)
        b = Bnd_Box(); BRepBndLib.Add_s(f, b) if hasattr(BRepBndLib, "Add_s") else BRepBndLib.Add(f, b)
        a_, b_ = b.CornerMin(), b.CornerMax(); x0, y0, z0, x1, y1, z1 = a_.X(), a_.Y(), a_.Z(), b_.X(), b_.Y(), b_.Z()
        if s.GetType() == GeomAbs_Cylinder:
            c = s.Cylinder(); p = c.Axis().Location(); d = c.Axis().Direction()
            inside = f.Orientation().name if hasattr(f.Orientation(), "name") else str(f.Orientation())
            out.append(("cyl", round(c.Radius()*2, 3), (round(p.X(),2), round(p.Y(),2), round(p.Z(),2)), (round(d.X(),2), round(d.Y(),2), round(d.Z(),2)), (round(x0,2), round(y0,2), round(z0,2), round(x1,2), round(y1,2), round(z1,2)), inside))
        elif s.GetType() == GeomAbs_Cone:
            c = s.Cone(); p = c.Axis().Location(); d = c.Axis().Direction()
            out.append(("cone", round(c.RefRadius()*2, 3), (round(p.X(),2), round(p.Y(),2), round(p.Z(),2)), (round(d.X(),2), round(d.Y(),2), round(d.Z(),2)), (round(x0,2), round(y0,2), round(z0,2), round(x1,2), round(y1,2), round(z1,2)), round(math.degrees(c.SemiAngle()),1)))
        ex.Next()
    return out

if __name__ == "__main__":
    for path in sys.argv[1:]:
        print("===", path)
        for c in sorted(cyl(load(path)), key=lambda c: (c[0], c[1], c[4][2])):
            print(c)
