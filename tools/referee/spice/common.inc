.func cap(C,VH,v) {C*VH*atan(v/VH)}
.subckt mlcc a b c0=1u vh=1 esr=10m
r a m {esr}
c m b q={c0*vh*atan(v(m,b)/vh)}
.ends
.model dtvs d(is=1.74e-11 n=1.36 rs=0.055 cjo=500p m=0 bv=6.7)
.model d4148 d(is=1.06e-8 n=1.997 rs=1.076 cjo=0.78p m=0)
.model desd d(is=6.3e-14 n=1.2 rs=0.3 cjo=80p m=0)
.model nmos1 nmos(level=1 vto=1.45 kp=140 lambda=0.073)
.subckt ao3400 d g s
rd d d1 17m
m d1 g s s nmos1
cgs g s 816p
cgd g d 120p
cds d s 25p
db s d dbody
.model dbody d(is=1.76e-10 n=1.204 rs=12.5m)
.ends
.temp 25
