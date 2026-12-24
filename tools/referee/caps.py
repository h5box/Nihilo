# microstrip capacitance of the signal nets from the copper itself
import sys
src=open('nets.py').read().split("got=nx.Graph()")[0]; exec(src)
rt=np.array([root(i) for i in range(off+1)]); T=rt[lab['T']];B=rt[lab['B']]
pd=json.load(open(name+'-nets.json'))['pads']; nm={}
for q,p in zip(pd,pads): nm[p[5]]=q[5]
gnd=[i for i,v in nm.items() if v=='G'][0]
E0,ER,h=8.854e-12,4.4,1.53e-3 if name!='x' else 0
for i,v in nm.items():
    if v.startswith('nc') or v=='G': continue
    c=0
    for me,ot in((T,B),(B,T)):
        m=me==i
        if not m.any(): continue
        A=m.sum()*S*S*1e-6; over=(m&(ot==gnd)).sum()*S*S*1e-6
        edge=(m^ndimage.binary_erosion(m)).sum()*S*1e-3
        # plates + fringe: microstrip 0.2 mm on 1.5 mm is ~50 pF/m + coplanar ground 0.2 mm away ~ 55 pF/m
        c+=E0*ER*over/h+edge/2*85e-12
    print(name,v,round(c*1e12,2),'pF')
