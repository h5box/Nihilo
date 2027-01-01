"""A camera in bright and in little light: how bright its pictures are and how much they scatter, by the numbers of its package."""

import math
import sys

import numpy
from guest import Guest

WHITE, NOISE, RATE = 16, 0.0098, 100  # lx s, a share of full, pictures a second of mode 1

brain = Guest(sys.argv[1])
assert brain.hello["cameras"]["aside"]["light"] == 400, brain.hello["cameras"]


def looked(**how):
    """The first picture of the scenario, as light: 1 is a full pixel."""
    brain.ask(do="play", scenario="falls")
    rows = brain.ask(do="sees", of=["aside"], mode=1, one_in=100, **how)["rows"]
    brain.ask(do="step", seconds=0.02)
    picture = next(p for p in reversed(brain.seen) if p[0] == rows)
    brain.ask(do="stop", rows=rows)
    v = numpy.frombuffer(picture[-1], "u1") / 255
    return numpy.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)


def bright(picture):
    return float((picture.reshape(-1, 3) @ [0.299, 0.587, 0.114]).mean())


page = looked(noise=False, exposure=False)
for lux in (2000, 400, 100, 20):
    still, seen = looked(light=lux, noise=False), looked(light=lux)
    # Longer first, but not longer than until the next picture; then more gain, 16 at most.
    light = WHITE * 0.16 / bright(page) / lux
    time = min(light, 1 / RATE)
    gain = min(max(light / time, 1), 16)
    assert abs(bright(still) / (bright(page) * lux * time * gain / WHITE) - 1) < 0.01, (lux, bright(still))
    # Where no byte is at an end of its range: light comes in grains.
    plain = (still > 0.02) & (still < 0.5)
    scatter = math.sqrt(((seen - still)[plain] ** 2 / (still[plain] * gain)).mean())
    print(f"{lux} lx: {time * 1000:.1f} ms, gain {gain:.2f}, a full pixel at gain 1 scatters by {scatter:.3%}")
    assert plain.mean() > 0.2 and abs(scatter / NOISE - 1) < 0.06, (lux, scatter)
    assert abs((seen - still)[plain].mean()) < 1e-3

# That of the scene counts if nobody asks for another, and the same is the same again.
assert numpy.array_equal(looked(), looked(light=400)) and not numpy.array_equal(looked(), looked(light=100))
for wrong in ({"light": 0}, {"light": -3}):
    assert brain.refused(do="sees", of=["aside"], mode=1, **wrong)[0] == "T016"
print("ok")
