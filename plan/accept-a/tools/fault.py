"""What the arm did around an event: usage fault.py NAME t_event(rel) [length]"""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *
np.set_printoptions(precision=1, suppress=True, linewidth=170)
n = sys.argv[1]; tr, m = truth(n), mover(n); base = m["tg"][0]; t = tr["t"] - base; q = tr["q"]; v = np.gradient(q, tr["t"], axis=0)
print("events:", [l.strip()[9:150] for l in open(A / f"{n}.bench.txt") if "SET" in l or "BOARD" in l or "kill" in l])
for a, b in [tuple(float(x) for x in s.split("..")) for s in sys.argv[2:]]:
    w = (t >= a) & (t < b); 
    if not w.any(): continue
    print(f"+{a:5.2f}..{b:5.2f} s: moved by {q[w][-1] - q[w][0]}  widest swing {np.ptp(q[w], axis=0)}  fastest deg/s {np.abs(v[w]).max(0)}  VSERVO {tr['v'][w].min():.2f}..{tr['v'][w].max():.2f}  led {tr['status'][w].min():.1f}..{tr['status'][w].max():.1f}")
g = m["goal"]; print("fastest of the goals, deg/s", np.abs(np.gradient(g[:, :5], m["tg"], axis=0))[150:].max(0))
err = [e for e in m["events"] if "error" in e]; print(len(err), "errors; first", err[0] if err else None)
seen = {}
for e in err: seen.setdefault(e["error"], []).append(round(e["sim"] - base, 2))
for k, x in seen.items(): print("  ", len(x), "x", k[:300], "from", x[0], "to", x[-1])
print([ (e["event"], round(e["sim"]-base,2)) for e in m["events"] if "error" not in e])
