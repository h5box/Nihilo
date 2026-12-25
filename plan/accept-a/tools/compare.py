"""Board's arm against MuJoCo's for the goals that LeRobot sent in a trial. usage: compare.py NAME TAG"""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *; from mjservo import Arm, KT, R, V, GAIN; from arm_model import load, gravity
np.set_printoptions(precision=2, suppress=True, linewidth=170)
n, tag = sys.argv[1], sys.argv[2]; tr, m = truth(n), mover(n, tag); c = cal(); S = 4096 / 360
mid = np.array([(x["range_min"] + x["range_max"]) / 2 for x in c]); hom = np.array([x["homing_offset"] for x in c]); lo = c[5]["range_min"]; span = c[5]["range_max"] - lo
def goal_true(g):
    raw = np.trunc(g * 4095 / 360 + mid); raw[..., 5] = np.trunc(np.clip(g[..., 5], 0, 100) / 100 * span + lo); return (raw - (2048 - hom)) / S
def to_true(p):
    q = (p * 4095 / 360 + mid - (2048 - hom)) / S; q[..., 5] = (p[..., 5] / 100 * span + lo - (2048 - hom[5])) / S; return q
marks = [e for e in m["events"] if e["event"] == "after 2 s"]
G = goal_true(m["goal"]); start = tr["q"][np.searchsorted(tr["t"], m["tg"][0]) - 1]
ends = np.array([e["sim"] for e in marks])
def play(**k):
    arm = Arm(start, **k); t = m["tg"][0]; out = []; i = 0; way = []
    for j, te in enumerate(ends):
        while t < te:
            while i + 1 < len(G) and m["tg"][i + 1] + 0.002 <= t: i += 1
            arm.step(G[i]); t += arm.dt
            if len(way) < (t - m["tg"][0]) / 0.01: way.append((t, *arm.deg))
        out.append(arm.deg.copy())
    return np.array(out), np.array(way)
board = at(tr, ends); goals = np.array([goal_true(np.array([e["sent"]], float))[0] for e in marks]); lerobot = np.array([to_true(np.array([e["read"]], float))[0] for e in marks])
print("what LeRobot reads minus the true angle, worst of all joints and poses:", np.abs(lerobot - board).max().round(3), "deg")
print("read back minus sent, LeRobot's own units:"); print(np.array([np.array(e["read"]) - np.array(e["sent"]) for e in marks]))
K = KT / R * V * GAIN * 16 * np.pi / 180; mm = load(); sag = np.array([gravity(mm, b)[0] / K for b in board])
print("board: joint minus goal, deg"); print(board - goals); print("weight / stiffness alone (no friction), deg"); print(sag)
print("  board minus that: worst", np.abs(board - goals - sag).max().round(2))
for label, k in (("published servo (BAM m1), no gear loss", dict(loss=0)), ("the same with the gear loss of 52.3 % as friction", dict(loss=0.523))):
    q, way = play(**k); print(f"MuJoCo, {label}: joint minus goal"); print(q - goals); d = board - q; w = np.unravel_index(np.abs(d).argmax(), d.shape)
    print("  board minus MuJoCo at the ends of the poses"); print(d); print(f"  largest {d[w]:.2f} deg: pose {w[0]}, {J[w[1]]}")
    e = at(tr, way[:, 0]) - way[:, 1:]; print("  along the whole way, worst per joint", np.abs(e).max(0), " 95 % of the time below", np.percentile(np.abs(e), 95, axis=0))
