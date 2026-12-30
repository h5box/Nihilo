"""The temperature of a mat that is heated: as its model tells it, and as a net says it, a volt for ten degrees."""

import sys

from guest import Guest

brain = Guest(sys.argv[1])
assert brain.ask(do="rows", of=["temperature pad", "volts WARMTH"], every=0.1)["columns"] == ["temperature pad", "volts WARMTH"]
brain.ask(do="step", seconds=5, set={"supply.volts": 12})
warm = [v for _, _, v in brain.rows]
assert len(warm) == 50 and all(abs(celsius - 10 * volts) < 0.05 for celsius, volts in warm[1:]), warm
assert abs(warm[1][0] - 25) < 0.5 and warm[-1][0] > 30, (warm[1], warm[-1])
print(f"{warm[1][0]:.1f} C, after 5 s {warm[-1][0]:.1f} C")
