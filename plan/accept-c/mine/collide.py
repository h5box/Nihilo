"""Turns one joint after the other through its whole range (others at 0, and some poses) and tells which parts go into each other. VTK."""
import pickle, numpy as np, trimesh, math, sys, itertools
import vtk
from vtk.util import numpy_support as ns
sys.path.insert(0,"mine")
out, parts = pickle.load(open("mine/meshes.pkl","rb"))
LINKS=["base","turret","upper","fore","nod","aside"]
def rx(a): c,s=math.cos(a),math.sin(a); return np.array([[1,0,0],[0,c,-s],[0,s,c]])
def ry(a): c,s=math.cos(a),math.sin(a); return np.array([[c,0,s],[0,1,0],[-s,0,c]])
def rz(a): c,s=math.cos(a),math.sin(a); return np.array([[c,-s,0],[s,c,0],[0,0,1]])
def T(r=np.eye(3),p=(0,0,0)):
    m=np.eye(4); m[:3,:3]=r; m[:3,3]=p; return m
REL={"turret":T(p=(0,0,125.5)),"upper":T(rx(math.pi)@ry(math.pi/2),(47.5,0,74)),"fore":T(p=(120,0,1)),"nod":T(p=(120,0,30.425)),"aside":T(rx(math.pi/2),(59.5,0,0))}
def fk(q):
    """q in degrees: turn shoulder elbow nod aside"""
    m=np.eye(4); r={"base":m}
    for l,a in zip(LINKS[1:],q):
        m=m@REL[l]@T(rz(math.radians(a))); r[l]=m
    return r
F0=fk((0,)*5)
def poly(v,f):
    p=vtk.vtkPolyData(); pts=vtk.vtkPoints(); pts.SetData(ns.numpy_to_vtk(v.astype(np.float64),deep=1)); p.SetPoints(pts)
    c=np.hstack([np.full((len(f),1),3),f]).astype(np.int64).ravel(); ca=vtk.vtkCellArray(); ca.SetCells(len(f),ns.numpy_to_vtkIdTypeArray(c,deep=1)); p.SetPolys(ca); return p
SKIP=("InsertM3","InsertM4","Roller","OutputPin","Ball61805","Ball61800","Ball61811","Disc","Crank","CrankCap","Magnet")
P=[]
def cyl(r,h0,h1,n=48):
    m=trimesh.creation.cylinder(radius=r,height=h1-h0,sections=n); m.apply_translation((0,0,(h0+h1)/2)); return m
for link,n,m in out:
    if n in SKIP: continue
    v,f=parts[n]; v=trimesh.transform_points(v,m)
    v=trimesh.transform_points(v,np.linalg.inv(F0[link]))  # in the frame of the link
    P.append([link,n,v,f])
def add(link,name,mesh,world):
    v=trimesh.transform_points(np.asarray(mesh.vertices),world); v=trimesh.transform_points(v,np.linalg.inv(F0[link])); P.append([link,name,v,np.asarray(mesh.faces)])
class Pair:
    def __init__(s,a,b):
        s.a,s.b=a,b; s.f=vtk.vtkCollisionDetectionFilter(); s.f.SetInputData(0,poly(a[2],a[3])); s.f.SetInputData(1,poly(b[2],b[3]))
        s.ta,s.tb=vtk.vtkTransform(),vtk.vtkTransform(); s.f.SetTransform(0,s.ta); s.f.SetTransform(1,s.tb); s.f.SetBoxTolerance(0); s.f.SetCellTolerance(0); s.f.SetNumberOfCellsPerNode(2); s.f.SetCollisionModeToAllContacts()
    def hits(s,F):
        for t,l in ((s.ta,s.a[0]),(s.tb,s.b[0])):
            t.SetMatrix(F[l].ravel().tolist())
        s.f.Update(); return s.f.GetNumberOfContacts()
def pairs(skip_adjacent=False):
    r=[]
    for a,b in itertools.combinations(P,2):
        if a[0]==b[0]: continue
        r.append(Pair(a,b))
    return r
def runs(xs):
    """list of angles -> ranges"""
    s=[]; 
    for x in xs:
        if s and x-s[-1][1]<=STEP+1e-6: s[-1][1]=x
        else: s.append([x,x])
    return ", ".join(f"{a:g}..{b:g}" for a,b in s)
if __name__=="__main__":
    STEP=5
    PR=pairs()
    print(len(P),"parts",len(PR),"pairs")
    base={p:p.hits(F0) for p in PR}
    print("touching at 0:",[(p.a[0]+"/"+p.a[1],p.b[0]+"/"+p.b[1],c) for p,c in base.items() if c])
    for j,(name,lim) in enumerate((("turn",170),("shoulder",100),("elbow",150),("nod",100),("aside",100))):
        res={}
        for a in np.arange(-lim,lim+1e-6,STEP):
            q=[0]*5; q[j]=a; F=fk(q)
            for p in PR:
                ia,ib=LINKS.index(p.a[0]),LINKS.index(p.b[0])
                if (ia<=j)==(ib<=j): continue
                if p.hits(F): res.setdefault((p.a[0]+"/"+p.a[1],p.b[0]+"/"+p.b[1]),[]).append(a)
        print(name)
        for k,v in res.items(): print("   ",k,runs(v))
