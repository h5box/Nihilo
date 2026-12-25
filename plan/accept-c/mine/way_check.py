import sys, math; sys.path.insert(0,"mine")
from armmodel import *
at,T=way((20,25,-30,20,15,30))
print("whole way", round(T*1e3), "ms")
for ms in (79,99,119,139,159,179,200,280):
    print(ms, [round(math.degrees(a[0]),2) for a in at(ms/1e3)], [round(math.degrees(a[1])) for a in at(ms/1e3)])
