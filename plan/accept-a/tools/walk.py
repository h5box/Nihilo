"""How fast each joint walks back after a stop, and how it meets the program again. usage: walk.py NAME t_from(rel) [seconds]"""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *
n, a = sys.argv[1], float(sys.argv[2]); T = float(sys.argv[3]) if len(sys.argv) > 3 else 6
tag = sys.argv[4] if len(sys.argv) > 4 else "mover"; tr, m = truth(n), mover(n, tag); base = m["tg"][0]; t = tr["t"] - base
if len(sys.argv) > 5: base = float(sys.argv[5]); t = tr["t"] - base
off = np.array([np.median(m["pos"][:20, j] - at(tr, m["tp"][:20])[:, j]) if j < 5 else 0 for j in range(6)])
for j in range(6):
    w = (t >= a) & (t < a + T); x = t[w]; q = tr["q"][w, j]; v = np.gradient(q, x); g = np.interp(x + base, m["tg"], m["goal"][:, j]); g = (g - off[j]) if j < 5 else (g - 7.88) / 0.94
    moving = np.abs(v) > 5; first = x[moving][0] if moving.any() else None
    e = g - q; meet = next((i for i in range(1, len(x)) if x[i] > (first or 0) + 0.05 and (np.sign(e[i]) != np.sign(e[1]) or abs(e[i]) < 2.5)), None)
    if first is None: print(J[j], "does not move"); continue
    end = meet if meet else len(x) - 1; k = (x >= first + 0.1) & (x < x[end])
    after = np.abs(v[end:end + 60]).max() if meet else float("nan")
    print(f"{J[j]:5s} starts at +{first:5.2f} s, {e[1]:+6.1f} deg away; walks with {np.median(np.abs(v[k])) if k.any() else float('nan'):5.1f} deg/s (fastest {np.abs(v[k]).max() if k.any() else float('nan'):5.1f}); meets the program at +{x[end]:5.2f} s; fastest within 0.6 s after that {after:5.1f} deg/s")
