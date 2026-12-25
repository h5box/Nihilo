# field on the axis under a cylinder magnetized across: charge M cos(phi) on its side
import numpy as np
def b(gap, r=3e-3, h=2.5e-3, br=1.17):
    phi=np.linspace(0,2*np.pi,721)[:-1]; z=np.linspace(0,h,401); z=(z[1:]+z[:-1])/2
    dphi=2*np.pi/720; dz=h/400
    P,Z=np.meshgrid(phi,z)
    d=gap+Z
    R=np.sqrt(r*r+d*d)
    # dB = Br/(4 pi) * cos(phi) r dphi dz / R^3 * vector (field point - source); along x: -r cos(phi)
    return abs(np.sum(br/(4*np.pi)*np.cos(P)*r*dphi*dz/R**3*(-r*np.cos(P))))
for g in (0.5,1,1.5,2.0,2.3,2.5,2.6,2.9,3.2): print(g, "mm of air and package:", round(b(g*1e-3)*1e3,1), "mT")
