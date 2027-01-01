"""How often looks.py gets the cup to its place, wherever the cup stands and however bright it is: README.md has the numbers.

    nihilo dev --steps                                                      in this directory, and then, beside it,
    PYTHONPATH=../../python python3 trials.py 200 [first]                   cups within reach, in any light from 20 to 2000 lx
    PYTHONPATH=../../python python3 trials.py 200 [first] anywhere          on the whole table; most are out of reach

Each trial is drawn from its number, so `first` lets several share the work.
"""

import contextlib
import io
import math
import pathlib
import random
import sys

from brain import SHELF, begins
from looks import Seeing
from nihilo_gym import Live


def drawn(number, anywhere):
    """Where the cup stands, all of it on the table, mm, and how bright it is, lx."""
    chance = random.Random(number)
    while True:
        x, y = chance.uniform(262 - 40, 262 + 40), chance.uniform(-80, 80)
        # Between these brain.py finds the fingers high enough and not too high.
        if anywhere or 237 < math.hypot(x, y) < 242:
            return x, y, 20 * 100 ** chance.random()


def tried(live, number, anywhere):
    x, y, light = drawn(number, anywhere)
    live.restart()
    begins(live, x, y)
    hand = Seeing(live, light=light)
    said = io.StringIO()
    try:
        with contextlib.redirect_stdout(said):
            hand.brings(SHELF)
        end = "says that it has brought the cup"
    except SystemExit as e:
        end = f"stops: {e}"
    cup, other = (live.step(0.5)["things"][name] for name in ("cup", "other"))
    beside = 1000 * math.hypot(cup["at"][0] - SHELF[0] / 1000, cup["at"][1] - SHELF[1] / 1000)
    there = beside < 15 and abs(1000 * cup["at"][2] - SHELF[2]) < 2
    moved = 1000 * math.hypot(cup["at"][0] - x / 1000, cup["at"][1] - y / 1000)
    struck = math.hypot(other["at"][0] - 0.150, other["at"][1] + 0.190) > 0.002
    word = "brought" if there else "left alone" if moved < 1 else "elsewhere"
    print(f"{number}: {x:.1f} {y:.1f} mm, {light:.0f} lx: {word}{', the other one struck' if struck else ''}, {beside:.1f} mm beside its place. It {end}", flush=True)
    return word


if __name__ == "__main__":
    many, first = int(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 0
    with Live(pathlib.Path(__file__).parent) as live:
        words = [tried(live, n, "anywhere" in sys.argv) for n in range(first, first + many)]
    print({word: words.count(word) for word in sorted(set(words))})
