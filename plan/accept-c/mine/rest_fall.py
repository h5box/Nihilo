"""Let go at rest beside upright and stretched out: when and how fast does the last disc meet the table? Losses counted from the driving side (mine/backdrive.py)."""
import sys, math; sys.path.insert(0,"mine")
from backdrive import *
for deg in (4,5,6,8,10,20,45,90):
    q=np.zeros(6); q[1]=math.radians(deg)
    out,hit=run(q,np.zeros(6),3.0,stop=0.0)
    print(deg,"deg:", "does not fall in 3 s, %.1f deg then"%math.degrees(out[-1][1][1]) if hit is None else "table after %.2f s, %.2f m/s, %.1f rad/s"%hit[:3])
