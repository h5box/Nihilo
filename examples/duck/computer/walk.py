#!/usr/bin/env python3
"""The duck walks in Nihilo alone: servos, bus, bodies and floor are simulated, and on the other end of the serial cable runs the
program that the computer of the duck runs, plan/duck/walk/program.py.

    walk.py PROJECT [--port board/pc] [--ahead 0.1] [--turn 0] [--seconds 8] [--set NAME=VALUE ..] [--way way.csv] [--nihilo PROGRAM]

PROJECT: a machine that is `loose`, whose joints have the names of the program and a servo each, numbered as it numbers them. Its joints
are held until every servo has been told how to move. A second later the network begins, another one later it is asked to go. The program is told
the truth about how the trunk stands and turns, as `on_board.py` does without `--told`. `--way`: a table for `nihilo motion --play`.
Needs numpy and gymnasium.
"""
import argparse, json, math, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path[:0] = [str(ROOT / "plan/duck/walk"), str(ROOT / "python")]
import numpy as np  # noqa: E402
from nihilo_gym import Simulation  # noqa: E402
from program import NAMES, Network, Program  # noqa: E402

LOOK = 5  # ms between two looks at the trunk, from which its rate of turn is reckoned
PICTURE = 20  # ms between two lines of the table
FALLEN = 60  # degrees


def matrix(w, x, y, z):
    return np.array([
        [1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y)],
        [2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x)],
        [2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y)],
    ])  # fmt: skip


class Duck:
    def __init__(self, simulation, port, stimuli):
        self.simulation, self.port, self.heard, self.waiting = simulation, port, bytearray(), bytearray()
        self.rows, self.before, self.turn, self.round = [], np.eye(3), np.eye(3), 0.0
        self.now = simulation.step(1e-3, set=stimuli)
        self.ms = 1
        self.hold(True)
        self.go(LOOK - 1)

    def hold(self, held):
        self.simulation.touch(block={name: held for name in NAMES})

    def write(self, data):
        self.waiting.extend(data)

    def read(self):
        said = bytes(self.heard)
        self.heard.clear()
        return said

    def go(self, ms):
        while ms > 0:
            n = min(ms, LOOK - self.ms % LOOK)
            self.now = self.simulation.step(n * 1e-3, send={self.port: bytes(self.waiting)} if self.waiting else None)
            self.waiting.clear()
            self.heard.extend(self.now["heard"].get(self.port, b""))
            self.ms, ms = self.ms + n, ms - n
            base = self.now["base"]
            if self.ms % LOOK == 0:
                self.before, self.turn = self.turn, matrix(*base["turn"])
                by = self.before.T @ self.turn
                self.round += math.degrees(math.atan2(by[1, 0], by[0, 0]))
            if self.ms % PICTURE == 0:
                angles = [self.now["joints"][name]["angle"] for name in NAMES]
                self.rows.append([self.ms * 1e-3, *angles, *base["at"], *base["turn"]])

    def feel(self):
        by = self.before.T @ self.turn
        turns = np.array([by[2, 1] - by[1, 2], by[0, 2] - by[2, 0], by[1, 0] - by[0, 1]]) / 2 / (LOOK * 1e-3)
        return turns, self.turn[2].copy()

    def lean(self):
        return math.degrees(math.acos(max(-1.0, min(1.0, self.turn[2, 2]))))

    def table(self):
        head = ["time", *(f"{name}.angle" for name in NAMES), *(f"base.{k}" for k in ("x", "y", "z", "qw", "qx", "qy", "qz"))]
        return "\n".join([",".join(head), *(",".join(f"{x:.6f}" for x in row) for row in self.rows)]) + "\n"


def walk(a):
    simulation = Simulation(a.project, a.nihilo)
    duck = Duck(simulation, a.port, {k: float(v) for k, v in (s.split("=") for s in a.set)})
    program = Program(duck, duck.feel, Network(ROOT / "plan/duck/walk/BEST_WALK_ONNX.onnx"))
    sleeps = program.run()
    duck.go(a.ready)
    while not program.asked:
        duck.go(next(sleeps))
    duck.hold(False)
    free, most, begun, missing = duck.ms, 0.0, None, program.missing
    while duck.lean() < FALLEN and (begun is None or duck.ms - begun < a.seconds * 1000):
        duck.go(next(sleeps))
        most = max(most, duck.lean())
        if program.wish is None and duck.ms - free > 1000:
            program.wish = (0.0, 0.0, 0.0)
        if begun is None and duck.ms - free > 2000:
            begun, at, turn = duck.ms, np.array(duck.now["base"]["at"]), duck.turn
            duck.round = 0.0
            program.wish = (a.ahead, 0.0, a.turn)
    if a.way:
        Path(a.way).write_text(duck.table())
    fell = duck.lean() >= FALLEN
    way = turn.T @ (np.array(duck.now["base"]["at"]) - at) if begun else np.zeros(3)
    print(json.dumps({
        "metres_ahead": round(float(way[0]), 3), "metres_to_the_left": round(float(way[1]), 3),
        "turned_deg": round(duck.round, 1), "fell_after_s": duck.ms * 1e-3 if fell else None,
        "most_tilt_deg": round(most, 1), "servos_that_did_not_say_hello": program.silent,
        "answers_missing": program.missing - missing, "answers_asked": program.asked,
    }))  # fmt: skip
    simulation.close()
    return fell


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("project")
    p.add_argument("--port", default="board/pc")
    p.add_argument("--ahead", type=float, default=0.1)
    p.add_argument("--turn", type=float, default=0.0)
    p.add_argument("--seconds", type=float, default=8.0)
    p.add_argument("--ready", type=int, default=0, help="ms until the board lets the program through")
    p.add_argument("--set", nargs="*", action="extend", default=[])
    p.add_argument("--way")
    p.add_argument("--nihilo", default="nihilo")
    sys.exit(walk(p.parse_args()))
