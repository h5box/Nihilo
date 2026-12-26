"""What each step of rp2040-stairs takes, from the file of the meter: python steps.py METER.csv

The meter gives a new mean every half second, and that mean lags by about as much, so a step of 3 s gives the readings
between 1.4 s and 2.9 s after its beginning. Where a round begins is found by itself: there the readings of all its steps
scatter least. The first round runs without USB and has two steps more."""
import sys

import numpy as np

NAMES = ["rest", "nothing at full speed", "products", "memory", "words of the flash", "DMA from memory to memory", "eight machines of PIO",
         "eight slices of PWM", "the converter without a pause", "a serial line at 1 Mbaud, to itself", "SPI at 62.5 MHz, to itself",
         "rest with all blocks out of reset", "rest with the light on", "nothing at full speed with 12 MHz", "rest with 12 MHz"]
d = np.loadtxt(sys.argv[1], delimiter=",", skiprows=1)
new = np.concatenate([[True], d[1:, 2] != d[:-1, 2]])
t, v, i = d[new, 0], d[new, 1], -1e3 * d[new, 2]


def steps(begin, n):
    inside = [(t > begin + 3 * k + 1.4) & (t < begin + 3 * k + 2.9) for k in range(n)]
    return [i[w] for w in inside] if all(w.sum() >= 2 for w in inside) else None


def best(first, last, n):
    tries = [(max(np.ptp(s) for s in found), at) for at in np.arange(first, last, 0.05) if (found := steps(at, n))]
    least = min(worst for worst, _ in tries)
    at = float(np.median([at for worst, at in tries if worst < least + 0.02]))
    return at, steps(at, n)


# The chip is in its boot loader before (11 mA) and after (10 mA); between the rounds it draws least of all.
low = t[i < 5]
one, first = best(low[0] - 13 * 3 - 1.5, low[0] - 13 * 3 + 0.5, 15)
two, second = best(low[-1] + 3, low[-1] + 7, 13)
print(f"# {np.mean(v):.3f} V at the plug; the first round began at {one:.1f} s of the file, the second at {two:.1f} s")
print(f"# {'step':38} {'alone':>7} {'with USB':>9}  mA, each +-0.05 as the readings of a step scatter")
for k, name in enumerate(NAMES):
    print(f"{k:2} {name:37} {first[k].mean():7.2f} " + (f"{second[k].mean():9.2f}" if k < 13 else f"{'-':>9}"))
print("# most scatter within a step:", f"{max(np.ptp(s) for s in first + second) / 2:.3f} mA")
