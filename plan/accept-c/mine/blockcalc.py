import sys, math; sys.path.insert(0,"mine")
from armmodel import *
at,T=way((20,25,-30,20,15,30))
for name,t0 in (("elbow blocked 200 ms into the way",.200),):
    p0=at(t0)[2][0]; v0=at(t0)[2][1]
    t=t0
    while abs(at(t)[2][0]-p0)<.12: t+=1e-4
    print(name,": speed there %.2f rad/s; 0.12 rad behind after %.1f ms; with 17 ticks of 2 ms: %.1f ms"%(v0,(t-t0)*1e3,(t-t0)*1e3+34))
    # torque at that moment: 120 Nm/rad * err + 3 * speed error, limited to 8
    for d in (0,.02,.04,.06,.08,.1,.11):
        e=at(t0+d)[2]; print("   +%3.0f ms: asked torque %.1f Nm"%(d*1e3, min(8,abs(120*(e[0]-p0)+3*e[1]))))
# blow: what is in the rotor, and the spring between it and the obstacle
J=RATIO**2*MOTOR_J
for v in (v0,2.0):
    E=.5*J*v*v
    for k,what in ((8/math.radians(.04),"0.04 deg at 8 Nm, as `solids` says of the gear"),(319.5,"319.5 Nm/rad, measured on a printed one, as gear/reducer says")):
        print("rotor at %.2f rad/s of the joint: %.4f J, stiffness %.0f Nm/rad (%s): peak %.1f Nm"%(abs(v),E,k,what,math.sqrt(2*E*k)))
