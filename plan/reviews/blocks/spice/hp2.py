import sys; sys.path.insert(0,'.')
from hotplug import run
snub="Rsn ina sn 3.3\nCsn sn 0 Q='1u*45*atan(V(sn)/45)'"
def bulk(c,esr): return f"Rbk vout bk {esr}\nCbk bk 0 {c}"
print("-- repair 1: 3.3 ohm + 1 uF 100 V from each input to ground")
for vs,vb in ((-28,28),(-24,24),(-42,28)):
    run(f"1 uH 50 mohm {vs} V in, other {vb} V, snubber",vs,vb,snub=snub)
print("-- repair 2: electrolytic at the output, plain plug-in at 28 V, other absent")
for c,e in ((47e-6,0.5),(100e-6,0.3),(220e-6,0.15),(470e-6,0.08),(1000e-6,0.04),(2200e-6,0.02)):
    for l,r in ((0.5e-6,0.05),(1e-6,0.05),(2e-6,0.1)):
        run(f"{l*1e6} uH {r*1e3:.0f} mohm 28 V in, bulk {c*1e6:.0f} uF {e} ohm + 10uF",28,0,l,r,bulk=bulk(c,e),tend="900u",tm="899u")
print("-- without any capacitor at the output (what the brief shows), load 1 A resistor")
run("1 uH 50 mohm 28 V in, no capacitor, 28 ohm load",28,0,co=1e-12,rl=28)
print("-- two or five of the 10 uF")
run("1 uH 50 mohm 28 V in, 5 x 10 uF 50 V",28,0,co=50e-6)
run("1 uH 100 mohm 28 V in, 10 uF",28,0,rc=0.1)
run("1 uH 200 mohm 28 V in, 10 uF",28,0,rc=0.2)
run("1 uH 50 mohm 28 V in, 10 uF, 5 A load",28,0,rl=5.6)
