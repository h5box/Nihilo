"""Faults at the full speed of a jump by 90 deg: how far does the pan go on, and how far would the published servo without torque."""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *; import bamarm
for n, what in (("c1j", "emergency stop"), ("c2j", "wire of servo 3 breaks"), ("c5j", "USB cable pulled")):
    tr, m = truth(n), mover(n); t = tr["t"] - m["tg"][0]; q = tr["q"][:, 0]; v = np.gradient(q, t); e = 4.25; i = np.searchsorted(t, e); out = next((k for k in range(i, len(t)) if tr["status"][k] < 1.5), None)
    j = min(len(t) - 1, np.searchsorted(t, e + 1.5)); top = q[i:j].max()
    print(f"{n} {what}: at {e} s the pan is at {q[i]:.1f} deg with {v[i]:.0f} deg/s; light out after {(t[out] - e) * 1000:.0f} ms at {q[out]:.1f} deg with {v[out]:.0f} deg/s; furthest {top:.1f}, at rest {q[j]:.1f}: {top - q[i]:.1f} deg from the fault, {top - q[j]:.1f} of them come back; fastest {v[i:j].max():.0f} deg/s")
    if n == "c1j":
        q0 = tr["q"][out]; v0 = np.array([np.gradient(tr["q"][:, k], t)[out] for k in range(6)])
        for k in ("m1", "m6"):
            a = bamarm.Arm(q0, k, torque=False); a.d.qvel[:] = np.radians(v0); far = 0
            for _ in range(int(1.5 / a.dt)): a.step(a.deg); far = max(far, a.deg[0] - q0[0])
            print(f"    MuJoCo, published servo {k} without torque from there: the pan goes on for {far:.1f} deg (board's arm {top - q[out]:.1f})")
