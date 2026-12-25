import sys, math, csv; sys.path.insert(0,"mine")
from armmodel import *
at,T=way((20,25,-30,20,15,30))
J=["turn","shoulder","elbow","nod","aside","roll"]
rows=[r for r in csv.DictReader(open("mine/out/00_start.csv")) if float(r["t"])>.42]
for dt in (0,.002,.004):
    w=[0]*6; when=[0]*6
    for r in rows:
        p=at(float(r["t"])-.420-dt)
        for i,j in enumerate(J):
            e=float(r[j+"_deg"])-math.degrees(p[i][0])
            if abs(e)>abs(w[i]): w[i]=e; when[i]=float(r["t"])*1e3
    print("way begins", dt*1e3, "ms after the line: largest distance from it, deg:", [f"{j} {e:.2f} at {t:.0f} ms" for j,e,t in zip(J,w,when)])
# hand: disc position of both at the last sample
import mujoco, numpy as np
m=make(); d=mujoco.MjData(m)
def disc(q): d.qpos[:]=q; mujoco.mj_forward(m,d); return d.site("disc").xpos.copy()
r=rows[-1]; print("hand off by", round(1e3*np.linalg.norm(disc([math.radians(float(r[j+"_deg"])) for j in J])-disc([a[0] for a in at(float(r["t"])-.422)])),1), "mm at", r["t"])
