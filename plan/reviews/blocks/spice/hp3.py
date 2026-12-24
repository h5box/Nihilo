# The 100 uF, 50 V electrolytic of nihilo-parts-base at vout, beside the 10 uF ceramic, plugged in live with the other supply absent.
import os,sys
os.chdir('.'); sys.path.insert(0,'.')
from hotplug import run
def bulk(c,esr): return f"Rbk vout bk {esr}\nCbk bk 0 {c}"
def one(vs,l,r,c,e,**k):
    ce="" if k.get('co')!=1e-12 else " alone"
    run(f"{vs} V, {l*1e6:g} uH {r*1e3:.0f} mohm, {c*1e6:.0f} uF {e} ohm{ce}",vs,0,l,r,bulk=bulk(c,e),tend="900u",tm="899u",**k)
print("-- the listed 1.86 ohm")
for vs in (24,28):
    for l,r in ((0.5e-6,0.05),(1e-6,0.05),(2e-6,0.1)): one(vs,l,r,100e-6,1.86)
print("-- where the limit of 50 V lies: 28 V, 1 uH and 2 uH")
for e in (0.3,0.5,0.7,1.0,1.4):
    one(28,1e-6,0.05,100e-6,e); one(28,2e-6,0.1,100e-6,e)
print("-- two and three of them side by side")
for n in (2,3): one(28,1e-6,0.05,n*100e-6,round(1.86/n,3)); one(28,2e-6,0.1,n*100e-6,round(1.86/n,3))
