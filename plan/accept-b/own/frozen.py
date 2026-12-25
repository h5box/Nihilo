"""The encoder says the same angle for ever while the joint moves: my own loop and motor. The current stands still in the stator."""
import numpy as np
from loop import R, L, P, KT, TS, LAM, KP, KI, FR, VMAX
def run(w0, J, amps=19.5, t1=1.0, n=5, fr=FR):
    a0 = 0.0; c, s = np.cos(a0), np.sin(a0); th, w, ia, ib, xd, xq = 0.0, w0, 0.0, amps, 0.0, R*amps; va = vb = 0.0; dt = TS/n; out = []; peak = 0; back = 0.0
    for k in range(int(t1/TS)):
        d, q = ia*c+ib*s, -ia*s+ib*c; ed, eq = -d, amps-q; xd += KI*ed; xq += KI*eq
        vd, vq = KP*ed+xd, KP*eq+xq; m = np.hypot(vd, vq)
        if m > VMAX: vd *= VMAX/m; vq *= VMAX/m
        na, nb = vd*c-vq*s, vd*s+vq*c
        for i in range(n):
            ua, ub = (va, vb) if i < n//2 else (na, nb)
            a = P*th; ea, eb = -P*w*LAM*np.sin(a), P*w*LAM*np.cos(a)
            ia += (ua-R*ia-ea)/L*dt; ib += (ub-R*ib-eb)/L*dt
            T = 1.5*P*LAM*(ib*np.cos(a)-ia*np.sin(a)); f = fr*np.sign(w) if abs(w) > 0.2 else np.clip(T, -fr, fr)
            w += (T-f)/J*dt; th += w*dt; back = min(back, 1.5*(ua*ia+ub*ib))
        va, vb = na, nb; peak = max(peak, abs(ia), abs(-ia/2+ib*0.8660254), abs(ia/2+ib*0.8660254)); out.append((k*TS, th/15*57.3, w/15, T*15))
    o = np.array(out); still = np.where(np.abs(o[:, 2]) > 0.3)[0]; return o, peak, back, o[still[-1], 0] if len(still) else 0
if __name__ == "__main__":
    for w0 in (125.0, 240.0):
        for J, what in ((1.56e-4, "rotor alone"), (1.56e-4+0.1/225, "arm of 0.1 kg m2")):
            o, peak, back, t = run(w0, J)
            print("%3.0f rad/s, %-17s peak %4.1f A, turned %5.1f deg, stands after %4.0f ms, most power back %4.0f W; torque %5.1f..%4.1f Nm" % (w0, what, peak, o[-1, 1], t*1e3, -back, o[:, 3].min(), o[:, 3].max()))
