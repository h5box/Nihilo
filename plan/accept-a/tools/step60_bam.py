"""The same 60 degree moves in MuJoCo on the published servo (BAM m1, m6): how long, and does it overshoot"""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *; import bamarm
tr, m = truth("s60"), mover("s60"); c = cal(); S = 4096 / 360
mid = np.array([(x["range_min"] + x["range_max"]) / 2 for x in c]); hom = np.array([x["homing_offset"] for x in c]); lo = c[5]["range_min"]; span = c[5]["range_max"] - lo
def goal_true(g):
    raw = np.trunc(g * 4095 / 360 + mid); raw[..., 5] = np.trunc(np.clip(g[..., 5], 0, 100) / 100 * span + lo); return (raw - (2048 - hom)) / S
G = goal_true(m["goal"]); k = np.where(np.abs(np.diff(m["goal"], axis=0)).max(1) > 20)[0] + 1
def tell(name, t, q, t0, j, a, b):
    s = np.sign(b - a); w = (t >= t0) & (t < t0 + 1.9); x, y = t[w] - t0, q[w, j]; f = lambda p: next((round(float(x[i]), 3) for i in range(len(x)) if s * (y[i] - y[0]) >= p * s * (y[-1] - y[0])), None)
    return f"{name}: 50 % {f(.5)} s, 98 % {f(.98)} s, beyond where it rests {max(0, (s * (y - y[-1])).max()):.2f} deg, rests {y[-1] - b:+.2f} from the goal, fastest {np.abs(np.gradient(y, x)).max():.0f} deg/s"
sims = {}
for model in ("m1", "m6"):
    arm = bamarm.Arm(tr["q"][np.searchsorted(tr["t"], m["tg"][0]) - 1], model); t = m["tg"][0]; i = 0; out = []
    while t < m["tg"][-1]:
        while i + 1 < len(G) and m["tg"][i + 1] + 0.002 <= t: i += 1
        arm.step(G[i]); t += arm.dt
        if len(out) < (t - m["tg"][0]) / 0.01: out.append((t, *arm.deg))
    out = np.array(out); sims[model] = (out[:, 0], out[:, 1:])
for n in k:
    j = int(np.abs(m["goal"][n] - m["goal"][n - 1]).argmax()); a, b = G[n - 1][j], G[n][j]; t0 = m["tg"][n]; print(f"{J[j]} {a:.0f} -> {b:.0f}")
    print("   " + tell("board      ", tr["t"], tr["q"], t0, j, a, b))
    for model, (t, q) in sims.items(): print("   " + tell(f"MuJoCo {model}  ", t, q, t0, j, a, b))
