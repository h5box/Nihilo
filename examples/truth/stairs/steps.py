"""What each step of the stairs takes. The meter gives a new mean every half second, so each step of 3 s gives four that
lie wholly in it. The beginning of a round is found by the highest step (the flash)."""
import sys
import numpy as np
NAMES = ["rest", "nothing at full speed", "products", "memory", "flash, always a new line", "rest, light on",
         "eight free pins toggled", "serial line 1 Mbaud", "text to the computer, unread", "a block into the flash"]
d = np.loadtxt(sys.argv[1], delimiter=",", skiprows=1)
t, v, i = d[:, 0], d[:, 1], -d[:, 2] * 1e3
new = np.concatenate([[True], np.any(np.diff(d[:, 1:], axis=0) != 0, axis=1)])
t, v, i = t[new], v[new], i[new]
# Where the flash begins: up through 26 mA
ups = [k for k in range(1, len(i)) if i[k - 1] < 26 <= i[k]]
rows = []
for k in ups:
    begin = t[k] - 0.25 - 12  # the step before lasts until about a quarter of a second before
    if begin < t[0] or begin + 30 > t[-1]:
        continue
    row = []
    for n in range(10):
        inside = (t > begin + 3 * n + 1.3) & (t < begin + 3 * n + 2.8)
        row.append(i[inside].mean())
    rows.append(row)
rows = np.array(rows)
print(f"{len(rows)} rounds, {np.mean(v):.3f} V")
for n, name in enumerate(NAMES):
    print(f"{name:30} {rows[:, n].mean():7.3f} mA  +-{np.ptp(rows[:, n]) / 2:5.3f}   {rows[:, n].mean() - rows[:, 0].mean():+7.3f}")
