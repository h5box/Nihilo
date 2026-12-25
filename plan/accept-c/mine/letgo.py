"""The page's way in my own model, the elbow held from 200 ms on, let go after some time: how fast does it go? hub's gains 120 Nm/rad, 3 Nm s/rad, 8 Nm."""
import sys, math; sys.path.insert(0,"mine")
from armmodel import *
def go(hold_ms, T=.45, ts=1e-4, joint=2, t0=.200, goal=(20,25,-30,20,15,30), start=(0,)*6, payload=0.0):
    m=make(timestep=ts,payload=payload); d=mujoco.MjData(m); at,Tw=way(goal,start); d.qpos[:]=np.radians(start)
    prev=np.zeros(6); best=[0]*6; q_hold=None; tq=0; after=[]
    for k in range(int(T/ts)):
        t=k*ts; ref=at(t); tau=np.zeros(6); fr=np.zeros(6)
        for i in range(6):
            if i<3:
                x=np.clip(120*(ref[i][0]-d.qpos[i])+3*(ref[i][1]-d.qvel[i]),-8,8)
                if i==joint and t0<=t<t0+hold_ms/1e3: tq=max(tq,abs(x))
                through=abs(x-RATIO**2*MOTOR_J*prev[i]); tau[i]=x-MOTOR_VISC*RATIO**2*d.qvel[i]; fr[i]=MOTOR_DRY*RATIO+(1-ETA)*through
            else:
                tau[i]=np.clip(17*20*(ref[i][0]-d.qpos[i])+8*(ref[i][1]-d.qvel[i]),-1,1); fr[i]=.05
        m.dof_frictionloss[:]=fr; d.qfrc_applied[:]=tau
        mujoco.mj_step(m,d); prev=d.qacc.copy()
        if t0<=t<t0+hold_ms/1e3:
            if q_hold is None: q_hold=d.qpos[joint]
            d.qpos[joint]=q_hold; d.qvel[joint]=0
        if t>=t0+hold_ms/1e3: after.append((t-t0-hold_ms/1e3,d.qvel[joint],d.qpos[joint]-ref[joint][0]))
    p=max(after,key=lambda a:abs(a[1])); print(f"held for {hold_ms:3d} ms, pushed with up to {tq:.1f} Nm; let go: fastest {p[1]:.2f} rad/s after {p[0]*1e3:.0f} ms ({abs(p[1])/2.2:.1f} x the limit 2.2 of the source); behind by {math.degrees(after[0][2]):.1f} deg, overshoot {math.degrees(max(a[2]*math.copysign(1,-after[0][2]) for a in after)):.1f} deg")
for h in (20,40,70,100,109): go(h)
print("base at full speed, held (start of the way to 120 deg):")
for h in (20,40,55): go(h,T=.60,joint=0,t0=.34,goal=(120,0,0,0,0,0))
