"""examples/fetch/looks.py against what the simulation knows: fetch.py ADDRESS DIRECTORY"""

import math
import sys

sys.path.insert(0, sys.argv[2])
from brain import SHELF, begins
from looks import Seeing
from nihilo_gym import Live


def refuses(live, hand):
    live.step(0.6)
    try:
        return f"it says {hand.cup()}"
    except SystemExit as e:
        return str(e)


with Live(address=sys.argv[1]) as live:
    begins(live, 240, -2)
    hand = Seeing(live)
    # Where it sees the cup, wherever that stands on the table.
    for x, y in ((240, -2), (228, 60), (300, 75), (262, -75), (300, -40)):
        live.touch(place={"cup": {"at": [x / 1000, y / 1000, 0.134]}})
        live.step(0.6)
        seen = hand.cup()
        assert math.dist(seen[:2], (x, y)) < 1, (seen, x, y)
    # It lies on its side, or is not there: then it stops and says so.
    lies = {"at": [0.24, 0, 0.154], "turn": [math.sqrt(0.5), 0, math.sqrt(0.5), 0]}
    for place, says in (({"cup": lies}, "no cup that stands"), ({"cup": {"at": [-0.3, 0.3, 0.001]}}, "no blue cup")):
        live.touch(place=place)
        said = refuses(live, hand)
        assert says in said, said

    # A picture of a moment when the arm was still on its way is not looked at.
    assert all(c["late"] == 0.06 for c in live.about["cameras"].values())
    asked = live.seconds
    begins(live, 234, 50)
    hand.brings(SHELF)
    assert live.pictures["eye"].seconds > asked
    now = live.step(0.5)
    cup = now["things"]["cup"]
    beside = math.dist([1000 * v for v in cup["at"]], SHELF)
    print(f"{beside:.1f} mm beside its place after {live.seconds:.1f} s")
    assert beside < 10 and abs(cup["turn"][1]) + abs(cup["turn"][2]) < 0.01 and now["touching"], now
