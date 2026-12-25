"""How far is the magnet from the encoder's package? Bodies of machine.step (all joints at 0, frame of the table) and the places of the boards in machine.md."""
import pickle, numpy as np
place,mesh=pickle.load(open("mine/meshes.pkl","rb"))
def verts(x):
    m=mesh[x]; return np.array(m[0] if isinstance(m,(tuple,list)) else m.vertices)
for link,name,M in place:
    if name in ("Foot","BackPlate","Magnet","Mj5208","Housing","Stand","UpperArm"):
        v=verts(name); w=(M@np.c_[v,np.ones(len(v))].T).T[:,:3]
        print(link,name,"from",w.min(0).round(2),"to",w.max(0).round(2))
