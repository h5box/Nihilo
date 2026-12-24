"""Does the arm follow after a stop as it did before: lag of each joint behind the program (deg, largest) in two windows. usage: track.py NAME a..b c..d"""
import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *
np.set_printoptions(precision=2, suppress=True, linewidth=200)
n = sys.argv[1]; tr, m = truth(n), mover(n); t = tr["t"] - m["tg"][0]; g = np.array([np.interp(t, m["tg"] - m["tg"][0], m["goal"][:, j]) for j in range(6)]).T
for w in sys.argv[2:]:
    a, b = map(float, w.split("..")); s = (t >= a) & (t < b); d = tr["q"][s] - g[s]
    print(f"{n} {w}: joint minus goal, mean {d.mean(0)} largest {np.abs(d - d.mean(0)).max(0)}")
