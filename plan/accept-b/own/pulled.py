"""Plug pulled at 240 rad/s, then a stop: does the page's rule (gives back all up to 27 V, less and less above, nothing from 32 V on) hold the supply
below 34 V with 360 uF? My own loop and motor, not Nihilo's code."""
import numpy as np
from loop import R, L, P, KT, TS, LAM, KP, KI, FR
def run(C=360e-6, w0=240.0, J=1.56e-4, watts=1.2, t1=0.12, limit=True, n=10, brake=20.0, late=1):
    th, w, ia, ib, xd, xq, V = 0.0, w0, 0.0, 0.0, 0.0, 0.0, 24.0; va = vb = 0.0; top = 0; dt = TS/n; seen = [24.0]*(late+1); out = []
    for k in range(int(t1/TS)):
        t = k*TS; seen = seen[1:]+[V]; Vm = seen[0]
        want = 0.0
        if t > 0.002 and w > 0.5:
            want = -brake
            if limit:
                f = np.clip((32.0-Vm)/5.0, 0, 1); pmax = max(w*KT*brake-1.5*R*brake**2, 0)*f     # W that may go back
                e = w*KT; disc = e*e-6*R*pmax; i = (e-np.sqrt(disc))/(3*R) if disc > 0 else brake  # smaller current that gives pmax
                want = -min(brake, i)
        a = P*th; c, s = np.cos(a), np.sin(a); d, q = ia*c+ib*s, -ia*s+ib*c; VM = max(Vm, 5)/np.sqrt(3)*0.95
        ed, eq = -d, want-q; xd += KI*ed; xq += KI*eq
        vd, vq = KP*ed+xd-P*w*L*q, KP*eq+xq+P*w*(L*d+LAM); m = np.hypot(vd, vq)
        if m > VM: vd *= VM/m; vq *= VM/m
        a2 = a+P*w*TS; c, s = np.cos(a2), np.sin(a2); na, nb = (vd*c-vq*s)*V/max(Vm, 5), (vd*s+vq*c)*V/max(Vm, 5)
        for i in range(n):
            ua, ub = (va, vb) if i < n//2 else (na, nb)
            a = P*th; ea, eb = -P*w*LAM*np.sin(a), P*w*LAM*np.cos(a)
            ia += (ua-R*ia-ea)/L*dt; ib += (ub-R*ib-eb)/L*dt
            T = 1.5*P*LAM*(ib*np.cos(a)-ia*np.sin(a)); w += (T-FR*np.sign(w))/J*dt; th += w*dt
            V += -(1.5*(ua*ia+ub*ib)+watts)/(C*max(V, 3))*dt
        va, vb = na, nb; top = max(top, V); out.append((t, V, w, want))
    return np.array(out), top
if __name__ == "__main__":
    for kw in (dict(), dict(late=2), dict(late=4), dict(C=250e-6), dict(J=1.56e-4+0.1/225), dict(w0=300.0), dict(limit=False, t1=0.004)):
        o, top = run(**kw); k = np.argmax(o[:, 1])
        print("%-36s highest supply %.1f V at %.1f ms, at the end %.1f V, motor %.0f rad/s after %.0f ms" % (kw, top, o[k, 0]*1e3, o[-1, 1], o[-1, 2], o[-1, 0]*1e3))
