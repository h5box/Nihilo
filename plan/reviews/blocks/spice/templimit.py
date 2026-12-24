# block/temperature-limit: trip points and their worst case, network solved exactly
from math import exp,log
from itertools import product
def ntc(T,r25=1e4,b=3380.): return r25*exp(b*(1/(T+273.15)-1/298.15))
def par(*r): return 1/sum(1/x for x in r)
def probe(R,state_hot,rp=1e4,ro=2.2e4,rs=1e5,rc=1e4):
    # share of the supply at probe; cool: r_step+r_cool to vcc; hot: r_step to ground (cool at 0)
    g_up=1/rp+(0 if state_hot else 1/(rs+rc)); g_dn=1/R+1/ro+(1/rs if state_hot else 0)
    return g_up/(g_up+g_dn)
def solve(f,lo=-60,hi=200):
    for _ in range(80):
        m=(lo+hi)/2
        if f(m)>0: lo=m
        else: hi=m
    return lo
def trip(rt,hot,vcc=3.3,off=0.,r25=1e4,b=3380.,rp=1e4,ro=2.2e4,rh=1e4,rs=1e5):
    at=rt/(rh+rt)
    return solve(lambda T: probe(ntc(T,r25,b),hot,rp,ro,rs)-at-off/vcc)
for rt,claim in ((4700,42),(3300,55),(2200,70),(1500,85),(1000,101),(680,117)):
    n=trip(rt,False); back=trip(rt,True)
    globals().setdefault('rows',[]).append((rt,claim,n,back))
for tol25,tolb,nm in ((.01,.01,'NTC 1 %, B 1 %'),(.0,.0,'NTC perfect'),(.05,.03,'NTC 5 %, B 3 %')):
    print(nm)
    for rt,claim,n,back in rows:
        s=''
        for vcc in (2.8,3.3,5.0):
            ts=[trip(rt*(1+a*.01),False,vcc,o*9e-3,1e4*(1+c*tol25),3380*(1+d*tolb),1e4*(1+e*.01),2.2e4,1e4*(1+f*.01)) for a,o,c,d,e,f in product((-1,1),repeat=6)]
            s+=f"  {vcc} V {min(ts)-n:+.1f}/{max(ts)-n:+.1f} K"
        print(f"  trip {rt:5d}: {n:6.1f} C (brief {claim}), good again {n-back:4.1f} K below; worst case{s}")
print('broken wire, share at probe when cool %.4f, when hot %.4f, gone_at %.4f'%(probe(1e12,False),probe(1e12,True),22/32))
for T in (-20,-25,-30,-40): print(T,'C probe',round(probe(ntc(T),False),4))
for vcc in (2.8,3.3): print('levels at',vcc,'V: gone_at',round(22/32*vcc,3),'broken',round(probe(1e12,False)*vcc,3),' margin',round((probe(1e12,False)-22/32)*vcc*1e3,1),'mV, headroom of 0.8 V ends at',round(vcc-.8,2))
# 1 % resistors: worst case of broken-wire margin
m=[]
for a,b,c,d in product((-1,1),repeat=4):
    up=1/(1e4*(1+a*.01))+1/1.1e5; p=up/(up+1/(2.2e4*(1+b*.01))); g=2.2e4*(1+c*.01)/(2.2e4*(1+c*.01)+1e4*(1+d*.01)); m.append(p-g)
print('margin broken - gone_at with 1 %% resistors: %.4f..%.4f of the supply, at 2.8 V %.1f mV, at 5.5 V %.1f mV'%(min(m),max(m),min(m)*2800,min(m)*5500))
