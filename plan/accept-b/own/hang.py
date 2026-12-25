"""The chip stands still: the last three duties stay. A motor by its own equations, not Nihilo's.
Bridge as an average source behind 50 mohm; supply 24 V, 20 mohm, takes current back (or not)."""
import numpy as np, sys
R, L, P, KT = 0.050, 28.6e-6, 7, 0.0273
LAM = KT/(1.5*P)
def run(w0, amps, J, t1=0.16, dt=2e-6, load=0.0, trip=1e9, takes=True):
    """w0 motor rad/s, amps of torque current before; J kg m2 at the motor, load Nm against it"""
    th = 0.3; w = w0
    we = P*w
    id_, iq = 0.0, amps
    vd, vq = R*id_-we*L*iq, R*iq+we*L*id_+we*LAM
    # the vector in the stator freezes
    a = th*P
    va, vb = vd*np.cos(a)-vq*np.sin(a), vd*np.sin(a)+vq*np.cos(a)
    ia, ib = id_*np.cos(a)-iq*np.sin(a), id_*np.sin(a)+iq*np.cos(a)
    imax = 0; tmax = 0; tq = []; ang0 = th; when = None; e_back = 0; heat = 0; vbus = 24.0; m = np.array([va, vb])/24.0
    for k in range(int(t1/dt)):
        a = th*P
        ea, eb = -P*w*LAM*np.sin(a), P*w*LAM*np.cos(a)
        va, vb = m*vbus
        ia += (va-R*ia-ea)/L*dt; ib += (vb-R*ib-eb)/L*dt
        iu, iv, iw = ia, -ia/2+ib*0.8660254, -ia/2-ib*0.8660254
        pk = max(abs(iu), abs(iv), abs(iw))
        if pk > imax: imax = pk
        if pk > trip and when is None: when = k*dt; break
        T = 1.5*P*LAM*(ib*np.cos(a)-ia*np.sin(a))
        tq.append(T); tmax = max(tmax, abs(T))
        w += (T-load*np.sign(w) if abs(w) > 0.5 else T)/J*dt; th += w*dt
        ibus = 1.5*(m[0]*ia+m[1]*ib)        # out of the supply
        e_back += min(ibus, 0)*vbus*dt; heat += 1.5*R*(ia*ia+ib*ib)*dt
        if takes: vbus = 24.0-0.05*ibus
        else: vbus = max(24.0-0.7-0.05*max(ibus, 0) if ibus > 0 and vbus <= 23.4 else 0, vbus-ibus/360e-6*dt)
        if vbus > 60: break
    return dict(peak=imax, torque=tmax*15, turned=(th-ang0)/15*57.3, left=w, end=np.hypot(ia, ib), trip=when, heat=heat, vbus=vbus)
if __name__ == "__main__":
    print("motor rad/s, A before, inertia | peak A, peak Nm at the joint, joint turned deg, rad/s left, A at the end, trip at ms, J in copper, VBUS")
    for w0, amps in ((300, 5), (300, 20), (240, 5), (150, 5), (100, 5), (50, 5), (20, 5), (0, 10), (0, 20)):
        for J in (1.56e-4,):
            for trip in (1e9, 70):
                r = run(w0, amps, J, trip=trip)
                print(f"{w0:4d} {amps:3d} {J:.2e} trip {trip if trip<1e8 else '-':>3} | {r['peak']:6.0f} {r['torque']:6.1f} {r['turned']:7.1f} {r['left']:7.0f} {r['end']:6.0f} {('%.2f'%(r['trip']*1e3)) if r['trip'] is not None else '-':>6} {r['heat']:6.1f} {r['vbus']:6.1f}")
