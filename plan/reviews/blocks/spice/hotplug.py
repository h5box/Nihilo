# Hot plug of the higher-of-two block, as its test device is: 100 nF at ANODE, body diode of TPN19008QM, 10 uF 50 V 0805 at VOUT.
import subprocess,sys,re
NETS="""* {title}
Vs src 0 PULSE(0 {vs} 400u 20n 20n 1 2)
Rs src s1 {rc}
Lc s1 ina {lc}
* 100 nF at ANODE, half at 59.95 V, 20 mohm
Rca ina cax 20m
Ca cax 0 Q='{ca}*59.95*atan(V(cax)/59.95)'
{snub}
* transistor shut: body diode anode=source=ina, cathode=drain=vout, breaks through at 80 V; Coss 317 pF
Dbody ina d1 DB
Rbody d1 vout 3.47m
.model DB D(IS=1.66e-9 N=1.4)
Coss ina vout 317p
* avalanche: 80 V and 50 mohm
Bav vout ina I='V(vout,ina)>80 ? (V(vout,ina)-80)/50m : 0'
Rco vout cox {esr}
Co cox 0 Q='{co}*(0.035*V(cox)+0.965*7.5*atan(V(cox)/7.5))'
{bulk}
Rl vout 0 {rl}
{feeder}
.options reltol=1e-3 abstol=1e-6 vntol=1e-5 method=gear
Rself ina 0 200k
.tran 5n {tend} 390u 5n
.control
run
meas tran vinmax MAX v(ina)
meas tran vinmin MIN v(ina)
meas tran voutmax MAX v(vout)
meas tran voutend FIND v(vout) AT={tm}
let ak = v(vout)-v(ina)
meas tran cakmax MAX ak
meas tran imax MAX i(Vs)
meas tran imin MIN i(Vs)
quit
.endc
.end
"""
def run(title,vs,vb,lc=1e-6,rc=0.05,ca=100e-9,co=10e-6,half=7,esr=6e-3,rl=1e4,snub="",bulk="",tend="460u",tm="459u"):
    feeder='Vo other 0 PULSE(0 %g 1u 300u 1u 1 2)\nRo other o1 65m\nLo o1 vout 1u'%vb if vb else ''
    n=NETS.format(feeder=feeder,vo0=vb,title=title,vs=vs,vb=vb,lc=lc,rc=rc,ca=ca,co=co,esr=esr,rl=rl,snub=snub,bulk=bulk,tend=tend,tm=tm)
    open('hp.cir','w').write(n)
    o=subprocess.run(['nice','-n','10','ngspice','-b','hp.cir'],capture_output=True,text=True,timeout=50)
    r=dict(re.findall(r'^(\w+)\s+=\s+([-0-9.eE+]+)',o.stdout,re.M))
    if len(r)<7: print(title,'FAILED',[l for l in o.stderr.splitlines() if 'trouble' in l or 'small' in l][:2]); return
    print(f"{title:78s} IN max {float(r['vinmax']):6.1f} min {float(r['vinmin']):7.1f} | OUT max {float(r['voutmax']):5.1f} after 55us {float(r['voutend']):5.1f} | CATHODE-ANODE max {float(r['cakmax']):5.1f} | I {max(abs(float(r['imax'])),abs(float(r['imin']))):5.0f} A")
if __name__=="__main__":
    for l,r in ((0.5e-6,0.05),(1e-6,0.05),(2e-6,0.1)):
        t=f"{l*1e6:.1f} uH {r*1000:.0f} mohm"
        run(t+": 28 V in, other absent, 10uF/50V 0805",28,0,l,r)
        run(t+": 24 V in, other absent, 10uF/50V 0805",24,0,l,r)
        run(t+": -28 V in, other feeds 28 V",-28,28,l,r)
        run(t+": -24 V in, other feeds 24 V",-24,24,l,r)
        run(t+": -42 V in, other feeds 28 V",-42,28,l,r)
        run(t+": 28 V in, other already feeds 24 V",28,24,l,r)
