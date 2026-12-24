"""How the arm falls without a supply, from where it was 0.25 s after the stop was pressed: the board's arm against the maker's arm on
the published servo (BAM, friction models m1 and m6), motor without torque. usage: fall_bam.py [trial ..]"""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *; import bamarm
np.set_printoptions(precision=1, suppress=True, linewidth=170)
def tell(name, q, dt):
    j = int(np.argmax(np.abs(q[:, 1:3] - q[0, 1:3]).max(0))) + 1; d = np.abs(q[:, 1:4] - q[0, 1:4]); far = d.max(1); s = lambda x: next((round(i * dt, 2) for i in range(len(far)) if far[i] >= x), None)
    print(f"  {name:28s} a joint has sunk 10 deg after {s(10)} s, 30 deg after {s(30)} s; after 2 s lift, elbow, wrist {q[int(2 / dt), 1:4] - q[0, 1:4]}; at the end {q[-1, 1:4] - q[0, 1:4]}")
for n in sys.argv[1:] or ["c1", "c1w", "c1u", "c1s"]:
    tr, m = truth(n), mover(n); t0 = m["tg"][0] + 5.25; q0 = at(tr, np.array([t0]))[0]; w = np.arange(0, 4.4, 0.01)
    print(n, "from", q0); tell("the board's arm", np.array([np.interp(t0 + w, tr["t"], tr["q"][:, j]) for j in range(6)]).T, 0.01)
    for k in ("m1", "m6"):
        a = bamarm.Arm(q0, k, torque=False); out = []
        for i in range(int(4.4 / a.dt)): a.step(a.deg); out.append(a.deg.copy())
        tell(f"MuJoCo, published servo {k}", np.array(out), a.dt)
