# Input A is shorted while it feeds 5 A; B stands by at 24 V. The gate of A shuts `td` after CATHODE is above ANODE.
import subprocess,re
N="""* short
Va sa 0 PULSE(0 25 1u 100u 1u 1 2)
Rva sa sb 50m
Lva sb ina 1u
* short at the terminals
Ssh ina x1 ctl 0 SW1
.model SW1 SW(Ron=1m Roff=1G Vt=0.5 Vh=0.1)
Vctl ctl 0 PULSE(0 1 400u 20n 20n 1 2)
Rsh x1 x2 {rs}
Lsh x2 0 {ls}
Rca ina cax 20m
Ca cax 0 100n
* transistor A: channel 15 mohm until 400u + td
Sch ina vout g 0 SW2
.model SW2 SW(Ron=15m Roff=10Meg Vt=0.5 Vh=0.45)
Vg g 0 PULSE(0 1 150u 1u {tf} {ton} 2)
Dbody ina d1 DB
Rbody d1 vout 3.47m
.model DB D(IS=1.66e-9 N=1.4)
Coss ina vout 317p
Bav vout ina I='V(vout,ina)>80 ? (V(vout,ina)-80)/50m : 0'
* B: body diode, its channel comes 1.4 us later
Vb vb0 0 PULSE(0 24 1u 100u 1u 1 2)
Rvb vb0 vb1 50m
Lvb vb1 inb 1u
Cb inb 0 100n
Dbb inb d2 DB
Rbb d2 vout 3.47m
Rco vout cox 6m
Co cox 0 Q='{n}*10u*(0.035*V(cox)+0.965*7.5*atan(V(cox)/7.5))'
{bulk}
Il vout 0 PULSE(0 5 200u 10u 1u 1 2)
.options reltol=1e-3 abstol=1e-6 vntol=1e-5 method=gear
.tran 2n 440u 395u 2n
.control
run
meas tran voutmin MIN v(vout)
meas tran voutmax MAX v(vout)
meas tran inamin MIN v(ina)
let ak=v(vout)-v(ina)
meas tran cak MAX ak
meas tran ish MAX i(Lsh)
let over=ak-80
let iav=(over+abs(over))/2/50m
let pav=iav*ak
meas tran eav INTEG pav
meas tran iavmax MAX iav
quit
.endc
.end
"""
def run(t,rs,ls,td,n=1,bulk="",tf="30n"):
    s=N.format(rs=rs,ls=ls,ton=f"{250e-6-1e-6+td}",n=n,bulk=bulk,tf=tf)
    open('sh.cir','w').write(s)
    o=subprocess.run(['nice','-n','10','ngspice','-b','sh.cir'],capture_output=True,text=True,timeout=50)
    r=dict(re.findall(r'^(\w+)\s+=\s+([-0-9.eE+]+)',o.stdout,re.M))
    if len(r)<7: print(t,'FAILED',o.stderr[-120:].replace(chr(10),' ')); return
    f={k:float(v) for k,v in r.items()}
    print(f"{t:60s} VOUT min {f['voutmin']:6.1f} max {f['voutmax']:5.1f} | short {f['ish']:5.0f} A | IN_A min {f['inamin']:6.1f} | CATHODE-ANODE {f['cak']:5.1f} | avalanche {f['iavmax']:4.0f} A {f['eav']*1e3:5.2f} mJ")
run("as the test: 100 mohm, 1 nH, 0.45 us",0.1,1e-9,0.45e-6)
for rs,ls in ((0.1,50e-9),(0.03,50e-9),(0.01,30e-9),(0.01,50e-9),(0.01,100e-9),(0.02,300e-9)):
    for td in (0.45e-6,0.75e-6):
        run(f"{rs*1e3:.0f} mohm {ls*1e9:.0f} nH, shut after {td*1e6:.2f} us, 10 uF",rs,ls,td)
run("10 mohm 50 nH, 0.45 us, 10uF + 100 uF 0.3 ohm",0.01,50e-9,0.45e-6,bulk="Rbk vout bk 0.3\nCbk bk 0 100u")
run("10 mohm 50 nH, 0.75 us, 10uF + 100 uF 0.3 ohm",0.01,50e-9,0.75e-6,bulk="Rbk vout bk 0.3\nCbk bk 0 100u")
run("10 mohm 50 nH, 0.75 us, 10uF + 470 uF 0.08 ohm",0.01,50e-9,0.75e-6,bulk="Rbk vout bk 0.08\nCbk bk 0 470u")
