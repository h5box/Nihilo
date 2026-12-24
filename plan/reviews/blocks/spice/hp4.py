# The shortest cable, and more resistance: what a cold electrolytic has.
import os,sys
os.chdir('.'); sys.path.insert(0,'.')
from hotplug import run
def bulk(c,esr): return f"Rbk vout bk {esr}\nCbk bk 0 {c}"
def one(vs,l,r,c,e): run(f"{vs} V, {l*1e6:g} uH {r*1e3:.0f} mohm, {c*1e6:.0f} uF {e} ohm",vs,0,l,r,bulk=bulk(c,e),tend="900u",tm="899u")
print("-- 0.5 uH")
for e in (0.3,0.5,0.7,1.0): one(28,0.5e-6,0.05,100e-6,e)
print("-- cold: three, five and ten times the resistance, 80 uF")
for m in (3,5,10):
    one(28,1e-6,0.05,80e-6,round(1.86*m,2)); one(24,1e-6,0.05,80e-6,round(1.86*m,2))
