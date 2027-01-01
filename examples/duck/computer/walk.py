#!/usr/bin/env python3
"""The duck walks in Nihilo alone: servos, bus, bodies and floor are simulated, and on the other end of the serial cable runs the
program that the computer of the duck runs, plan/duck/walk/program.py.

    walk.py [PROJECT] [--ahead 0.1] [--turn 0] [--seconds 8] [--truth] [--worst] [--set NAME=VALUE ..] [--at MS:NAME=VALUE ..]
            [--off [SECONDS]] [--plain PORT] [--way way.csv] [--nihilo PROGRAM] [--wire [ADDRESS]]

PROJECT: examples/duck if omitted. It is held until the board has measured its sensor, which takes three seconds of rest, and every servo
has been told how to move. A second later the network begins, another one later it is asked to go. The sensor of the main board feels what
the trunk does at its place, and the program knows how the duck stands and turns only from what the board tells the computer; with `--truth`
it knows the truth. `--worst`: the sensor has the largest errors that its maker allows. `--set`: from the beginning, `--at`: MS after that.
`--way`: a table for `nihilo motion --play`.
`--off`: when it has walked it stands for a second, lies down in SECONDS, three if omitted, and somebody presses the button, which frees all joints;
0 seconds: he presses while it stands.
`--plain PORT`: a machine without the board, its servos on the serial cable PORT; the program knows the truth.
`--wire`: the duck runs already, in `nihilo dev` or `nihilo dev --steps`, where others look at it, too; ADDRESS if it is not the one that this has written into
PROJECT. It begins anew for that, at 0 s, for everybody. By steps it walks as without it. By the clock nobody waits for this program, and what it does comes when it comes; `pace` says how much
slower than the clock the simulation went. Needs websockets.
Needs numpy and gymnasium.
"""
import argparse, json, math, re, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path[:0] = [str(ROOT / "plan/duck/walk"), str(ROOT / "python")]
import numpy as np  # noqa: E402
from nihilo_gym import Simulation  # noqa: E402
from program import NAMES, Network, Program  # noqa: E402

LOOK = 5  # ms between two looks at the trunk, from which its rate of turn is reckoned
FEELS = 2  # ms between two moments at which the sensor is told; its board asks every 4 ms
SENSOR = np.array([36.6, -10.5, -19]) * 1e-3  # m, where `place imu` of the board has it in the axes of the trunk
AXES = np.array([[0, -1, 0], [0, 0, -1], [1, 0, 0]])  # its x looks to the right of the duck, its y down, its z ahead
ON = {"board/charger.connected": 0, "board/zero.program": 0, "board/senses.pace": 100, "board/senses.tell": 1}
PRESSES = [(50, "board/button.pressed", 1), (150, "board/button.pressed", 0)]  # ms: somebody switches it on
HEARD = re.compile(rb"up=(-?\d+),(-?\d+),(-?\d+) turn=(-?[\d.]+),(-?[\d.]+),(-?[\d.]+) battery=([\d.]+) state=(\d+) n=\d+\r\n")
PICTURE = 20  # ms between two lines of the table
FALLEN = 60  # degrees
READY = 8000  # ms in which the board has to say that it has measured its sensor
MEASURED, BAD = b"the sensor is measured\r\n", b"THE SENSOR IS BAD\r\n"


def matrix(w, x, y, z):
    return np.array([
        [1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y)],
        [2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x)],
        [2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y)],
    ])  # fmt: skip


def axis(by):
    """The way of a small turn, rad about x, y and z."""
    return np.array([by[2, 1] - by[1, 2], by[0, 2] - by[2, 0], by[1, 0] - by[0, 1]]) / 2


class Duck:
    def __init__(self, simulation, port, stimuli, later, board, truth):
        self.simulation, self.port, self.heard, self.waiting = simulation, port, bytearray(), bytearray()
        self.later, self.board, self.truth = sorted(later), board, truth
        self.said, self.told, self.volts, self.off, self.lowest, self.log = b"", None, None, 0.0, math.inf, []
        self.rows, self.before, self.turn, self.round = [], np.eye(3), np.eye(3), 0.0
        self.places, self.felt = [], np.eye(3)
        self.measured = self.bad = False
        self.now = simulation.step(1e-3, set=stimuli)
        self.ms, self.begun, self.sensed = 1, self.now["seconds"] - 1e-3, 0
        self.place_at, self.turn_at = [], self.begun  # s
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

    def sense(self):
        """What the sensor feels: force against gravity from its last three places, some FEELS ms apart, and its turn between two."""
        if self.place_at and self.now["seconds"] <= self.place_at[-1]:
            return {}
        turn = matrix(*self.now["base"]["turn"])
        self.places = [*self.places[-2:], np.array(self.now["base"]["at"]) + turn @ SENSOR]
        self.place_at = [*self.place_at[-2:], self.now["seconds"]]
        by, self.felt = self.felt.T @ turn, turn
        if len(self.places) < 3:
            return {}
        a, b, c = self.places
        # By steps both are FEELS ms; the clock on the wall does not keep to that.
        first, second = (round(x, 9) for x in np.diff(self.place_at))
        force = AXES @ turn.T @ (((c - b) / second - (b - a) / first) * 2 / (first + second) / 9.81 + [0, 0, 1])
        rate = AXES @ np.degrees(axis(by) / second)
        names = [f"board/imu.{k}_{x}" for k in ("accel", "gyro") for x in "xyz"]
        return dict(zip(names, (round(float(v), 6) for v in (*force.clip(-50, 50), *rate.clip(-5000, 5000)))))

    def hears(self, said):
        """The answers of the board to the computer: which way is up and how fast it turns, in the axes of the duck."""
        self.said += said
        self.measured |= MEASURED in self.said
        self.bad |= BAD in self.said
        lines = list(HEARD.finditer(self.said))
        if lines:
            self.said = self.said[lines[-1].end():]
            v = [float(x) for x in lines[-1].groups()]
            self.told = np.radians(v[3:6]), np.array(v[:3]) / 16384
            self.volts = v[6]
            self.lowest = min(self.lowest, self.volts)

    def go(self, ms):
        while ms > 0:
            n = min(ms, LOOK - self.ms % LOOK, FEELS - self.ms % FEELS)
            sets = self.sense() if self.board and self.ms // FEELS != self.sensed // FEELS else {}
            self.sensed = self.ms
            while self.later and self.later[0][0] <= self.ms:
                at, name, value = self.later.pop(0)
                sets[name] = value
                # By the clock this may come late: a button is held as long as was asked for all the same.
                self.later = sorted((t + self.ms - at if n == name else t, n, v) for t, n, v in self.later)
            self.now = self.simulation.step(n * 1e-3, send={self.port: bytes(self.waiting)} if self.waiting else None, set=sets)
            self.waiting.clear()
            self.heard.extend(self.now["heard"].get(self.port, b""))
            self.hears(self.now["heard"].get("board/senses", b""))
            self.log.extend(self.now["log"])
            # By the clock it may be later than was asked for.
            before, self.ms = self.ms, max(self.ms + n, math.floor((self.now["seconds"] - self.begun) * 1e3 + 1e-3))
            ms -= self.ms - before
            base = self.now["base"]
            if self.ms // LOOK != before // LOOK:
                self.before, self.turn = self.turn, matrix(*base["turn"])
                by = self.before.T @ self.turn
                self.round += math.degrees(math.atan2(by[1, 0], by[0, 0]))
                if self.told:
                    self.off = max(self.off, math.degrees(math.acos(max(-1.0, min(1.0, float(self.told[1] @ self.turn[2]))))))
                self.took, self.turn_at = self.now["seconds"] - self.turn_at, self.now["seconds"]
            if self.ms // PICTURE != before // PICTURE:
                angles = [self.now["joints"][name]["angle"] for name in NAMES]
                self.rows.append([self.ms * 1e-3, *angles, *base["at"], *base["turn"]])

    def watch(self, ms, sleeps):
        """The fastest that a joint turns in this time, deg/s, and the greatest torque in a gear at any of the moments looked at."""
        end, speed, torque = self.ms + ms, (0.0, ""), (0.0, "")
        while self.ms < end:
            for _ in range(next(sleeps)):
                self.go(1)
                joints = self.now["joints"].items()
                speed = max(speed, *((abs(math.degrees(j["speed"])), name) for name, j in joints))
                torque = max(torque, *((abs(j["torque"]), name) for name, j in joints))
        return {"fastest_deg_s": round(speed[0]), "fastest": speed[1], "most_nm": round(torque[0], 2), "most": torque[1]}

    def feel(self):
        if not self.truth:
            return self.told
        return axis(self.before.T @ self.turn) / round(self.took, 9), self.turn[2].copy()

    def lean(self):
        return math.degrees(math.acos(max(-1.0, min(1.0, self.turn[2, 2]))))

    def table(self):
        head = ["time", *(f"{name}.angle" for name in NAMES), *(f"base.{k}" for k in ("x", "y", "z", "qw", "qx", "qy", "qz"))]
        return "\n".join([",".join(head), *(",".join(f"{x:.6f}" for x in row) for row in self.rows)]) + "\n"


def walk(a):
    if a.wire is None:
        simulation = Simulation(a.project, a.nihilo)
    else:
        from nihilo_gym import Live

        simulation = Live(a.project, a.wire or None)
        simulation.restart()
    board = a.plain is None
    pair = lambda s: (s.split("=")[0], float(s.split("=")[1]))  # noqa: E731
    stimuli = {**(ON if board else {}), **({"board/imu.accel_bias": 1, "board/imu.gyro_bias": 1} if a.worst else {}), **dict(map(pair, a.set))}
    later = [(int(s.split(":", 1)[0]), *pair(s.split(":", 1)[1])) for s in a.at] + (PRESSES if board else [])
    duck = Duck(simulation, a.plain or "board/zero", stimuli, later, board, a.truth or not board)
    program = Program(duck, duck.feel, Network(ROOT / "plan/duck/walk/BEST_WALK_ONNX.onnx"), battery=(lambda: duck.volts) if board else None)
    sleeps = program.run()
    while board and not duck.measured:
        if duck.bad or duck.ms > READY:
            sys.exit("the board says that its sensor is broken" if duck.bad else "the board has not measured its sensor within 8 s")
        duck.go(LOOK)
    while not program.asked:
        duck.go(next(sleeps))
    duck.hold(False)
    free, most, begun, missing, duck.off = duck.ms, 0.0, None, program.missing, 0.0
    while duck.lean() < FALLEN and (begun is None or duck.ms - begun < a.seconds * 1000):
        duck.go(next(sleeps))
        most = max(most, duck.lean())
        if program.wish is None and duck.ms - free > 1000:
            program.wish = (0.0, 0.0, 0.0)
        if begun is None and duck.ms - free > 2000:
            begun, at, turn = duck.ms, np.array(duck.now["base"]["at"]), duck.turn
            duck.round = 0.0
            program.wish = (a.ahead, 0.0, a.turn)
    ended, wrong, missed, asked = duck.ms, duck.off, program.missing - missing, program.asked
    fell = duck.lean() >= FALLEN
    way = turn.T @ (np.array(duck.now["base"]["at"]) - at) if begun else np.zeros(3)
    off = {}
    if a.off is not None and not fell:
        program.wish, walked = None, duck.round
        off["stands"] = duck.watch(1000, sleeps)
        if a.off:
            program.lie_down(a.off)
            off["lies_down"] = duck.watch(int(a.off * 1000) + 500, sleeps)
            off["leans_deg"] = round(duck.lean())
        duck.later = [(duck.ms + 10, "board/button.pressed", 1), (duck.ms + 110, "board/button.pressed", 0)]
        off["let_go"] = duck.watch(1500, sleeps)
        off["leans_in_the_end_deg"] = round(duck.lean())
        duck.round = walked
    if a.way:
        Path(a.way).write_text(duck.table())
    print(json.dumps({
        "metres_ahead": round(float(way[0]), 3), "metres_to_the_left": round(float(way[1]), 3),
        "turned_deg": round(duck.round, 1), "fell_after_s": ended * 1e-3 if fell else None,
        "most_tilt_deg": round(most, 1), "servos_that_did_not_say_hello": program.silent,
        "answers_missing": missed, "answers_asked": asked,
        **({"up_told_wrong_by_deg": round(wrong, 1), "battery_lowest_volts": round(duck.lowest, 1)} if board else {}), **({"off": off} if off else {}), **({"pace": round(simulation.pace, 3)} if a.wire is not None and simulation.about["clock"] == "wall" else {}), "log": duck.log[-12:],
    }))  # fmt: skip
    simulation.close()
    return fell


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("project", nargs="?", default=ROOT / "examples/duck")
    p.add_argument("--plain")
    p.add_argument("--truth", action="store_true")
    p.add_argument("--worst", action="store_true")
    p.add_argument("--ahead", type=float, default=0.1)
    p.add_argument("--turn", type=float, default=0.0)
    p.add_argument("--seconds", type=float, default=8.0)
    p.add_argument("--set", nargs="*", action="extend", default=[])
    p.add_argument("--at", nargs="*", action="extend", default=[])
    p.add_argument("--off", type=float, nargs="?", const=3.0)
    p.add_argument("--way")
    p.add_argument("--nihilo", default="nihilo")
    p.add_argument("--wire", nargs="?", const="")
    sys.exit(walk(p.parse_args()))
