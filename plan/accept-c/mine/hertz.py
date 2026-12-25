"""What the printed disc bears, by hand: rollers 8 mm on 40 mm radius, eccentric 1.4 mm, 16 rollers, 15 lobes, two discs 10 mm thick (measured in the STEP files).
All normals of the contacts go through the pitch point, e x 16 from the middle; the push of each is taken as proportional to how far its lever moves it. Hertz, line contact, steel on PA12."""
import math, numpy as np
Rp, rr, e, Zp, Zc, b = 40.0, 4.0, 1.4, 16, 15, 10.0
E, nu = 1700.0, .4            # MPa, PA12 sintered, dry; steel is stiff beside it
Es = E/(1-nu*nu)
def shares(torque_nm_disc, turn, gap=0.0):
    a = turn + np.arange(Zp)*2*np.pi/Zp
    x, y = Rp*np.cos(a), Rp*np.sin(a)
    lever = e*Zc*y/np.hypot(x-e*Zp, y)      # mm, about the middle of the disc
    lev = np.where(lever > 0, lever, 0)
    # delta = lever*phi - gap, force = k*delta; k from Hertz/plate is common to all: only the shares count
    if gap == 0:
        f = lev/np.sum(lev**2)*torque_nm_disc*1e3
    else:
        k = 3000.0                             # N/mm for 10 mm of PA12 against a roller, an estimate
        lo, hi = 0, .2
        for _ in range(80):
            m = (lo+hi)/2; d = np.maximum(lev*m-gap, 0)
            lo, hi = (m, hi) if np.sum(k*d*lev) < torque_nm_disc*1e3 else (lo, m)
        f = k*np.maximum(lev*m-gap, 0)
    return f
def hertz(force, R): return math.sqrt(force/b*Es/(math.pi*R))
for T in (8, 13, 24):
    for gap in (0, .05, .1):
        worst = max(shares(T/2, t, gap).max() for t in np.linspace(0, 2*np.pi/Zp, 40))
        print(f"{T:2d} Nm at the joint, gap {gap:.2f} mm: hardest roller {worst:5.0f} N; pressure {hertz(worst,4):.0f} MPa (flat flank), {hertz(worst,2.3):.0f} MPa (tip of a lobe)")
pin = max(4*1e3*max(math.sin(t+k*math.pi/4), 0)/(27*sum(max(math.sin(t+j*math.pi/4), 0)**2 for j in range(8))) for t in np.linspace(0, math.pi/4, 40) for k in range(8))
print(f"output pin of 6 mm in its hole of 8.9 mm, 8 Nm: {pin:.0f} N, pressure {hertz(pin, 1/(1/3-1/4.45)):.0f} MPa")
print("PA12 yields at about 48 MPa in pull; a line contact begins to yield inside at 1.67 times that,", round(1.67*48), "MPa (von Mises, under the surface)")
