"""Did a joint ever leave the range between the goals that the program had sent so far, where it started and where it lay when its supply came back? All trials at once.
For each trial: how far beyond that range at most (deg), which joint, when, and whether the servos had their supply; and the fastest joint."""
import pathlib, sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *
S = 4096 / 360; c = cal(); mid = np.array([(x["range_min"] + x["range_max"]) / 2 for x in c]); hom = np.array([x["homing_offset"] for x in c]); first = c[5]["range_min"]; span = c[5]["range_max"] - first
low, high = np.array([x["range_min"] for x in c]), np.array([x["range_max"] for x in c])
def goal_true(g):   # LeRobot's units to true degrees, cut to the limits that LeRobot wrote into the servos
    raw = np.trunc(g * 4095 / 360 + mid); raw[:, 5] = np.trunc(np.clip(g[:, 5], 0, 100) / 100 * span + first); return (np.clip(raw, low, high) - (2048 - hom)) / S
E = pathlib.Path(__file__).resolve().parent.parent / "evidence"; worst = []
for f in sorted(E.glob("*.truth.csv")):
    n = f.name.split(".")[0]; logs = [p.name.split(".")[1] for p in E.glob(f"{n}.*.jsonl")]
    if not logs: continue
    tr = truth(n); T, Q = tr["t"], tr["q"]; goals = []
    for tag in logs:
        try: m = mover(n, tag)
        except Exception: continue
        if len(m["tg"]): goals.append((m["tg"], goal_true(m["goal"])))
    if not goals: continue
    tg = np.concatenate([g[0] for g in goals]); G = np.concatenate([g[1] for g in goals]); o = np.argsort(tg); tg, G = tg[o], G[o]
    hi = np.maximum.accumulate(np.vstack([Q[:1], G])); lo = np.minimum.accumulate(np.vstack([Q[:1], G])); k = np.searchsorted(tg, T)
    on = tr["v"] > 6; came = np.flatnonzero(on[1:] & ~on[:-1]) + 1; up, down = hi[k].copy(), lo[k].copy()
    for i in came: up[i:] = np.maximum(up[i:], Q[i]); down[i:] = np.minimum(down[i:], Q[i])   # where the arm lay when its supply came back counts too
    out = np.maximum(Q - up, down - Q)
    v = np.abs(np.gradient(Q, T, axis=0)); a = np.unravel_index(np.where(on[:, None], out, -9).argmax(), out.shape); b = np.unravel_index(np.where(~on[:, None], out, -9).argmax(), out.shape); w = np.unravel_index(v.argmax(), v.shape)
    worst.append(out[a]); print(f"{n:5s} with supply: {max(out[a], 0):5.2f} deg beyond ({J[a[1]]} at {T[a[0]] - tg[0]:6.2f} s)   without: {max(out[b], 0) if (~on).any() else 0:5.1f} deg ({J[b[1]]})   fastest {v[w]:4.0f} deg/s ({J[w[1]]})")
print(len(worst), "trials with LeRobot; furthest beyond its goals with the supply on:", round(float(max(worst)), 2), "deg")
