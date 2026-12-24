# the jig from the files alone: package dir, name
import json,re,csv
from mech import *
from bodies import prism
name,pkg=sys.argv[1],sys.argv[2]
sys.argv=[name,name,pkg]
import io,contextlib
with contextlib.redirect_stdout(io.StringIO()): exec(open('m2.py').read())
bed,clamp,foot=[load(f'{pkg}/test/jig-{n}.step')[0] for n in('bed','clamp','foot')]
keys=[load(f'{pkg}/test/jig-key-{i}.step')[0] for i in(1,2)]
plan=json.load(open(f'{pkg}/test/plan.json'))
thru=[p for p in parts]
print('box bed',bed.low,bed.high,'clamp',clamp.low,clamp.high)
# every probe: a hole of the size of R75 (1.32 body) is free along its axis; pads underneath
for p in plan['probes']:
    x,y=p['at_mm']; below=p['from_below']
    s=bed if below else clamp
    z0,z1=(s.low[2]-1,-T) if below else (0,s.high[2]+1)
    res=[]
    for r in (.5,.6,.65,.68,.7,.75,.8,.9):
        c=cylinder(x,y,r,z0,z1); res.append((r,round(c.common(s),3)))
    # contact to other parts on that side
    print(p['name'],plan['nets'][p['net']],x,y,'below' if below else 'above',res)
right=[('board',bd)]+[(r,q) for r,_,q,*_ in parts]
print('right way:',[(n,s.name,round(q.common(s),3)) for n,q in right for s in(bed,clamp) if q.common(s)>.01])
print('screw pins',[round(cylinder(x,y,r,-1.6,0).common(bed)/ (3.14159*r*r*1.6),2) for x,y in bh for r in(1.0,1.2,1.35)])
print('assembly:',[(a.name,b.name,round(a.common(b),3)) for a,b in itertools.combinations([bed,clamp,foot,*keys],2) if a.common(b)>.01])
print('--- turned')
import itertools as I
c0=(W/2,H/2,-T/2)
for over in(False,True):
  for turn in(0,180):
    if not over and not turn: continue
    lay=lambda b:(b.turned(c0,180,(1,0,0)) if over else b).turned(c0,turn)
    out={}
    for s,up in((bed,.35),(clamp,-.35)):
        m=0;who=None
        for n,q in right:
            q2=lay(q)
            v=min(q2.moved(dx,dy,up).common(s) for dx in(-.35,.35) for dy in(-.35,.35))
            if v>m: m,who=v,n
        out[s.name]=(round(m,2),who)
    print('upside' if over else 'face up',turn,out)
