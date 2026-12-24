import os,csv,json,re,math,sys,glob
R=os.environ['NIHILO_REPO']+'/registry/'
def foot(pkgfile,fp):
    b=open(pkgfile).read().split('footprint "%s" {'%fp)[1].split('\n    }')[0]
    out=[]
    for m in re.finditer(r'pad (\S+) (?:(?:smd|tht) )?\w+ [\d.]+mm x [\d.]+mm at (-?[\d.]+)mm (-?[\d.]+)mm',b): out.append((m[1],float(m[2]),float(m[3])))
    return out
files=glob.glob(R+'*/*/package.nhl')+glob.glob(R+'passive/package.nhl')+glob.glob(os.environ['NIHILO_REPO']+'/tools/referee/devices/*/packages/*/*/package.nhl')
def find(fp):
    for f in files:
        if 'footprint "%s"'%fp in open(f).read(): return f
def cplof(f,mpn=None):
    t=open(f).read(); m=re.search(r'\bcpl (-?[\d.]+)deg(?: at (-?[\d.]+)mm (-?[\d.]+)mm)?',t); return float(m[1]),float(m[2] or 0),float(m[3] or 0)
for name,pkg in json.loads(os.environ['PACKAGES']).items():
    pads=json.load(open(name+'-nets.json'))['pads']
    bom={r.strip():l for l in csv.DictReader(open(f'{pkg}/electronics/{name}-bom.csv')) for r in l['Designator'].split(',')}
    n=0
    for l in csv.DictReader(open(f'{pkg}/electronics/{name}-cpl.csv')):
        r=l['Designator']; fp=bom[r]['Footprint']; fp=re.sub(r'^[CR](?=0\d{3}$)','',fp); f=find(fp); k,cx,cy=cplof(f)
        assert l['Layer']=='T'
        a=float(l['Rotation'])-k; q=math.radians(a); c,s=math.cos(q),math.sin(q)
        X,Y=float(l['Mid X'])-(c*cx-s*cy),float(l['Mid Y'])-(s*cx+c*cy)
        want=sorted((p,round(X+c*x-s*y,3),round(Y+s*x+c*y,3)) for p,x,y in foot(f,fp))
        got=sorted((p,x,y) for rr,p,sd,x,y,_ in pads if rr==r and sd=='T')
        ok=len(want)==len(got) and all(a[0]==b[0] and abs(a[1]-b[1])<.0025 and abs(a[2]-b[2])<.0025 for a,b in zip(want,got)); n+=1
        if not ok: print(name,r,fp,want[:3],got[:3])
    print(name,n,'rows; bom rows not in cpl',set(bom)-{l['Designator'] for l in csv.DictReader(open(f'{pkg}/electronics/{name}-cpl.csv'))})
