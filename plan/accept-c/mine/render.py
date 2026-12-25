import pickle, sys, numpy as np, trimesh, math
import matplotlib; matplotlib.use("Agg")
import matplotlib.pyplot as plt
from mpl_toolkits.mplot3d.art3d import Poly3DCollection
out, parts = pickle.load(open("mine/meshes.pkl","rb"))
COL={"base":"#8899aa","turret":"#cc8844","upper":"#5588cc","fore":"#66aa66","nod":"#bb66bb","aside":"#cccc55"}
def draw(ax, sel, light=np.array([.3,-.5,.8])):
    light=light/np.linalg.norm(light)
    for link,n,m in out:
        if not sel(link,n): continue
        v,f=parts[n]; v=trimesh.transform_points(v,m)
        t=v[f]; nn=np.cross(t[:,1]-t[:,0],t[:,2]-t[:,0]); l=np.linalg.norm(nn,axis=1); ok=l>1e-9
        t=t[ok]; nn=nn[ok]/l[ok][:,None]
        s=.35+.65*np.abs(nn@light)
        c=np.array(matplotlib.colors.to_rgb(COL[link]))
        ax.add_collection3d(Poly3DCollection(t,facecolors=np.clip(s[:,None]*c,0,1),edgecolors="none"))
def view(sel,name,lim,angles=((15,-60),(15,120))):
    fig=plt.figure(figsize=(7*len(angles),8))
    for i,(e,a) in enumerate(angles):
        ax=fig.add_subplot(1,len(angles),i+1,projection="3d"); draw(ax,sel)
        ax.set_xlim(*lim[0]); ax.set_ylim(*lim[1]); ax.set_zlim(*lim[2]); ax.set_box_aspect([lim[k][1]-lim[k][0] for k in range(3)]); ax.view_init(e,a); ax.set_xlabel("x"); ax.set_ylabel("y")
    plt.tight_layout(); plt.savefig(name,dpi=70); plt.close()
if __name__=="__main__":
    skip=("InsertM3","InsertM4","Roller","OutputPin","Ball61805","Ball61800","Disc","Crank","CrankCap")
    view(lambda l,n: n not in skip,"mine/arm.png",((-110,130),(-110,110),(0,570)))
    view(lambda l,n: n=="Stand","mine/stand.png",((-80,60),(-70,70),(120,260)),((20,-60),(20,150)))
    view(lambda l,n: n=="Foot","mine/foot.png",((-80,80),(-80,80),(0,40)),((40,-60),(-40,-60)))
