import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *
n, j, a, b, dt = sys.argv[1], int(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4]), float(sys.argv[5])
tr, m = truth(n), mover(n); base = m["tg"][0]; t = tr["t"] - base; q = tr["q"][:, j]; v = np.gradient(q, tr["t"]); off = np.median(m["pos"][:20, j] - at(tr, m["tp"][:20])[:, j]) if j < 5 else 0
print(J[j], "  t   LeRobot's goal (true deg)  joint  speed")
for x in np.arange(a, b, dt):
    print(f"{x:6.2f} {np.interp(x, m['tg'] - base, m['goal'][:, j]) - off:8.1f} {np.interp(x, t, q):8.1f} {np.interp(x, t, v):8.1f}  VSERVO {np.interp(x, t, tr['v']):5.2f}")
