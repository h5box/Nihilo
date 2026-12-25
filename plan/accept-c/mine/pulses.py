"""groups the pulses of a lamp: python3 pulses.py FILE.csv -> start of each group and how many pulses (gap > 0.15 ms ends a group)"""
import sys
t=[];p=0
for l in open(sys.argv[1]).read().split("\n")[1:]:
    if not l: continue
    a=l.split(","); x=float(a[0]); h=float(a[-1])>1.6
    if h and not p: t.append(x)
    p=h
g=[]
for x in t:
    if g and x-g[-1][2]<150e-6: g[-1][1]+=1; g[-1][2]=x
    else: g.append([x,1,x])
print(" ".join(f"{a*1e3:.2f}ms:{n}" for a,n,_ in g))
