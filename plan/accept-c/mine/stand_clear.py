"""The elbow drive (radius 55 at 120 mm from the shoulder axis) against the Stand: what of the Stand is further from the axis than 65 mm, where the drive passes (x from -43 to 51.5)."""
import pickle, numpy as np, trimesh, math
out, parts = pickle.load(open("mine/meshes.pkl","rb"))
v,f=[(trimesh.transform_points(parts[n][0],m),parts[n][1]) for l,n,m in out if n=="Stand"][0]
# points on all edges, 0.25 mm apart
e=np.vstack([f[:,[0,1]],f[:,[1,2]],f[:,[2,0]]]); a,b=v[e[:,0]],v[e[:,1]]
pts=[]
for p,q in zip(a,b):
    n=max(2,int(np.linalg.norm(q-p)/.25)); t=np.linspace(0,1,n)[:,None]; pts.append(p+(q-p)*t)
pts=np.vstack(pts)
y,z=pts[:,1],pts[:,2]-199.5
r=np.hypot(y,z); ang=np.degrees(np.arctan2(-y,z))
# parts of the elbow drive that turn round the shoulder: radius per x
for l,n,m in out:
    if l=="upper" and n in("BackPlate","Housing","Cover","UpperArm"):
        w=trimesh.transform_points(parts[n][0],m); rr=np.hypot(w[:,1],w[:,2]-319.5)
        print(n,"x",w[:,0].min().round(2),w[:,0].max().round(2),"radius about its own axis",rr.max().round(2))
sel=(pts[:,0]>-43)&(pts[:,0]<51.5)&(z>0)
i=np.argmax(np.where(sel,r,0)); print("Stand, x>-43: farthest point",pts[i].round(2),"at",r[i].round(2),"mm from the shoulder axis, direction",ang[i].round(1),"deg")
R,L=55.,120.
def overlap(q):
    d=np.hypot(pts[:,1]+L*math.sin(math.radians(q)), pts[:,2]-(199.5+L*math.cos(math.radians(q))))
    k=sel&(d<R); return (R-d[k]).max() if k.any() else 0.0
for q in list(range(56,82,1)): print(q, round(overlap(q),2), round(overlap(-q),2))
