"""The same as brain.py, by a camera: nobody tells this program where the cup is, and it says so when it does not see one.

    nihilo dev --steps                                                      in this directory, and then, beside it,
    PYTHONPATH=../../python python3 looks.py [x y, of the cup, mm]          with `numpy` and `websockets`
"""

import math
import pathlib
import sys

import numpy
from brain import SHELF, Hand, begins
from nihilo_gym import Live

GLASS = (262, -2.5, 492)  # mm: where the camera hangs. It looks straight down, +x to the right of its picture and +y up
TABLE, TALL, WIDE = 134, 70, 40  # mm: how high the table is, and the cup, and how wide
ASIDE = -64  # degrees: there the arm does not stand before the table


class Seeing(Hand):
    def __init__(self, live, **how):
        live.sees("eye", mode=1, one_in=50, **how)
        self.focus = live.about["cameras"]["eye"]["modes"][1]["focus"]
        super().__init__(live)

    def cup(self):
        self.go(ASIDE, 0)
        still = self.simulation.seconds
        # What comes now was taken while the arm was still on its way.
        while self.simulation.pictures["eye"].seconds < still:
            self.now = self.simulation.step(0.05)
        _, width, height, pixels = self.simulation.pictures["eye"]
        # Each pixel with the 24 around it: one alone scatters too much in little light.
        sharp = numpy.frombuffer(pixels, "u1").reshape(height, width, 3).astype(float)
        red, _, blue = sum(numpy.roll(sharp, (i // 5 - 2, i % 5 - 2), (0, 1)) for i in range(25)).transpose(2, 0, 1)
        down, right = numpy.nonzero((blue > 1.6 * red) & (blue > 0.2 * blue.mean()))
        if len(down) < 100:
            raise SystemExit("there is no blue cup in the picture")
        blue = numpy.array([right - width / 2 + 0.5, height / 2 - down - 0.5])
        # The rim is nearer to the glass than all below it, so it reaches farthest from the middle of the picture.
        scale = self.focus / (GLASS[2] - TABLE - TALL)
        way = blue.mean(1) / max(math.hypot(*blue.mean(1)), 1e-9)
        middle = way * ((way @ blue).max() / scale - WIDE / 2)
        # Does a cup that stands there look like this? Its rim is a full circle, and between the circles of rim and foot there is its side.
        rim, foot = middle * scale, middle * self.focus / (GLASS[2] - TABLE)
        share = ((blue.T - foot) @ (rim - foot) / max((rim - foot) @ (rim - foot), 1e-9)).clip(0, 1)
        # Its edge is as blurred as what was averaged is wide.
        inside = WIDE / 2 * scale - 3
        full = (numpy.hypot(*(blue.T - rim).T) < inside).sum() / (math.pi * inside**2)
        beside = (numpy.hypot(*(blue.T - foot - share[:, None] * (rim - foot)).T) > WIDE / 2 * scale + 3).mean()
        if full < 0.97 or beside > 0.02:
            raise SystemExit(f"something blue is there and no cup that stands: {full:.0%} of a rim, and {beside:.0%} of it beside the cup")
        print(f"sees the cup at {GLASS[0] + middle[0]:.1f} {GLASS[1] + middle[1]:.1f} mm", flush=True)
        return float(GLASS[0] + middle[0]), float(GLASS[1] + middle[1]), TABLE

    def holds(self):
        # Fingers that hold nothing close.
        return int(self.order("grip", "where", b"at ").split("at ")[-1]) > 20


if __name__ == "__main__":
    with Live(pathlib.Path(__file__).parent) as live:
        begins(live, *([float(x) for x in sys.argv[1:3]] or [240, -2]))
        Seeing(live).brings(SHELF)
        print(f"and has let it go on the shelf after {live.seconds:.1f} s. It cannot see the shelf")
