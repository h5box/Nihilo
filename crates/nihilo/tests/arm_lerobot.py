"""LeRobot (https://github.com/huggingface/lerobot, Apache-2.0) as it comes from its own package moves
the arm on the simulated board `examples/arm-driver`, through its USB port.

    arm_lerobot.py goals <nihilo> <directory of the device>      its driver, as fast as it goes
    arm_lerobot.py readme <nihilo> <directory of the device>     the steps of README.md there
"""
import ast
import collections
import json
import math
import os
import pathlib
import re
import select
import subprocess
import sys
import threading
import time
from contextlib import contextmanager

from lerobot.motors import Motor, MotorNormMode, SerialMotorsBus

NAMES = [f"m{i}" for i in range(1, 7)]
WAY = [500, 800, -700, -400, 500, 500]
# LeRobot waits 50 ms for an answer, by the clock on the wall, for which a simulation on a busy computer is late now and
# then. An answer that is lost never comes and is missed here, too. The scenarios of the board ask within 20 ms of its
# own time.
PATIENCE = 10000  # ms
SerialMotorsBus.default_timeout = PATIENCE


def patient(script, *arguments):
    """A program of LeRobot, untouched but for that."""
    run = "import runpy, sys; from lerobot.motors import SerialMotorsBus as b; b.default_timeout = int(sys.argv[1]); "
    run += "sys.argv = sys.argv[2:]; runpy.run_path(sys.argv[0], run_name='__main__')"
    return [sys.executable, "-c", run, str(PATIENCE), str(script), *arguments]


class Board:
    """The simulated board: its port, and the time that has passed for it. It falls behind the clock on a slow computer."""

    def __init__(self, port, sim):
        self.port, self.process, self.begun, self.behind = port, sim, time.monotonic(), 0
        self.pace = "a pace that it has not told yet"
        self.last = collections.deque(maxlen=20)
        threading.Thread(target=self.listen, args=(sim.stdout,), daemon=True).start()

    def listen(self, lines):
        for line in lines:
            self.last.append(line)
            if pace := re.search(r"runs at ([\d.]+) times the pace", line):
                self.pace = f"{pace[1]} times the pace of the clock"
                self.behind += 5 * (1 - float(pace[1]))  # it says so every 5 s

    def seconds(self):
        return time.monotonic() - self.begun - self.behind

    def ready(self):
        """All servos have their supply and answer."""
        bus = SerialMotorsBus(self.port, {n: Motor(i + 1, "sts3215", MotorNormMode.DEGREES) for i, n in enumerate(NAMES)})
        bus.default_timeout = 200  # who has no supply yet never answers
        bus.connect(handshake=False)
        until = time.monotonic() + 30
        while any(bus.ping(n) is None for n in NAMES):
            assert time.monotonic() < until, "the servos do not answer"
        bus.disconnect(disable_torque=False)


@contextmanager
def live(nihilo, device, scenario):
    pipe = subprocess.PIPE
    sim = subprocess.Popen([nihilo, "-C", device, "sim", scenario, "--live"], stdout=pipe, stderr=subprocess.STDOUT, text=True)
    watchdog = threading.Timer(300, sim.kill)
    watchdog.start()
    try:
        said = []
        while not (port := re.search(r"/dev/pts/\d+", said[-1] if said else "")):
            said.append(sim.stdout.readline())
            assert said[-1], "".join(said)
        board = Board(port[0], sim)
        try:
            board.ready()
            yield board
        except Exception as e:
            # LeRobot waits by the clock: a slow computer looks like a silent servo.
            state = "still runs" if sim.poll() is None else f"ended with {sim.returncode}"
            said = "".join(board.last)
            raise RuntimeError(f"the simulation ran at {board.pace}, {state} and said last:\n{said}") from e
    finally:
        sim.terminate()
        sim.wait()
        watchdog.cancel()


def goals(nihilo, device):
    with live(nihilo, device, "lerobot") as board:
        moves(board.port)


def moves(port):
    bus = SerialMotorsBus(port, {n: Motor(i + 1, "sts3215", MotorNormMode.DEGREES) for i, n in enumerate(NAMES)})
    bus.connect()
    start = bus.sync_read("Present_Position", normalize=False)
    bus.sync_write("Goal_Position", start, normalize=False)
    bus.enable_torque()
    rounds, clock = 0, time.perf_counter()
    while (t := time.perf_counter() - clock) < 4:
        goals = {n: start[n] + int(w * (1 - math.cos(math.pi * t / 4)) / 2) for n, w in zip(NAMES, WAY)}
        bus.sync_write("Goal_Position", goals, normalize=False)
        bus.sync_read("Present_Position", normalize=False)
        rounds += 1
        time.sleep(0.01)
    time.sleep(1.5)
    end = bus.sync_read("Present_Position", normalize=False)
    off = {n: end[n] - start[n] - w for n, w in zip(NAMES, WAY)}
    print(f"{rounds} rounds in 4 s; steps from the last goal: {off}")
    # Three degrees: the servos have no integral part, the arm has a weight.
    assert rounds > 50 and all(abs(x) < 34 for x in off.values())
    bus.disconnect()


# Travel of the joints in degrees, from the model of the arm.
TRAVEL = {"shoulder_pan": 220, "shoulder_lift": 200, "elbow_flex": 193.7, "wrist_flex": 190, "gripper": 110}
HELD = 20  # s that the hand holds the arm in the middle: half of what the example gives a person
WAVE = {"shoulder_pan": 40, "shoulder_lift": 20, "elbow_flex": -25, "wrist_flex": -30, "wrist_roll": 45, "gripper": 20}


def calibrates(board, environment):
    pipe = subprocess.PIPE
    tool = pathlib.Path(sys.executable).with_name("lerobot-calibrate")
    command = patient(tool, "--robot.type=so101_follower", f"--robot.port={board.port}", "--robot.id=simulated")
    tool = subprocess.Popen(command, stdin=pipe, stdout=pipe, stderr=subprocess.STDOUT, env=environment)
    try:
        said, answered = "", 0
        while True:
            # LeRobot asks once and then waits; the moment for the answer comes later.
            if select.select([tool.stdout], [], [], 0.2)[0]:
                more = os.read(tool.stdout.fileno(), 65536)
                if not more:
                    break
                said += more.decode()
            assert board.process.poll() is None, "the board is gone: " + said
            middle = "press ENTER...." in said and board.seconds() > 5
            ends = "Press ENTER to stop" in said and board.seconds() > HELD + 30
            if answered < (2 if ends else 1 if middle else 0):
                assert answered == 1 or board.seconds() < HELD - 2, "LeRobot took too long to start"
                tool.stdin.write(b"\n")
                tool.stdin.flush()
                answered += 1
        assert tool.wait() == 0 and answered == 2, said
    finally:
        tool.kill()


def readme(nihilo, device):
    kept = pathlib.Path(device, "calibration")
    environment = {**os.environ, "HF_LEROBOT_CALIBRATION": str(kept), "PYTHONUNBUFFERED": "1"}
    source = pathlib.Path(device, "hw/main.nhl")
    text = source.read_text()
    assert text.count("set arm.hand 40") == 1
    source.write_text(text.replace("set arm.hand 40", f"set arm.hand {HELD}"))
    with live(nihilo, device, "calibrate") as board:
        calibrates(board, environment)
    found = json.loads(next(kept.rglob("simulated.json")).read_text())
    for joint, degrees in TRAVEL.items():
        travel = (found[joint]["range_max"] - found[joint]["range_min"]) * 360 / 4096
        print(f"{joint}: {travel:.1f} degrees of {degrees}")
        # The hand stays 1.7 degrees off each stop, friction holds against it, and it swings over by as much.
        assert degrees - 8 < travel < degrees + 1
    with live(nihilo, device, "lerobot") as board:
        wave = patient(pathlib.Path(device, "computer/wave.py"), board.port)
        out = subprocess.run(wave, input="\n", text=True, capture_output=True, env=environment, timeout=150)
    print(out.stdout)
    assert out.returncode == 0, out.stderr
    told = {k: ast.literal_eval(v) for k, v in re.findall(r"(at the start|farthest|left at the end): (\{.*\})", out.stdout)}
    for joint, way in WAVE.items():
        assert abs(told["farthest"][f"{joint}.pos"] - way) < 4, joint
        assert abs(told["left at the end"][f"{joint}.pos"]) < 4, joint


if __name__ == "__main__":
    {"goals": goals, "readme": readme}[sys.argv[1]](*sys.argv[2:])
