import pickle, numpy as np
out, parts = pickle.load(open("mine/meshes.pkl","rb"))
np.set_printoptions(precision=3, suppress=True)
for l,n,mm in out:
    if n=="Disc":
        R=mm[:3,:3]; print(l, "turned by", np.degrees(np.arctan2(R[1,0],R[0,0])).round(2), "deg, at", mm[:3,3])
v,f = parts["Disc"]
# marks: distinct radii of the vertices apart from the outline
r=np.hypot(v[:,0],v[:,1]); print("disc: vertices at radii below 34 mm:", np.unique(r[r<34].round(1)))
import trimesh
m=trimesh.Trimesh(v,f); print("holes through it:", 1-m.euler_number//2 if m.is_watertight else "not watertight", "bounds", m.bounds)
