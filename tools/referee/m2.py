from mech import *
import csv,re,math,json
from bodies import prism
name,pkg=sys.argv[1],sys.argv[2]
exec(open('cpl.py').read().split("for name,pkg in")[0])
W,H=(50,38) if name=='sentinel' else (56,34)
T=1.6
S={n:load(f'{pkg}/mechanics/{n}.step')[0] for n in(['base','lid','button-SW1']+(['button-SW2'] if name=='lampe' else []))}
bom={r.strip():l for l in csv.DictReader(open(f'{pkg}/electronics/{name}-bom.csv')) for r in l['Designator'].split(',')}
# part heights and outlines from data sheets, largest values
D={'0603':(1.7,.9,.95),'0805':(2.2,1.45,1.45),'SOD-123':(2.85,1.7,1.35),'LED-0603':(1.8,1,.8),'SOD-523':(1.3,.9,.7),'SMF':(2.9,1.9,1.1),'SOT-23':(1.7,3.04,1.25),'SOT-23-5':(1.75,3.1,1.45),'SOT-23-5-TI':(1.75,3.05,1.45),'TSSOP-20':(4.5,6.6,1.2),'DFN-4-1.5':(1.6,1.6,.64),'BUZZER-8530':(8.8,8.8,3.3),'SW-TS-1187A':(5.3,5.3,1.7),'WS2812B':(5.2,5.2,1.72),'ALS-0603':(1.8,.9,.7),'USB-C-31-M-12':(9.04,7.5,3.31),'PinHeader-1x4':(2.54,10.3,8.9)}
parts=[]
for l in csv.DictReader(open(f'{pkg}/electronics/{name}-cpl.csv')):
    fp=re.sub(r'^[CR](?=0\d{3}$)','',bom[l['Designator']]['Footprint']); f=find(fp); k,cx,cy=cplof(f)
    a=float(l['Rotation'])-k; q=math.radians(a); c,s=math.cos(q),math.sin(q)
    X,Y=float(l['Mid X'])-(c*cx-s*cy),float(l['Mid Y'])-(s*cx+c*cy); w,d,h=D[fp]
    P=[(X+c*x-s*y,Y+s*x+c*y) for x,y in((-w/2,-d/2),(w/2,-d/2),(w/2,d/2),(-w/2,d/2))]
    parts.append((l['Designator'],fp,prism(P,0,h,l['Designator']),X,Y,a))
if name=='sentinel':
    parts.append(('U3','oled',prism([(25-13.65-.2,23.6-13.9-.2),(25+13.85,23.6-14.1),(25+13.85,23.6+14.1),(25-13.85,23.6+14.1)],1.5,5.6,'U3'),25,23.6,0))
board=rounded(0,0,W,H,3 if name=='sentinel' else 2,-T,0,'board')
bh=[(3.5,3.5),(46.5,3.5),(3.5,34.5),(46.5,34.5)] if name=='sentinel' else [(3,3),(53,3),(3,31),(53,31)]
bd=board.without([cylinder(x,y,1.35 if name=='sentinel' else 1.1,-3,1) for x,y in bh])
rows=[]
for n,b in S.items():
    c=bd.common(b)
    if c>.01 : print('board vs',n,round(c,3))
    for r,fp,p,*_ in parts:
        c=p.common(b)
        if c>.001: print('COLLISION',r,fp,n,round(c,3))
        rows.append((round(dist(p,b),2),r,n))
print(sorted(rows)[:14])
for (r1,f1,p1,*_),(r2,f2,p2,*_) in itertools.combinations(parts,2):
    c=p1.common(p2)
    if c>.001: print('parts overlap',r1,r2,round(c,3))
# USB plug: overmould 12.35 x 6.5 (USB Type-C r2.x fig. 3-3 class), 6.65 mm shell inserted
J=[p for p in parts if 'USB' in p[1]][0]; X,Y,a=J[3:]
q=math.radians(a); c,s=math.cos(q),math.sin(q)
fr=-3.675
def box(w,y0,y1,z0,z1,n):
    P=[(X+c*x-s*y,Y+s*x+c*y) for x,y in((-w/2,y0),(w/2,y0),(w/2,y1),(-w/2,y1))]; return prism(P,z0,z1,n)
zc=1.67
sh=box(8.25,fr-6.65+6.2,fr,zc-1.2,zc+1.2,'plug shell'); ov=box(12.35,fr-20,fr-.45,zc-3.25,zc+3.25,'overmould')
for n in('base','lid'):
    for b in(sh,ov): print(b.name,n,round(b.common(S[n]),3),'air',round(dist(b,S[n]),2))
