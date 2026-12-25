"""My own current loop (the page's rule: gain 0.343 per period, zero on the pole of the motor, half a period of delay) around my own motor:
two phases swapped after the calibration, one phase open. Not Nihilo's code."""
import numpy as np
R, L, P, KT, TS = 0.050, 28.6e-6, 7, 0.0273, 50e-6
LAM = KT/(1.5*P); KP = 0.343*L/TS; KI = KP*R/L*TS; VMAX = 24/np.sqrt(3)*0.95; FR = 0.0129
def run(want, J, t1, w0=0.0, th0=0.0, swap_at=None, open_at=None, trip=32.0, n=10):
    th, w, ia, ib, xd, xq = th0, w0, 0.0, 0.0, 0.0, 0.0; va = vb = 0.0; out = []; dt = TS/n; peak = 0
    ref = th0; cs = np.cos(2*np.pi/3); 
    for k in range(int(t1/TS)):
        t = k*TS; swapped = swap_at is not None and t >= swap_at; cut = open_at is not None and t >= open_at
        # the board measures its own U, V, W; swapped wires: its U is the V of the motor
        def mirror(x, y): return (x*cs+y*np.sin(2*np.pi/3), x*np.sin(2*np.pi/3)-y*cs)      # exchange of U and V in alpha, beta
        ma, mb = mirror(ia, ib) if swapped else (ia, ib)
        a = P*th; c, s = np.cos(a), np.sin(a)
        d, q = ma*c+mb*s, -ma*s+mb*c
        ed, eq = 0-d, want-q
        xd += KI*ed; xq += KI*eq; m = np.hypot(xd, xq)
        if m > VMAX: xd *= VMAX/m; xq *= VMAX/m
        vd, vq = KP*ed+xd-P*w*L*q, KP*eq+xq+P*w*(L*d+LAM); m = np.hypot(vd, vq)
        if m > VMAX: vd *= VMAX/m; vq *= VMAX/m
        a2 = a+P*w*TS; c, s = np.cos(a2), np.sin(a2); na, nb = vd*c-vq*s, vd*s+vq*c
        for i in range(n):
            ua, ub = (va, vb) if i < n//2 else (na, nb)
            if swapped: ua, ub = mirror(ua, ub)
            a = P*th; ea, eb = -P*w*LAM*np.sin(a), P*w*LAM*np.cos(a)
            if cut: ia = 0.0
            else: ia += (ua-R*ia-ea)/L*dt
            ib += (ub-R*ib-eb)/L*dt
            T = 1.5*P*LAM*(ib*np.cos(a)-ia*np.sin(a))
            f = FR*np.sign(w) if abs(w) > 0.2 else np.clip(T, -FR, FR)
            w += (T-f)/J*dt; th += w*dt
        va, vb = na, nb
        ph = max(abs(ia), abs(-ia/2+ib*0.8660254), abs(ia/2+ib*0.8660254)); peak = max(peak, ph)
        out.append((t, th/15*57.3, w/15, T*15, ph, d, q))
        if ph > trip: return np.array(out), peak, t
    return np.array(out), peak, None
def tell(name, r, a=0.0):
    o, peak, trip = r; m = o[:, 0] >= a
    print("%-46s joint %7.2f..%7.2f deg, at the end %6.2f rad/s; torque %6.1f..%5.1f Nm; peak %5.1f A%s" % (name, (o[m, 1]-o[m, 1][0]).min(), (o[m, 1]-o[m, 1][0]).max(), o[-1, 2], o[m, 3].min(), o[m, 3].max(), peak, "" if trip is None else ", trip %.2f ms after" % ((trip-a)*1e3)))
if __name__ == "__main__":
    for J, what in ((1.56e-4, "rotor alone"), (1.56e-4+0.1/225, "with an arm of 0.1 kg m2")):
        tell("right, 2 Nm, "+what, run(2/15/KT, J, 0.1))
        for th0 in (0.0, 0.1, 0.2, 0.3, 0.4): tell("U and V swapped at rest at %.1f rad, 2 Nm, " % th0+what[:8], run(2/15/KT, J, 0.15, th0=th0, swap_at=0.0))
        tell("U and V swapped at rest, 8 Nm, "+what[:8], run(8/15/KT, J, 0.15, swap_at=0.0))
        tell("U open at 60 rad/s, 2 Nm, "+what[:8], run(2/15/KT, J, 0.15, w0=60, open_at=0.05), 0.05)
        tell("U open at 60 rad/s, 0.5 Nm, "+what[:8], run(0.5/15/KT, J, 0.15, w0=60, open_at=0.05), 0.05)
        tell("U open at 240 rad/s, 2 Nm, "+what[:8], run(2/15/KT, J, 0.15, w0=240, open_at=0.05), 0.05)
