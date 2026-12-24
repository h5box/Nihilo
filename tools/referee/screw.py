# free height of the screw holes: shaft, head, thread
import math,json
from mech import *
P=json.loads(os.environ['PACKAGES'])
for name,(x,y),d,head in(('sentinel',(3.5,3.5),2.5,2.35),('lampe',(3,3),2.0,1.75)):
    base,lid=[load(f'{P[name]}/mechanics/{n}.step')[0] for n in('base','lid')]
    def free(b,r0):
        r=[];z=b.low[2]
        while z<b.high[2]:
            v=round(cylinder(x,y,r0,z,z+.1).common(b)/(math.pi*r0*r0*.1),2)
            if not r or abs(r[-1][2]-v)>.02: r.append([round(z+.05,2),round(z+.05,2),v])
            else: r[-1][1]=round(z+.05,2)
            z+=.1
        return r
    print(name,'share of the hole that is filled, from z to z')
    print(' base, shaft',free(base,d/2)); print(' base, head',free(base,head)); print(' lid, 0.8 d',free(lid,.4*d)); print(' lid, d',free(lid,d/2))
