"""When the board stops the arm after an event (its light goes out), how far the arm goes until it rests, how long until it runs again"""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *
np.set_printoptions(precision=1, suppress=True, linewidth=170)
for spec in sys.argv[1:]:
    n, a = spec.split("@"); a = float(a); tr, m = truth(n), mover(n); t = tr["t"] - m["tg"][0]; q = tr["q"]
    i0 = np.searchsorted(t, a); off = next((i for i in range(i0, len(t)) if tr["status"][i] < 1.5), None)
    if off is None: print(f"{n} @ +{a}: the board goes on running"); continue
    v = np.abs(np.gradient(q, t, axis=0)); rest = next((i for i in range(off, len(t)) if v[i:i + 20].max() < 1), None); on = next((i for i in range(off, len(t)) if tr["status"][i] > 1.5), None)
    two = min(len(t) - 1, np.searchsorted(t, a + 2))
    print(f"{n} @ +{a}: light out after {1000 * (t[off] - a):5.0f} ms; moved until then {np.abs(q[off] - q[i0]).max():5.1f} deg (worst joint); in the 2 s after the event {np.ptp(q[i0:two + 1], axis=0)}, fastest {v[i0:two + 1].max(0)}; runs again at +{t[on]:.2f} s" if on else f"{n} @ +{a}: light out after {1000 * (t[off] - a):.0f} ms, never runs again")
