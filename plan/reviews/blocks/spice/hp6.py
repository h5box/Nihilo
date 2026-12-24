# The repaired block: 56 uF 63 V hybrid with 30 mohm (300 mohm cold and old), SMBJ58A + SMBJ26A, CSD19532Q5B (100 V, body diode 2.94 mohm).
import subprocess,re
N="""* {title}
Vs src 0 PULSE(0 {vs} 400u 20n 20n 1 2)
Rs src s1 {rc}
Lc s1 ina {lc}
Rca ina cax 20m
Ca cax 0 Q='100n*59.95*atan(V(cax)/59.95)'
* clamps: SMBJ58A from ina to mid (cathode at ina), SMBJ26A from ground to mid (cathode at ground)
Bup ina mid I='V(ina,mid)>67.8 ? (V(ina,mid)-67.8)/4.025 : (V(ina,mid)<-0.8 ? (V(ina,mid)+0.8)/0.02 : V(ina,mid)*1e-7)'
Bdn 0 mid I='V(0,mid)>30.4 ? (V(0,mid)-30.4)/0.821 : (V(0,mid)<-0.8 ? (V(0,mid)+0.8)/0.02 : V(0,mid)*1e-7)'
Dbody ina d1 DB
Rbody d1 vout 2.94m
.model DB D(IS=5.06e-11 N=1.1)
Coss ina vout 1.5n
Rco vout cox 6m
Co cox 0 Q='{co}*(0.035*V(cox)+0.965*7.5*atan(V(cox)/7.5))'
Rbk vout bk {esr}
Cbk bk 0 {cb}
Rl vout 0 1e4
{feeder}
.options reltol=1e-3 abstol=1e-6 vntol=1e-5 method=gear
Rself ina 0 200k
.tran 5n 900u 390u 5n
.control
run
meas tran vinmax MAX v(ina)
meas tran vinmin MIN v(ina)
meas tran voutmax MAX v(vout)
meas tran voutend FIND v(vout) AT=899u
let ak = v(vout)-v(ina)
meas tran cakmax MAX ak
meas tran imax MAX i(Vs)
meas tran imin MIN i(Vs)
quit
.endc
.end
"""
def run(title,vs,vb,lc,rc,cb=56e-6,esr=0.03,co=10e-6):
    f='Vo other 0 PULSE(0 %g 1u 300u 1u 1 2)\nRo other o1 65m\nLo o1 vout 1u'%vb if vb else ''
    open('hq.cir','w').write(N.format(title=title,vs=vs,lc=lc,rc=rc,cb=cb,esr=esr,co=co,feeder=f))
    o=subprocess.run(['nice','-n','10','ngspice','-b','hq.cir'],capture_output=True,text=True,timeout=50)
    r=dict(re.findall(r'^(\w+)\s+=\s+([-0-9.eE+]+)',o.stdout,re.M))
    if len(r)<7: print(title,'FAILED',o.stderr[-200:]); return
    g={k:float(v) for k,v in r.items()}
    print(f"{title:64s} IN {g['vinmin']:6.1f}..{g['vinmax']:5.1f} | OUT max {g['voutmax']:5.1f} end {g['voutend']:5.1f} | CATHODE-ANODE {g['cakmax']:5.1f} | I {max(abs(g['imax']),abs(g['imin'])):4.0f} A")
for esr,what in ((0.03,'new'),(0.3,'cold and old')):
    for l,r in ((0.5e-6,0.05),(1e-6,0.05),(2e-6,0.1)):
        run(f"28 V in, {l*1e6:g} uH {r*1e3:.0f} mohm, {what}",28,0,l,r,cb=45e-6,esr=esr)
for vs,vb in ((-28,28),(-24,24)):
    for l,r in ((0.5e-6,0.05),(1e-6,0.05),(2e-6,0.1)):
        run(f"{vs} V reversed, other {vb} V, {l*1e6:g} uH {r*1e3:.0f} mohm",vs,vb,l,r)
run("28 V in, 1 uH 50 mohm, and 220 uF 0.05 ohm behind",28,0,1e-6,0.05,cb=276e-6,esr=0.02)
