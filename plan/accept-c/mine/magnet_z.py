"""The field that an AS5047P asks for is the part along the axis on a circle of 1.1 mm radius at the surface of its package (35 to 70 mT, datasheet).
Magnet 6 x 2.5 mm, magnetized across, N35 (Br 1.17 T) : charge Br cos(phi) on its side."""
import numpy as np
def bz(gap, rho=1.1e-3, r=3e-3, h=2.5e-3, br=1.17):
    phi=np.linspace(0,2*np.pi,1441)[:-1]; z=np.linspace(0,h,201); z=(z[1:]+z[:-1])/2
    P,Z=np.meshgrid(phi,z); dphi=2*np.pi/1440; dz=h/200
    dx=rho-r*np.cos(P); dy=-r*np.sin(P); d=gap+Z
    return abs(np.sum(br/(4*np.pi)*np.cos(P)*r*dphi*dz*d/(dx*dx+dy*dy+d*d)**1.5))
for g in (0.5,1.0,1.5,1.8,2.0,2.3,2.5,2.6,3.0,3.5): print(g,"mm from the magnet to the package: Bz", round(bz(g*1e-3)*1e3,1), "mT (N35), ", round(bz(g*1e-3,br=1.32)*1e3,1), "mT (N42)")
