"""Depth of what meets: for a pair of parts and an angle, the largest depth of vertices/edge points of one inside the other (signed distance)."""
import sys; sys.path.insert(0,"mine")
from collide import *
import warnings; warnings.filterwarnings("ignore")
def mesh_at(link,n,F):
    for p in P:
        if p[0]==link and p[1]==n: return trimesh.Trimesh(trimesh.transform_points(p[2],F[link]),p[3],process=False)
print([ (p[0],p[1],p[2].min(0).round(1),p[2].max(0).round(1)) for p in P if p[0] in("fore","nod","aside")])
