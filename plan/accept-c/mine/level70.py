import sys, math; sys.path.insert(0,"mine")
from fall import *
q=np.zeros(6); q[1]=math.pi/2
import fall, armmodel
mk=fall.make; fall.make=lambda **k: mk(ranges=False, **k)
out,m,d=run(q,np.zeros(6),.5,loose=range(6),every=.01)
for t,a,v in out:
    if round(t*1e3) in (20,30,40,50,60,70,100,170,300,400,500): print(round(t*1e3),"ms: shoulder",round(math.degrees(a[1]),2),"deg",round(math.degrees(v[1])),"deg/s",round(v[1],2),"rad/s")
# base at 2 rad/s, stretched out
for lab,k in {"source":{}, "friction x 2":dict(eta=.56,dry=2*MOTOR_DRY*RATIO)}.items():
    v=np.zeros(6); v[0]=2.0
    out,m,d=run(q,v,.5,loose=[0,3,4,5],every=.01,**k)
    print(lab, "base from 2 rad/s, shoulder and elbow held level:", [(round(t*1e3),round(math.degrees(a[0]),1),round(v[0],2)) for t,a,v in out if round(t*1e3) in (100,200,300,400,500)])
