import sys,os,glob,itertools
sys.path.insert(0,os.environ['NIHILO_REPO']+'/crates/nihilo-mech/tests')
import numpy as np, trimesh
from OCP.BRepExtrema import BRepExtrema_DistShapeShape
from OCP.STEPControl import STEPControl_Reader
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.TopAbs import TopAbs_SOLID,TopAbs_SHELL
from OCP.TopoDS import TopoDS
from bodies import Body,count,cylinder,rounded
from OCP.BRep import BRep_Tool
from OCP.TopExp import TopExp_Explorer
def load(p):
    r=STEPControl_Reader(); assert int(r.ReadFile(p))==1; r.TransferRoots(); s=r.OneShape()
    e=TopExp_Explorer(s,TopAbs_SHELL); sh=e.Current()
    closed=BRep_Tool.IsClosed_s(sh); return Body(s,os.path.basename(p)),BRepCheck_Analyzer(s).IsValid(),closed,count(s,TopAbs_SOLID)
def dist(a,b): 
    d=BRepExtrema_DistShapeShape(a.shape,b.shape); return d.Value()
def pk(d):
    out={}
    for p in sorted(glob.glob(d+'/mechanics/*.step')+glob.glob(d+'/test/*.step')):
        b,ok,cl,n=load(p); m=trimesh.load(p[:-5]+'.stl'); v=b.volume()
        print(os.path.basename(p),'valid',ok,'closed',cl,'solids',n,'vol',round(v,1),'stl',m.is_watertight,m.is_winding_consistent,round(m.volume,1),'box',[round(x,2) for x in (*b.low,*b.high)],'boxdiff',round(float(np.abs(m.bounds-np.array([b.low,b.high])).max()),4))
        out[os.path.basename(p)[:-5]]=b
    return out
