import sys; sys.path.insert(0, __file__.rsplit("/", 1)[0])
from look import *
n = sys.argv[1]; tr, m = truth(n), mover(n)
q = at(tr, m["tp"]); np.set_printoptions(precision=2, suppress=True, linewidth=160)
c = cal()
print("joint  LeRobot minus true joint angle: median, spread (gripper: slope from percent to degrees)")
for j, k in enumerate(J):
    x = m["pos"][:, j]
    if j == 5:
        A1 = np.polyfit(q[:, j], x, 1); print(k, "percent =", A1.round(4), "* deg; 100 % =", round(100 / A1[0], 2), "deg"); continue
    e = x - q[:, j]; print(f"{k:6s} median {np.median(e):6.2f}  min {e.min():6.2f}  max {e.max():6.2f}")
print("reads took wall ms: median", np.median(m["took"]) * 1e3, "max", m["took"].max() * 1e3, " sampling every", np.median(np.diff(m["tp"])).round(4), "s sim")
