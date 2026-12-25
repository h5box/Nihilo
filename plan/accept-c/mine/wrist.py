import sys; sys.path.insert(0,"mine")
from render import *
v,f=parts["Sts3215Last"]; print("last servo own frame", v.min(0).round(2), v.max(0).round(2))
def sel(l,n): return (l=="aside") or (l=="nod")
view(lambda l,n: l in("nod","aside"),"mine/wrist.png",((20,90),(-40,40),(440,565)),((15,-60),(15,120),(15,30)))
view(lambda l,n: n=="WristTurn","mine/wristturn.png",((20,90),(-30,30),(485,530)),((-20,-60),(-60,60),(30,60)))
