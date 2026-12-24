"""For each fault: how far every joint moves in the 2 s after it, when the light goes out, how fast at most, and the walk back.
usage: after.py [NAME@seconds ..]   seconds after my program began to move; angles in true degrees"""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *
np.set_printoptions(precision=1, suppress=True, linewidth=200)
DEFAULT = "c1@5 c1t@5 c2a@5 c2b@5 c2c@5 c3@5 c4@5 c4@14 c5@5 c6@5 c8a@4 c8b@16 c8c@4".split()
for w in sys.argv[1:] or DEFAULT:
    n, e = w.split("@"); e = float(e); tr, m = truth(n), mover(n); t = tr["t"] - m["tg"][0]; q = tr["q"]
    i0 = np.searchsorted(t, e); i2 = min(len(t) - 1, np.searchsorted(t, e + 2)); s = slice(i0, i2 + 1)
    out = next((round((t[i] - e) * 1000) for i in range(i0, len(t)) if tr["status"][i] < 1.5), None)
    v = np.abs(np.gradient(q, t, axis=0)) if len(t) > 3 else 0
    print(f"{n:4s} at {e:g} s: light out after {out} ms; moved in 2 s {q[i2] - q[i0]}; widest {np.ptp(q[s], 0)}; fastest {v[s].max(0)} deg/s; VSERVO {tr['v'][s].min():.2f}..{tr['v'][s].max():.2f}")
