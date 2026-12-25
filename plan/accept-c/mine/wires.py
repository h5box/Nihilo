"""Where do the phase wires leave the motor, and where is the slot of BackPlate? From machine.step's own bodies against the maker's drawing (dl/mj)."""
import pickle, numpy as np
place,mesh=pickle.load(open("mine/meshes.pkl","rb"))
T=[p for p in place if p[0]=="base" and p[1] in("Mj5208","BackPlate","Housing")]
def verts(x):
    m=mesh[x]
    return np.array(m[0] if isinstance(m,(tuple,list)) else m.vertices)
back=[p for p in T if p[1]=="BackPlate"][0][2]
for link,name,M in T:
    v=verts(name); w=(np.linalg.inv(back)@M@np.c_[v,np.ones(len(v))].T).T[:,:3]
    print(name,"in the frame of BackPlate: from",w.min(0).round(2),"to",w.max(0).round(2))
    if name=="Mj5208":
        r=np.hypot(w[:,0],w[:,1])
        for z in sorted(set(w[:,2].round(2))):
            s=np.abs(w[:,2]-z)<.02; print("   z %6.2f: r %.2f..%.2f, %d points"%(z,r[s].min(),r[s].max(),s.sum()))
        # points that are not on a full circle: the block of the wires
        for z in sorted(set(w[:,2].round(2))):
            s=(np.abs(w[:,2]-z)<.02)
            for R in sorted(set(r[s].round(1))):
                q=s&(np.abs(r-R)<.06); a=np.degrees(np.arctan2(w[q,1],w[q,0]))%360
                if 2<=q.sum() and R>17 and (np.ptp(np.sort(a))<120): print("   z",z,"r",R,"angles",sorted(a.round(0))[:8])
