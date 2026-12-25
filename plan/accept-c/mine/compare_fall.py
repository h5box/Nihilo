"""The simulated fall after the stop against my own model from the same start."""
import sys, csv, math; sys.path.insert(0, "mine")
import numpy as np
from fall import *
J = ["turn", "shoulder", "elbow", "nod", "aside", "roll"]
rows = []
for f in sys.argv[1:]:
    rows += [r for r in csv.DictReader(open(f))]
t0 = float(rows[0]["t"])
q = lambda r: np.array([float(r[j + "_deg"]) for j in J]); w = lambda r: np.array([float(r[j + "_degs"]) for j in J])
s = rows[0]
np.set_printoptions(precision=1, suppress=True)
T = float(rows[-1]["t"]) - t0
print("start at %.1f ms" % (t0*1e3), q(s), "deg", w(s), "deg/s; for %.0f ms" % (T*1e3))
for label, k in {"friction of the source": {}, "friction doubled": dict(eta=.56, dry=2*MOTOR_DRY*RATIO), "none": dict(eta=1, dry=0, servo_dry=0)}.items():
    out, m, d = run(np.radians(q(s)), np.radians(w(s)), T, loose=range(6), every=.01, **k)
    print(label)
    for t, a, v in out[::max(1, len(out)//6)]:
        r = min(rows, key=lambda r: abs(float(r["t"]) - t0 - t))
        print("  +%3.0f ms simulated" % (t*1e3), q(r), " mine", np.degrees(a), " shoulder deg/s", round(w(r)[1]), round(math.degrees(v[1])))
