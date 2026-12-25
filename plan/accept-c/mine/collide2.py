"""Finer: where contact of the wrist begins, and shoulder x elbow, elbow x nod x aside."""
import sys; sys.path.insert(0,"mine")
import warnings; warnings.filterwarnings("ignore")
import collide; from collide import *
collide.STEP=0.5
PR=pairs()
def find(q):
    F=fk(q); return [(p.a[0]+"/"+p.a[1],p.b[0]+"/"+p.b[1]) for p in PR if p.hits(F)]
wr=[p for p in PR if p.a[0] in("fore","nod","aside") and p.b[0] in("fore","nod","aside")]
def rng(j,xs,sel):
    r={}
    for a in xs:
        q=[0]*5; q[j]=a; F=fk(q)
        for p in sel:
            if p.hits(F): r.setdefault((p.a[0]+"/"+p.a[1],p.b[0]+"/"+p.b[1]),[]).append(a)
    return r
for j,xs in ((3,np.concatenate([np.arange(-100,-88,.5),np.arange(88,100.1,.5)])),(4,np.concatenate([np.arange(-100,-78,.5),np.arange(78,100.1,.5)]))):
    for k,v in rng(j,xs,wr).items(): print("nod" if j==3 else "aside",k,collide.runs(v),flush=True)
print("shoulder x elbow, others 0: what meets (base and turret against the forearm and what hangs on it); also the table z<0",flush=True)
sel=[p for p in PR if p.a[0] in("base","turret") and p.b[0] in("fore","nod","aside")]
low=[p for p in P if p[0] in("upper","fore","nod","aside")]
for s in range(-100,101,20):
    line=[]
    for e in range(-150,151,10):
        F=fk([0,s,e,0,0]); h={p.a[1]+"-"+p.b[1] for p in sel if p.hits(F)}
        z=min(trimesh.transform_points(p[2],F[p[0]])[:,2].min() for p in low)
        line.append("X" if h else ("t" if z<0 else "."))
    print(f"shoulder {s:5d}: elbow -150..150: {''.join(line)}",flush=True)
print("elbow x aside, nod 0 and +-90: wrist against the upper arm and its drive",flush=True)
sel=[p for p in PR if p.a[0]=="upper" and p.b[0] in("nod","aside")]
for nod in (0,90,-90):
    for a in (-80,-40,0,40,80):
        line=[]
        for e in range(-150,151,10):
            F=fk([0,0,e,nod,a]); line.append("X" if any(p.hits(F) for p in sel) else ".")
        print(f"nod {nod:4d} aside {a:4d}: elbow -150..150: {''.join(line)}",flush=True)
