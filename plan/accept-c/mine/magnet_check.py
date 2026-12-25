"""The same field a second way: small dipoles all over the magnet instead of charges on its side."""
import sys, io, contextlib, numpy as np; sys.path.insert(0,"mine")
with contextlib.redirect_stdout(io.StringIO()): from magnet_z import bz
def bz2(gap, rho=1.1e-3, r=3e-3, h=2.5e-3, br=1.17, n=120):
    x=(np.arange(n)+.5)/n*2*r-r; z=(np.arange(50)+.5)/50*h
    X,Y,Z=np.meshgrid(x,x,z,indexing="ij"); ok=X*X+Y*Y<r*r
    dV=(2*r/n)**2*h/50; dx=rho-X[ok]; dy=-Y[ok]; dz=-(gap+Z[ok])  # from the source to the field point, magnet above the chip
    R2=dx*dx+dy*dy+dz*dz
    return abs(np.sum(br/(4*np.pi)*3*dx*dz/R2**2.5)*dV)
print("gap to the die   charges   dipoles  (mT, Br 1.17 T = N35)")
for g in (1.0,1.63,2.63): print("%.2f mm %14.1f %9.1f"%(g,bz(g*1e-3)*1e3,bz2(g*1e-3)*1e3))
for name,br in (("N35",1.17),("N35 best",1.22),("N42",1.28),("N52",1.43)): print(name,"at 2.63 mm +-0.15:",[round(bz(g*1e-3,br=br)*1e3,1) for g in (2.48,2.63,2.78)],"mT; with spacers of 2 mm:",round(bz(1.63e-3,br=br)*1e3,1))
