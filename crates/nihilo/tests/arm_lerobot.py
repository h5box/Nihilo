"""LeRobot (https://github.com/huggingface/lerobot, Apache-2.0) as it comes from its own package moves
the arm on the simulated board `examples/arm-driver`, through its USB port.

    arm_lerobot.py <nihilo> <directory of the device>
"""
import math
import re
import subprocess
import sys
import threading
import time

from lerobot.motors import Motor, MotorNormMode, SerialMotorsBus

NAMES = [f"m{i}" for i in range(1, 7)]
WAY = [500, 800, -700, -400, 500, 500]


def main(nihilo, device):
    pipe = subprocess.PIPE
    live = subprocess.Popen([nihilo, "-C", device, "sim", "lerobot", "--live"], stdout=pipe, stderr=subprocess.STDOUT, text=True)
    watchdog = threading.Timer(120, live.kill)
    watchdog.start()
    try:
        said = []
        while not (port := re.search(r"/dev/pts/\d+", said[-1] if said else "")):
            said.append(live.stdout.readline())
            assert said[-1], "".join(said)
        time.sleep(1.5)  # the computer finds the port, the board looks at its supply
        moves(port[0])
    finally:
        live.terminate()
        live.communicate()
        watchdog.cancel()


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


if __name__ == "__main__":
    main(*sys.argv[1:])
