"""Nets of a board from its Gerber and drill files, drawn by gerbv, against a netlist
written by hand from the device source. Refdes are matched by graph isomorphism."""
import re,sys,subprocess,os,json,csv,math
import numpy as np
from PIL import Image
from scipy import ndimage
import networkx as nx
from networkx.algorithms.isomorphism import MultiGraphMatcher, categorical_node_match, categorical_multiedge_match, GraphMatcher
Image.MAX_IMAGE_PIXELS=None
pkg,name,W,H,ref=sys.argv[1],sys.argv[2],float(sys.argv[3]),float(sys.argv[4]),sys.argv[5]
G=f'{pkg}/electronics/gerber/{name}'
DPI=1270; S=25.4/DPI; M=1.0
def draw(f):
    out=f'{name}-{os.path.basename(f)}.png'
    subprocess.run(['gerbv','-x','png',f'-D{DPI}','-B0','-b#000000','-f#ffffff',f'-O{-M/25.4:.5f}x{-M/25.4:.5f}',f'-W{(W+2*M)/25.4:.5f}x{(H+2*M)/25.4:.5f}','-o',out,f],check=True,capture_output=True)
    a=np.asarray(Image.open(out).convert('L'))[::-1]>127
    return a
def px(x,y): return int(round((y+M)/S)),int(round((x+M)/S))
def drills(f):
    tools={};out=[];t=None
    for l in open(f):
        if m:=re.match(r'T(\d+)C([\d.]+)',l): tools[m[1]]=float(m[2])
        elif m:=re.match(r'T(\d+)$',l.strip()): t=tools[m[1]]
        elif m:=re.match(r'X([-\d.]+)Y([-\d.]+)(?:G85X([-\d.]+)Y([-\d.]+))?',l):
            a=(float(m[1]),float(m[2])); b=(float(m[3]),float(m[4])) if m[3] else a
            out.append((a,b,t))
    return out
cu={s:draw(G+'.G'+s+'L') for s in 'TB'}
pth=drills(G+'-PTH.drl'); npth=drills(G+'-NPTH.drl')
yy,xx=None,None
def disc(a,b,d,grow=0):
    r=d/2+grow; n=max(1,int(math.dist(a,b)/S))
    y0,x0=px(min(a[0],b[0])-r-.05,min(a[1],b[1])-r-.05); y1,x1=px(max(a[0],b[0])+r+.05,max(a[1],b[1])+r+.05)
    Y,X=np.mgrid[y0:y1+1,x0:x1+1]; x=X*S-M; y=Y*S-M
    dx,dy=b[0]-a[0],b[1]-a[1]; L=dx*dx+dy*dy
    t=np.clip(((x-a[0])*dx+(y-a[1])*dy)/L,0,1) if L else 0
    return (slice(y0,y1+1),slice(x0,x1+1)),(np.hypot(x-a[0]-t*dx,y-a[1]-t*dy)<=r)
for a,b,d in npth:
    for s in cu:
        w,m=disc(a,b,d); 
        if (cu[s][w]&m).any(): print('COPPER IN UNPLATED HOLE',a,s)
        cu[s]=cu[s].copy(); cu[s][w]&=~m
lab={};off=0
for s in cu:
    l,n=ndimage.label(cu[s]); lab[s]=np.where(l>0,l+off,0); off+=n
par=list(range(off+1))
def root(i):
    while par[i]!=i: i=par[i]
    return i
for a,b,d in pth:
    ids=set()
    for s in cu:
        w,m=disc(a,b,d,0.03); ids|=set(np.unique(lab[s][w][m]))
    ids-={0}
    if not ids: print('BARREL WITHOUT COPPER',a)
    ids=[root(i) for i in ids]
    for i in ids: par[i]=min(ids)
# pads: attributes of flashes, position from the file
pads=[]
for s in 'TB':
    pin=None;net=None
    for l in open(G+f'.G{s}L'):
        if m:=re.match(r'G04 #@! TO\.P,([^,]+),([^,*]+)',l): pin=(m[1],m[2])
        elif re.match(r'G04 #@! TD(\.P)?\*',l): pin=None
        elif (m:=re.match(r'X(-?\d+)Y(-?\d+)D03',l)) and pin:
            x,y=int(m[1])/1e6,int(m[2])/1e6; i=lab[s][px(x,y)]
            if i==0:  # centre drilled: look at the ring
                w,mm=disc((x,y),(x,y),1.3); i=max(set(lab[s][w][mm])) 
            pads.append((pin[0],pin[1],s,x,y,root(int(i))))
got=nx.Graph(); 
bom={r.strip():(l['Comment'],l['Footprint']) for l in csv.DictReader(open(f'{pkg}/electronics/{name}-bom.csv')) for r in l['Designator'].split(',')}
buy={r.strip():l['Comment'] for l in csv.DictReader(open(f'{pkg}/electronics/purchase.csv')) for r in l['Designator'].split(',')}
def kind(r): return buy.get(r) or ('TP' if r.startswith('TP') else '?')
exec(open(ref).read())  # parts={name:(kind,{pad:net})}, SAME={kind:{pad:canon}}
def add(g,part,k,pad,net):
    g.add_node(('p',part),t=k); g.add_node(('n',net),t='net'); 
    c=SAME.get(k,{}).get(pad,pad); e=(('p',part),('n',net))
    s=g.edges[e]['pads'] if g.has_edge(*e) else frozenset(); g.add_edge(*e,pads=s|{c})
for r,p,s,x,y,i in pads: add(got,r,kind(r),p,i)
want=nx.Graph()
for n,(k,c) in parts.items():
    for p,net in c.items(): add(want,n,k,p,net if net else f'nc-{n}-{p}')
# pads that carry nothing are nets of their own
kinds=lambda g:sorted(d['t'] for n,d in g.nodes(data=True) if n[0]=='p')
import collections
a,b=collections.Counter(kinds(got)),collections.Counter(kinds(want))
if a!=b: print('parts differ: only board',a-b,'only source',b-a)
print('nets board',sum(n[0]=='n' for n in got),'source',sum(n[0]=='n' for n in want))
gm=GraphMatcher(got,want,node_match=lambda a,b:a['t']==b['t'],edge_match=lambda a,b:a['pads']==b['pads'])
ok=gm.is_isomorphic(); print('SAME CIRCUIT' if ok else 'DIFFERENT')
if ok:
    m={v[1]:k[1] for k,v in gm.mapping.items() if v[0]=='p'}; nets={k[1]:v[1] for k,v in gm.mapping.items() if k[0]=='n'}
    print(m)
    json.dump({'map':m,'pads':[p[:5]+(nets[p[5]],) for p in pads]},open(f'{name}-nets.json','w'))
else:
    byn=collections.defaultdict(set)
    for r,p,s,x,y,i in pads: byn[i].add(f'{r}.{p}')
    for v in byn.values(): print(sorted(v))
# copper of islands with no pad
used={root(int(i)) for *_,i in pads}
for s in cu:
    n=np.bincount(lab[s].ravel(),minlength=off+1)
    for i in range(1,off+1):
        if n[i]>20 and root(i) not in used: print('island without pad',s,n[i]*S*S,'mm2')
