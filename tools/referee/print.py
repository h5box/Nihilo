# wall thickness by rays and overhang by slices, on all STL of a package
import sys,glob,os,numpy as np,trimesh
from scipy import ndimage
for pkg in sys.argv[1:]:
  for f in sorted(glob.glob(pkg+'/mechanics/*.stl')+glob.glob(pkg+'/test/*.stl')):
    m=trimesh.load(f); n=os.path.basename(f)
    if 'lid' in n or 'clamp' in n: m.apply_transform(trimesh.transformations.rotation_matrix(np.pi,[1,0,0]))
    m.apply_translation(-m.bounds[0])
    P,fi=trimesh.sample.sample_surface(m,20000,seed=1); N=m.face_normals[fi]
    loc,ri,ti=m.ray.intersects_location(P-N*1e-3,-N,multiple_hits=False)
    d=np.linalg.norm(loc-P[ri],axis=1); par=(np.einsum('ij,ij->i',m.face_normals[ti],N[ri])<-.99); w=d[par]
    p=.1; h=.2; top=m.bounds[1][2]; prev=None; bad=[];
    nx,ny=[int(v/p)+3 for v in m.bounds[1][:2]]
    from matplotlib.path import Path
    gx,gy=np.meshgrid((np.arange(nx)-1)*p+.05,(np.arange(ny)-1)*p+.05)
    z=h/2; bridges=[]
    while z<top:
        s=m.section([0,0,1],[0,0,z]); a=np.zeros((ny,nx),bool)
        if s is not None:
            for e in s.discrete:
                a^=Path(e[:,:2]).contains_points(np.c_[gx.ravel(),gy.ravel()]).reshape(ny,nx)
        if prev is not None:
            free=a&~ndimage.distance_transform_edt(~prev).__le__(2.5)   # 45 degrees: 0.2 mm a layer, plus 0.05
            L,k=ndimage.label(free)
            for i,o in enumerate(ndimage.find_objects(L)):
                q=L[o]==i+1; span=2*ndimage.distance_transform_edt(np.pad(q,1)).max()*p+.5
                # what does the patch touch? supported cells around
                ext=[(s.stop-s.start)*p for s in o]
                if q.sum()*p*p>.05: bridges.append((round(span,1),round(z,1),round(min(ext),1),round(max(ext),1)))
        prev=a; z+=h
    bridges.sort(reverse=True)
    print(pkg.split('/')[-3],n,'thinnest',np.round(np.percentile(w,[0,.1,1]),2),'free patches',len(bridges),'widest',bridges[:3])
