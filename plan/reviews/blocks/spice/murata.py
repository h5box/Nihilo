from math import exp
from itertools import product
def ntc(T,r=1.,b=1.):
    x=1/(T+273.15)-1/298.15
    return 1e4*r*exp(b*x*(3331.1-1.8446e5*x))
def probe(R,hot,rp=1e4,ro=2.2e4,rs=1e5,rc=1e4):
    u=1/rp+(0 if hot else 1/(rs+rc)); d=1/R+1/ro+(1/rs if hot else 0); return u/(u+d)
def solve(f,lo=-60.,hi=200.):
    for _ in range(80):
        m=(lo+hi)/2
        if f(m)>0: lo=m
        else: hi=m
    return lo
def trip(rt,hot=False,v=3.3,off=0.,r=1.,b=1.,rp=1e4,rh=1e4): return solve(lambda T: probe(ntc(T,r,b),hot,rp)-rt/(rh+rt)-off/v)
for rt in (4700,3300,2200,1500,1000,680):
    n=trip(rt); out=[]
    for tr,tb in ((.01,.01),(.05,.03)):
        ts=[trip(rt*(1+a*.01),False,2.8,o*9e-3,1+c*tr,1+d*tb,1e4*(1+e*.01),1e4*(1+f*.01)) for a,o,c,d,e,f in product((-1,1),repeat=6)]
        out.append('%+.1f/%+.1f K'%(min(ts)-n,max(ts)-n))
    ts=[trip(rt,False,2.8,o*9e-3) for o in (-1,1)]
    print(rt,'trips at %.1f C, good again at %.1f C; worst case at 2.8 V with a thermistor of 1 %%: %s, of 5 %%, B 3 %%: %s; the comparator alone %+.1f/%+.1f K'%(n,trip(rt,True),*out,min(ts)-n,max(ts)-n))
