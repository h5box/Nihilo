"""As fall_bam.py, but from the moment at which the board takes the servos' supply away: the new arm falls at once, so a start 0.25 s
later would begin MuJoCo at rest with an arm that already moves. usage: fall_from_press.py SECONDS_AFTER_PRESS [trial ..]"""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *; import bamarm
np.set_printoptions(precision=1, suppress=True, linewidth=170)
after = float(sys.argv[1])
for n in sys.argv[2:] or ["c1", "c1w", "c1u", "c1s"]:
    tr, m = truth(n), mover(n); t0 = m["tg"][0] + 5.0 + after; q0 = at(tr, np.array([t0]))[0]; w = np.arange(0, 1.95, 0.01)
    board = np.array([np.interp(t0 + w, tr["t"], tr["q"][:, j]) for j in range(6)]).T
    v0 = (board[1] - board[0]) / 0.01
    print(n, "from", q0, "speed then", v0)
    a = bamarm.Arm(q0, "m6", torque=False); out = []
    for i in range(int(1.95 / a.dt)): out.append(a.deg.copy()); a.step(a.deg)
    out = np.array(out); mj = np.array([np.interp(w, np.arange(len(out)) * a.dt, out[:, j]) for j in range(6)]).T
    for name, q in (("the board's arm", board), ("MuJoCo, BAM m6", mj)):
        s = lambda j, x: next((round(float(w[i]), 2) for i in range(len(w)) if abs(q[i, j] - q[0, j]) >= x), None)
        print(f"  {name:16s} lift 10/30/60/end-5 deg after {s(1,10)} {s(1,30)} {s(1,60)} {s(1,abs(q[-1,1]-q[0,1])-5)} s; elbow 10 deg after {s(2,10)}; after 1.9 s lift, elbow, wrist {q[-1,1:4]-q[0,1:4]}")
