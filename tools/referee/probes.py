# pad under each probe and nearest foreign opening, from the .kicad_pcb-free files: mask gerber via nets.py result
import json,sys,math,numpy as np,subprocess,re
from scipy import ndimage
from PIL import Image
name,pkg,W,H=sys.argv[1],sys.argv[2],float(sys.argv[3]),float(sys.argv[4])
D=2540; s=D/25.4
def ras(ext):
    f=f'{pkg}/electronics/gerber/{name}.{ext}'
    subprocess.run(['gerbv','-x','png','-D',str(D),'-B0','-O',f'{-3/25.4:.5f}x{-3/25.4:.5f}','-W',f'{(W+6)/25.4:.5f}x{(H+6)/25.4:.5f}','-b#000000','-f#ffffff','-o','x.png',f],check=True,capture_output=True)
    return np.array(Image.open('x.png').convert('L'))[::-1]>127
plan=json.load(open(f'{pkg}/test/plan.json'))
for side,cu,ma in((True,'GBL','GBS'),(False,'GTL','GTS')):
    P=[p for p in plan['probes'] if p['from_below']==side]
    if not P: continue
    C,M=ras(cu),ras(ma); L,_=ndimage.label(C); O=C&M
    for p in P:
        x,y=p['at_mm']; i,j=int((y+3)*s),int((x+3)*s)
        r=int(3*s); w=np.s_[i-r:i+r,j-r:j+r]; yy,xx=np.mgrid[-r:r,-r:r]; d=np.hypot(xx,yy)/s
        me=L[i,j] or L[w][d<.8].max(); own=O[w]&(L[w]==me); f=O[w]&(L[w]!=me)
        off=np.where(own[(d<3)],d[(d<3)],0).max()
        ring=[k/100 for k in range(5,150) if not own[(d<k/100)].all()][:1]
        print(p['name'],plan['nets'][p['net']],'copper at centre',bool(O[i,j]),'own opening holds radius',ring,'nearest foreign bare copper',round(d[f].min(),2) if f.any() else '>3')
