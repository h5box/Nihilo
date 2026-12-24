from mech import *
s=pk(sys.argv[1]); base,lid=s['base'],s['lid']
print('plastic cm3',sum(b.volume() for n,b in s.items() if not n.startswith('jig'))/1000)
print('base-lid common',base.common(lid),'distance',dist(base,lid))
for n in s:
    if n.startswith('button'): print(n,'vs lid',s[n].common(lid),dist(s[n],lid),'vs base',dist(s[n],base))
