"""Board's arm against the maker's arm on the published servo (all six published friction models). usage: compare_bam.py NAME TAG"""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *; import bamarm
np.set_printoptions(precision=2, suppress=True, linewidth=170)
n, tag = sys.argv[1], sys.argv[2]; tr, m = truth(n), mover(n, tag); c = cal(); S = 4096 / 360
mid = np.array([(x["range_min"] + x["range_max"]) / 2 for x in c]); hom = np.array([x["homing_offset"] for x in c]); lo = c[5]["range_min"]; span = c[5]["range_max"] - lo
def goal_true(g):
    raw = np.trunc(g * 4095 / 360 + mid); raw[..., 5] = np.trunc(np.clip(g[..., 5], 0, 100) / 100 * span + lo); return (raw - (2048 - hom)) / S
marks = [e for e in m["events"] if e["event"] == "after 2 s"]; ends = np.array([e["sim"] for e in marks])
G = goal_true(m["goal"]); start = tr["q"][np.searchsorted(tr["t"], m["tg"][0]) - 1]
board = at(tr, ends); goals = np.array([goal_true(np.array([e["sent"]], float))[0] for e in marks])
def play(model):
    arm = bamarm.Arm(start, model); t = m["tg"][0]; out = []; i = 0; way = []
    for te in ends:
        while t < te:
            while i + 1 < len(G) and m["tg"][i + 1] + 0.002 <= t: i += 1
            arm.step(G[i]); t += arm.dt
            if len(way) < (t - m["tg"][0]) / 0.01: way.append((t, *arm.deg))
        out.append(arm.deg.copy())
    return np.array(out), np.array(way)
print("goals, true degrees"); print(goals); print("board: joint minus goal"); print(board - goals)
for model in "m1 m2 m3 m4 m5 m6".split():
    q, way = play(model); d = board - q; w = np.unravel_index(np.abs(d).argmax(), d.shape)
    print(f"{model}: MuJoCo joint minus goal"); print(q - goals); print("  board minus MuJoCo"); print(d); print(f"  largest {d[w]:+.2f} deg: pose {w[0]}, {J[w[1]]}; more than 1 deg in {(np.abs(d) > 1).sum()} of {d.size}")
    e = np.abs(at(tr, way[:, 0]) - way[:, 1:]); print("  on the way, worst per joint", e.max(0), " 95 % of the time below", np.percentile(e, 95, axis=0))
