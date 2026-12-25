#!/usr/bin/env python3
"""One half bridge with the DRV8323H's current-source gate drive in ngspice. Usage: hb.py volts amps lloop_nH lgate_nH dead_ns [rdson_scale]"""
import subprocess, sys, re, numpy as np
V, I, LL, LG, DEAD = [float(x) for x in sys.argv[1:6]]
tag = sys.argv[6] if len(sys.argv) > 6 else "x"
IP, IN = 0.12, 0.24
# schedule: INH high 1..26 us, INL the rest; the driver waits until the other gate is off, then its own 100 ns
# high side off command at T1; gate below 2 V some 330 ns later; so the other starts max(DEAD, 330+100) later
hand = 330 + 100
wait = max(DEAD, hand)
T0 = 1000.0          # ns, low side off
T1 = T0 + 25000.0    # ns, high side off
T2 = T0 + 50000.0
def pwl(points):
    return "pwl(" + " ".join(f"{t:.3f}n {v}" for t, v in points) + ")"
e = 10.0
hs = pwl([(0,0),(T0+wait,0),(T0+wait+e,1),(T1,1),(T1+e,0),(T2+wait,0),(T2+wait+e,1)])
ls = pwl([(0,1),(T0,1),(T0+e,0),(T1+wait,0),(T1+wait+e,1),(T2,1),(T2+e,0)])
cir = f"""* half bridge {V} V {I} A
.include fet.lib
Vs src 0 {V}
Lc src bulk0 500n
Rc src bulk0 1k
Rw bulk0 bulk 10m
Cb bulk cbx 300u ic={V}
Rb cbx cby 9.3m
Lb cby 0 4n
Lp bulk vb 6n
Rp bulk vb 20
* two ceramics of 10 uF, about 5 uF each at 24 V
Cc vb ccx 10u ic={V}
Rcc ccx ccy 2m
Lcc ccy 0 {LL*0.4}n
Ld vb dh {LL*0.3}n
Rld vb dh 30
MH dh gh sh bsc014
Lsh sh sw 0.3n
ML sw gl sl bsc014
Lsl sl shp {LL*0.3}n
Rsl sl shp 30
Rsh shp 0 2m
* gate drives: current sources that give up near the rail, 11 V
Vh ch 0 {hs}
Vl cl 0 {ls}
BGH sh gdh I = v(ch)*{IP}*tanh((11 - v(gdh,sh))/0.6) - (1-v(ch))*({IN} + 1.76*v(cl))*tanh(v(gdh,sh)/0.4)
Lgh gdh gh {LG}n
Rgh gdh gh 200
RoffH gh sh 480k
BGL 0 gdl I = v(cl)*{IP}*tanh((11 - v(gdl))/0.6) - (1-v(cl))*({IN} + 1.76*v(ch))*tanh(v(gdl)/0.4)
Lgl gdl gl {LG}n
Rgl gdl gl 200
RoffL gl 0 150k
Io sw 0 {I}
.options method=gear reltol=2e-3 abstol=1e-5 vntol=1e-3 chgtol=1e-12 itl4=200 cshunt=2p rshunt=1e8
.tran 1n {T2+2000}n 0 2n
.control
run
wrdata hb_{tag}.dat v(gh,sh) v(gl,sl) v(sw) v(dh,sw) v(sw,sl) i(Ld) i(Lsl) v(vb)
quit
.endc
.end
"""
open(f"hb_{tag}.cir", "w").write(cir)
r = subprocess.run(["ngspice", "-b", f"hb_{tag}.cir"], capture_output=True, text=True, timeout=300)
if "aborted" in r.stdout + r.stderr or "rror" in r.stderr:
    print(r.stdout[-1500:], r.stderr[-1500:])
d = np.loadtxt(f"hb_{tag}.dat")
t = d[:, 0] * 1e9
vgh, vgl, sw, vdsh, vdsl, ild, ilsl, vb = [d[:, 2*k+1] for k in range(8)]
# power into each transistor from terminal currents: high side ild (drain), low side ilsl (source current)
def energy(p, a, b):
    m = (t >= a) & (t <= b)
    return np.trapezoid(p[m], t[m]) * 1e-9
ph = vdsh * ild
pl = vdsl * ilsl
a, b = T0 - 0, T2 - 0
eh = energy(ph, a, b); el = energy(pl, a, b)
con_t = 25000e-9
print(f"V={V} I={I} Lloop={LL}nH Lg={LG}nH dead={DEAD} wait={wait}")
print(f"  per period: high {eh*1e6:.1f} uJ, low {el*1e6:.1f} uJ -> at 20 kHz {eh*2e4:.2f} W + {el*2e4:.2f} W")
for name, c in (("low off/high on", T0), ("high off/low on", T1)):
    m = (t > c - 50) & (t < c + 1500)
    e1 = energy(ph, c-50, c+1500); e2 = energy(pl, c-50, c+1500)
    print(f"  {name}: high {e1*1e6:.1f} uJ low {e2*1e6:.1f} uJ; sw max {sw[m].max():.1f} V min {sw[m].min():.2f} V; vdsH max {vdsh[m].max():.1f}, vdsL max {vdsl[m].max():.1f}; "
          f"vgsH max {vgh[m].max():.1f} min {vgh[m].min():.2f}; vgsL max {vgl[m].max():.1f} min {vgl[m].min():.2f}; i(high) max {ild[m].max():.1f} A")
# gate of the resting one while the other switches
m = (t > T0 + wait) & (t < T0 + wait + 700)
print(f"  low gate while high turns on: max {vgl[m].max():.2f} V")
m = (t > T1 + wait) & (t < T1 + wait + 700)
print(f"  high gate while low turns on: max {vgh[m].max():.2f} V")
# dead: time in which both vgs < 2.5
both = (vgh < 3.0) & (vgl < 3.0)
dt = np.gradient(t)
for name, c in (("T0", T0), ("T1", T1)):
    m = (t > c) & (t < c + 1500)
    print(f"  both gates below 3 V after {name}: {np.sum(dt[m & both]):.0f} ns")
# pulse lost: time of sw above V/2
hi = sw > V/2
m = (t > T0) & (t < T2)
print(f"  pulse at the middle {np.sum(dt[m & hi]):.0f} ns of 25000 asked: {np.sum(dt[m & hi])-25000:.0f}")
