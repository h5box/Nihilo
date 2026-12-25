"""LeRobot (https://github.com/huggingface/lerobot, Apache-2.0) as it comes from its own package:
its SO-101 arm finds, calibrates, reads and moves six simulated servos over a pseudo terminal.

    lerobot_referee.py <program made of bus_server.c>
    lerobot_referee.py <the same with GUARDED> <folder of the programs that come with the board>
"""
import math
import os
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

from lerobot.motors import Motor, MotorNormMode, SerialMotorsBus
from lerobot.robots.so_follower.config_so_follower import SO101FollowerConfig
from lerobot.robots.so_follower.so_follower import SO101Follower

# Degrees of the shafts from the middle of their encoders: in the middle of the joint, and how far
# the joint goes to both sides.
JOINTS = {
    "shoulder_pan": (20, -110, 110),
    "shoulder_lift": (-35, -100, 95),
    "elbow_flex": (170, -95, 97),
    "wrist_flex": (5, -95, 95),
    "wrist_roll": (-60, -150, 150),
    "gripper": (0, -10, 100),
}


class Server:
    def __init__(self, program):
        pipe = subprocess.PIPE
        self.child = subprocess.Popen([program, "120"], stdin=pipe, stdout=pipe, text=True)
        self.port = self.child.stdout.readline().strip()
        self.wait_for_the_supply()

    def wait_for_the_supply(self):
        """A board looks at its supply for 0.2 s before the servos get it."""
        time.sleep(0.5)

    def do(self, *words):
        """Angle in degrees, speed in rad/s, current in A, temperature in C, all after it."""
        self.child.stdin.write(" ".join(map(str, words)) + "\n")
        self.child.stdin.flush()
        return [float(x) for x in self.child.stdout.readline().split()]

    def angles(self):
        return [self.do("state", i + 1)[0] for i in range(len(JOINTS))]


def person(server, keyboard):
    """Does what the program asks for: the joints to the middle, ENTER, each joint from one end to
    the other, ENTER."""
    time.sleep(0.5)
    keyboard.write("\n")
    time.sleep(0.5)
    for i, (middle, low, high) in enumerate(JOINTS.values()):
        for angle in (low, high, 0):
            server.do("turn", i + 1, middle + angle)
            time.sleep(0.15)
    keyboard.write("\n")


def calibrates(server, robot):
    for i, (middle, _, _) in enumerate(JOINTS.values()):
        server.do("turn", i + 1, middle)
    end, start = os.pipe()
    with os.fdopen(end) as sys.stdin, os.fdopen(start, "w", buffering=1) as keyboard:
        helper = threading.Thread(target=person, args=(server, keyboard))
        helper.start()
        robot.connect()
        helper.join()
    assert robot.is_calibrated
    for name, (_, low, high) in JOINTS.items():
        c = robot.calibration[name]
        wanted = (0, 4095) if name == "wrist_roll" else (2047 + low * 4096 / 360, 2047 + high * 4096 / 360)
        assert abs(c.range_min - wanted[0]) <= 2 and abs(c.range_max - wanted[1]) <= 2, (name, c, wanted)


def moves(server, robot):
    """Four seconds of a path, 50 goals a second, as a policy sends them. What LeRobot reads is
    compared with where the shafts are."""
    names = list(JOINTS)[:5]
    begin, before = robot.get_observation(), server.angles()
    size, clock, late, reads = 25, time.perf_counter(), 0, 0
    while (t := time.perf_counter() - clock) < 4:
        way = size * (1 - math.cos(2 * math.pi * t / 4)) / 2
        robot.send_action({f"{n}.pos": begin[f"{n}.pos"] + way * (-1) ** i for i, n in enumerate(names)} | {"gripper.pos": way})
        seen = robot.get_observation()
        reads += 1
        late = max(late, abs(seen["elbow_flex.pos"] - begin["elbow_flex.pos"] - way))
        time.sleep(0.02)
    robot.send_action({f"{n}.pos": begin[f"{n}.pos"] + 20 for n in names} | {"gripper.pos": 50})
    time.sleep(1)
    seen, after = robot.get_observation(), server.angles()
    for i, n in enumerate(names):
        real = after[i] - before[i]
        assert abs(real - 20) < 1.0, (n, real)
        assert abs(seen[f"{n}.pos"] - begin[f"{n}.pos"] - real) < 0.3, (n, seen, real)
    assert abs(seen["gripper.pos"] - 50) < 1.5, seen
    print(f"{reads} goals and observations in 4 s, at most {late:.2f} deg behind the path")
    assert reads > 100 and late < 5


def lets_go(server, robot):
    """LeRobot switches the torque off when it leaves; the arm can be moved by hand, and its
    calibration is still there."""
    port, calibration = robot.config.port, robot.config.calibration_dir
    robot.disconnect()
    server.do("push", 1, 1.0, 0.01)
    a = server.do("state", 1)[0]
    time.sleep(0.3)
    assert server.do("state", 1)[0] > a + 5
    server.do("push", 1, 0, 0)
    again = SO101Follower(SO101FollowerConfig(port=port, id="sim", calibration_dir=calibration))
    again.connect(calibrate=False)
    assert again.is_calibrated
    again.disconnect()


def tool(folder, name, port):
    done = subprocess.run([sys.executable, "-B", folder / name, port], capture_output=True, text=True, timeout=30)
    assert done.returncode == 0, done.stderr
    return done.stdout


def a_dead_bus_is_an_error(server, robot, tools):
    server.do("cut")
    try:
        SO101Follower(robot.config).connect(calibrate=False)
    except RuntimeError as e:
        assert "Missing motor IDs" in str(e), e
    else:
        raise AssertionError("LeRobot found servos without a supply")
    server.do("mend")
    server.wait_for_the_supply()
    if tools:
        # Nothing moves before somebody has let it. What the board says about it, and how a program does it:
        assert "holds the arm: the supply was too low, or gone" in tool(tools, "why.py", server.port)
        assert "the computer lead\nlast stop: the supply was" in tool(tools, "go_on.py", server.port)
        assert "holds the arm" not in tool(tools, "why.py", server.port)


def gives_a_number(server):
    """What a person does with a new servo: LeRobot looks for the only one and numbers it."""
    bus = SerialMotorsBus(server.port, {"new": Motor(9, "sts3215", MotorNormMode.DEGREES)})
    bus.connect(handshake=False)
    bus.setup_motor("new")
    assert bus.ping(9) == 777
    bus.disconnect(disable_torque=False)
    old = SerialMotorsBus(server.port, {"old": Motor(1, "sts3215", MotorNormMode.DEGREES)})
    old.connect(handshake=False)
    assert old.ping(1) is None
    old.disconnect(disable_torque=False)


def main(program, tools=None):
    server = Server(program)
    with tempfile.TemporaryDirectory() as calibration:
        robot = SO101Follower(SO101FollowerConfig(port=server.port, id="sim", calibration_dir=Path(calibration)))
        calibrates(server, robot)
        moves(server, robot)
        lets_go(server, robot)
        a_dead_bus_is_an_error(server, robot, tools and Path(tools))
    gives_a_number(server)
    server.child.stdin.close()
    assert server.child.wait() == 0


if __name__ == "__main__":
    main(*sys.argv[1:])
