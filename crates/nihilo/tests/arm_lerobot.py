"""LeRobot (https://github.com/huggingface/lerobot, Apache-2.0) as it comes from its own package moves
the arm on the simulated board `examples/arm-driver`, through its USB port.

    arm_lerobot.py goals <nihilo> <directory of the device>      its driver, as fast as it goes
    arm_lerobot.py readme <nihilo> <directory of the device>     the steps of README.md there
"""
import ast
import json
import math
import os
import pathlib
import re
import subprocess
import sys
import threading
import time
from contextlib import contextmanager

from lerobot.motors import Motor, MotorNormMode, SerialMotorsBus

NAMES = [f"m{i}" for i in range(1, 7)]
WAY = [500, 800, -700, -400, 500, 500]


@contextmanager
def live(nihilo, device, scenario):
    """The port of the board."""
    pipe = subprocess.PIPE
    sim = subprocess.Popen([nihilo, "-C", device, "sim", scenario, "--live"], stdout=pipe, stderr=subprocess.STDOUT, text=True)
    watchdog = threading.Timer(200, sim.kill)
    watchdog.start()
    try:
        said = []
        while not (port := re.search(r"/dev/pts/\d+", said[-1] if said else "")):
            said.append(sim.stdout.readline())
            assert said[-1], "".join(said)
        yield port[0]
    finally:
        sim.terminate()
        sim.communicate()
        watchdog.cancel()


def goals(nihilo, device):
    with live(nihilo, device, "lerobot") as port:
        time.sleep(1.5)  # the computer finds the port, the board looks at its supply
        moves(port)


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
WAVE = {"shoulder_pan": 40, "shoulder_lift": 20, "elbow_flex": -25, "wrist_flex": -30, "wrist_roll": 45, "gripper": 20}


def calibrates(port, environment, begun):
    pipe = subprocess.PIPE
    command = [pathlib.Path(sys.executable).with_name("lerobot-calibrate"), "--robot.type=so101_follower"]
    command += [f"--robot.port={port}", "--robot.id=simulated"]
    tool = subprocess.Popen(command, stdin=pipe, stdout=pipe, stderr=subprocess.STDOUT, env=environment)
    said, answered = "", 0
    while more := os.read(tool.stdout.fileno(), 65536):
        said += more.decode()
        middle = "press ENTER...." in said and time.monotonic() > begun + 5
        ends = "Press ENTER to stop" in said and time.monotonic() > begun + 70
        if answered < (2 if ends else 1 if middle else 0):
            # In time: the hand holds the arm for 40 s of the simulation, which is not faster than the clock.
            assert answered == 1 or time.monotonic() < begun + 38, "LeRobot took too long to start"
            tool.stdin.write(b"\n")
            tool.stdin.flush()
            answered += 1
    assert tool.wait() == 0 and answered == 2, said[-2000:]


def readme(nihilo, device):
    kept = pathlib.Path(device, "calibration")
    environment = {**os.environ, "HF_LEROBOT_CALIBRATION": str(kept), "PYTHONUNBUFFERED": "1"}
    with live(nihilo, device, "calibrate") as port:
        calibrates(port, environment, time.monotonic())
    found = json.loads(next(kept.rglob("simulated.json")).read_text())
    for joint, degrees in TRAVEL.items():
        travel = (found[joint]["range_max"] - found[joint]["range_min"]) * 360 / 4096
        print(f"{joint}: {travel:.1f} degrees of {degrees}")
        # The hand stays 1.7 degrees off each stop, friction holds against it, and it swings over by as much.
        assert degrees - 8 < travel < degrees + 1
    with live(nihilo, device, "lerobot") as port:
        time.sleep(1.5)
        wave = [sys.executable, pathlib.Path(device, "computer/wave.py"), port]
        out = subprocess.run(wave, input="\n", text=True, capture_output=True, env=environment, timeout=90)
    print(out.stdout)
    assert out.returncode == 0, out.stderr
    told = {k: ast.literal_eval(v) for k, v in re.findall(r"(at the start|farthest|left at the end): (\{.*\})", out.stdout)}
    for joint, way in WAVE.items():
        assert abs(told["farthest"][f"{joint}.pos"] - way) < 4, joint
        assert abs(told["left at the end"][f"{joint}.pos"]) < 4, joint


if __name__ == "__main__":
    {"goals": goals, "readme": readme}[sys.argv[1]](*sys.argv[2:])
