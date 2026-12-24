# 5 V over a metre of cable, plugged in live, into the 10 uF ceramic of block/rail-3v3 (an X5R/X7R of 25 V loses part of its value at 5 V)
import subprocess,os,re,sys
D=os.path.dirname(os.path.abspath(__file__))
def run(name,L,R,C,esr,load='',extra='',V=5.0,vc=False):
    cap=f"C1 in c1 {C}\nRc c1 0 {esr}\n"
    net=f"""* {name}
V1 s 0 PWL(0 {V} 1 {V})
Vg g 0 PWL(0 0 10u 0 10.1u 1)
.model sw SW(VT=0.5 VH=0.1 RON=5m ROFF=1G)
S1 s a g 0 sw
L1 a b {L}
R1 b in {R}
{cap}{load}
{extra}
Rl in 0 10k
.control
tran 10n 400u uic
meas tran vmax MAX v(in)
meas tran ipk MAX i(L1)
meas tran t65 TRIG v(in) VAL=6.5 RISE=1 TARG v(in) VAL=6.5 FALL=1
quit
.endc
.end
"""
    p=f'{D}/p5_{name}.cir'; open(p,'w').write(net)
    o=subprocess.run(['ngspice','-b',p],capture_output=True,text=True,timeout=50); t=o.stdout+o.stderr
    g=lambda k:(re.search(k+r'\s*=\s*([-\d.e+]+)',t) or [None,'nan'])[1]
    print(f"{name:34s} max {float(g('vmax')):6.2f} V  peak {float(g('ipk')):6.1f} A  above 6.5 V for {float(g('t65'))*1e6:5.1f} us")
run('10uF_1uH_50mohm','1u','0.095','10u','3m')
run('7uF_1uH_50mohm','1u','0.095','7u','3m')
run('7uF_1uH_100mohm','1u','0.1','7u','3m')
run('7uF_1uH_200mohm_long_thin','1u','0.2','7u','3m')
run('7uF_0.3uH_100mohm_short','0.3u','0.1','7u','3m')
run('7uF_5.25V','1u','0.1','7u','3m',V=5.25)
run('7uF_and_1ohm_22uF','1u','0.1','7u','3m',extra='Rd in d 1\nCd d 0 15u')
run('7uF_and_100uF_electrolytic','1u','0.1','7u','3m',extra='Rd in d 0.5\nCd d 0 100u')
