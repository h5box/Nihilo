"""How the arm falls without a supply, from where it was when the stop was pressed in trial c1: motor terminals open."""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *; from mjservo import Arm
tr, m = truth("c1"), mover("c1"); t0 = m["tg"][0] + 5.2; q0 = at(tr, np.array([t0]))[0]; limit = 100
def fall(q0, T=5, **k):
    a = Arm(q0, **k); a.on = False; out = []
    for i in range(int(T / a.dt)): a.step(a.deg); out.append(a.deg.copy())
    return np.array(out), a.dt
w = (tr["t"] >= t0) & (tr["t"] < t0 + 4.7); b = tr["q"][w]; tb = tr["t"][w] - t0
def tell(name, q, dt):
    d = q[:, 1] - q[0, 1]; v = np.gradient(q[:, 1], dt); s = lambda x: next((round(i * dt, 2) for i in range(len(d)) if d[i] >= x), None)
    print(f"{name:58s} lift falls 10 deg after {s(10)} s, 30 after {s(30)} s, 60 after {s(60)} s; {d[min(len(d) - 1, int(2 / dt))]:.1f} deg in 2 s; fastest {np.abs(v).max():.0f} deg/s")
print("start", q0.round(1)); q = np.array([np.interp(np.arange(0, 4.7, 0.01), tb, b[:, j]) for j in range(6)]).T; tell("the board's arm", q, 0.01)
q, dt = fall(q0, loss=0); tell("MuJoCo, published servo (friction 0.2 Nm, no gear loss)", q, dt)
q, dt = fall(q0, loss=0.523); tell("MuJoCo, with the gear loss of 52.3 % (load drives)", q, dt)
q, dt = fall([0, 80, -80, 0, 0, 40], loss=0); tell("stretched out, published servo", q, dt)
q, dt = fall([0, 80, -80, 0, 0, 40], loss=0.523); tell("stretched out, with the gear loss", q, dt)
