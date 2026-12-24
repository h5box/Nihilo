# 0.56 ohm in series with a polymer capacitor of 100 uF and 0.03 ohm, warm and cold alike.
import os,sys
os.chdir('.'); sys.path.insert(0,'.')
from hotplug import run
def bulk(c,esr): return f"Rbk vout bk {esr}\nCbk bk 0 {c}"
for vs in (24,28):
    for l,r in ((0.5e-6,0.05),(1e-6,0.05),(2e-6,0.1)):
        run(f"{vs} V, {l*1e6:g} uH {r*1e3:.0f} mohm, 100 uF 0.59 ohm",vs,0,l,r,bulk=bulk(100e-6,0.59),tend="900u",tm="899u")
print("-- 80 uF, 0.62 ohm: the small end of both tolerances")
run("28 V, 0.5 uH 50 mohm, 80 uF 0.62 ohm",28,0,0.5e-6,0.05,bulk=bulk(80e-6,0.62),tend="900u",tm="899u")
text=open('short.py').read(); space={}; exec(text[:text.index('run("as the test')],space); sh=space['run']
print("-- short at the input that feeds, with the same branch")
for rs,ls in ((0.1,1e-9),(0.01,50e-9)):
    for td in (0.45e-6,0.75e-6):
        sh(f"{rs*1e3:.0f} mohm {ls*1e9:.0f} nH, gate shut after {td*1e6:.2f} us, 100 uF 0.59 ohm",rs,ls,td,bulk="Rbk vout bk 0.59\nCbk bk 0 100u")
