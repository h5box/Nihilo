"""Looks where the cup stands and puts it on the shelf: a program outside of the machine, which sees and orders, over the same two
cables as a person would. From where the cup is it works out how to hold the arm; if the fingers close on nothing it looks again.

    PYTHONPATH=python python3 examples/fetch/brain.py [x y, of the cup, mm]        (with `nihilo` on the PATH)
"""

import math
import pathlib
import sys

from nihilo_gym import Simulation

SHELF = (66, -204, 170)  # mm: where the cup is to stand, and how high
REACH, ASIDE = 144, -31.8  # mm: from the elbow ahead to the cup between the fingers, and how far that is beside the plane of the arm
HIGH = 15  # degrees of the shoulder at which it turns: near the base and above all that stands around
GAP = 2  # degrees: so far beside the cup it comes down, for the finger that stands still


def pose(x, y, foot):
    """Degrees of turn and shoulder that bring the fingers around a cup at x, y whose foot is `foot` high. The elbow keeps them level."""
    away = math.hypot(x, y)
    ahead = (math.sqrt(max(away**2 - ASIDE**2, 0)) - REACH) / 100
    shoulder = math.degrees(math.asin(max(-1, min(1, ahead))))
    height = 99.8 + 100 * math.cos(math.radians(shoulder))
    if abs(ahead) > 1 or abs(height - foot) > 8:
        raise SystemExit(f"a cup at {x:.0f} {y:.0f} mm, {foot:.0f} high, is out of reach for level fingers, which are at {height:.0f}")
    return math.degrees(math.atan2(y, x) - math.asin(ASIDE / away)), shoulder


class Hand:
    def __init__(self, simulation):
        self.simulation, self.now = simulation, simulation.step(0.3)

    def order(self, who, line, answer, seconds=4):
        """Says a line to one of the two boards, and waits for a word of its answer."""
        heard, send = b"", {f"{who}/board/term": line.encode() + b"\n"}
        for _ in range(round(seconds / 0.05)):
            self.now, send = self.simulation.step(0.05, send=send), None
            heard += self.now["heard"].get(f"{who}/board/term", b"")
            if answer in heard and heard.endswith(b"\n"):
                return heard.decode(errors="replace").strip()
        raise SystemExit(f"{who} was told `{line}` and said {heard}")

    def go(self, turn, shoulder):
        self.order("arm", f"go {turn:.0f} {shoulder:.0f} {90 - shoulder:.0f}", b"at ")

    def cup(self):
        return [1000 * v for v in self.now["things"]["cup"]["at"]]

    def holds(self):
        pressed = {tuple(t["of"]): t["newtons"] for t in self.now["touching"]}
        return min(pressed.get(("cradle", "cup"), 0), pressed.get(("strip", "cup"), 0)) > 1

    def brings(self, to):
        for _ in range(3):
            turn, shoulder = pose(*self.cup())
            self.order("grip", "go 60", b"at ")
            self.go(turn - GAP, HIGH)
            self.go(turn - GAP, shoulder)
            print(self.order("grip", "grip", b"holds "), flush=True)
            self.go(turn, HIGH)
            if self.holds():
                break
        else:
            raise SystemExit("it does not hold the cup")
        turn, shoulder = pose(*to)
        self.go(turn, HIGH)
        self.go(turn, shoulder)
        self.order("grip", "go 60", b"at ")
        self.go(turn + 2, 0)


def begins(simulation, x, y):
    """The cup somewhere on the table, and the arm folded as somebody has left it."""
    simulation.touch(place={"cup": {"at": [x / 1000, y / 1000, 0.134]}, "arm/elbow": math.radians(90)})


if __name__ == "__main__":
    with Simulation(pathlib.Path(__file__).parent, *sys.argv[3:4]) as simulation:
        begins(simulation, *([float(x) for x in sys.argv[1:3]] or [240, -2]))
        hand = Hand(simulation)
        hand.brings(SHELF)
        x, y, z = hand.cup()
        beside = math.hypot(x - SHELF[0], y - SHELF[1])
        print(f"the cup stands at {x:.1f} {y:.1f} {z:.1f} mm, {beside:.1f} beside its place, after {simulation.seconds:.1f} s")
        if beside > 15 or abs(z - SHELF[2]) > 2:
            raise SystemExit("that is not on its place")
