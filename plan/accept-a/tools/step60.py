import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *
n = sys.argv[1]; tr, m = truth(n), mover(n); base = m["tg"][0]
print("sampling through LeRobot: median", np.median(np.diff(m["tp"])).round(4), "s, largest gap", np.diff(m["tp"]).max().round(3), "s;", len(m["tp"]), "samples")
i = np.where(np.abs(np.diff(m["goal"], axis=0)).max(1) > 20)[0] + 1
for k in i:
    t0 = m["tg"][k]; j = int(np.abs(m["goal"][k] - m["goal"][k - 1]).argmax()); a, b = m["goal"][k - 1, j], m["goal"][k, j]; s = np.sign(b - a)
    w = (m["tp"] >= t0 - 0.03) & (m["tp"] < t0 + 1.9); t = m["tp"][w] - t0; x = m["pos"][w, j]; x0 = x[0]; xe = x[-1]
    wt = (tr["t"] >= t0) & (tr["t"] < t0 + 1.9); q = tr["q"][wt, j]; tt = tr["t"][wt] - t0; v = np.gradient(q, tt)
    dur = lambda f: next((round(float(tt[ii]), 3) for ii in range(len(q)) if s * (q[ii] - q[0]) >= f * s * (q[-1] - q[0])), None)
    hit = next((round(float(t[ii]), 3) for ii in range(len(x)) if s * (x[ii] - b) >= -2), None)
    print(f"{J[j]:5s} {a:6.0f} -> {b:4.0f}: LeRobot within 2 deg after {hit} s; ends {xe - b:+.2f} deg from the goal; beyond where it rests {max(0, (s * (x - xe)).max()):.2f} deg, beyond the goal {max(0, (s * (x - b)).max()):.2f} deg;"
          f" true: 10 % {dur(.1)} s, 50 % {dur(.5)} s, 90 % {dur(.9)} s, 98 % {dur(.98)} s, fastest {np.abs(v).max():.0f} deg/s, overshoot {max(0, (s * (q - q[-1])).max()):.2f} deg")
