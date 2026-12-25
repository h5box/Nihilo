"""Walks: the same gait on the ideal joints of MuJoCo and on servos behind a board, a bus and a battery.

    walk.py ideal|whole [--joints 10] [--volts 12] [--gain 16] [--period 0.5] [--length 0.03] ...
"""
import argparse
import json
import math
import shutil
import struct
import sys
import tempfile
import time
from pathlib import Path

import mujoco
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import device
from nihilo_gym import Simulation
from nihilo_gym.limbs import Limbs
from walker import ANKLE, Gait, names, robot

TICK = 0.02  # s from one order to the next
HALF = 10  # ms, half of that
STEP = 2 * math.pi / 4096  # of the encoder
ROTOR = 0.023423  # kg m2 of a servo at its output: `inertia` in registry/servo/sts3215
BOARD = 200  # its number on the bus: GUARD_ID in examples/arm-driver/fw/guard.h


def packet(servo, instruction, data):
    body = bytes([servo, len(data) + 2, instruction]) + bytes(data)
    return b"\xff\xff" + body + bytes([~sum(body) & 255])


class Ideal:
    def __init__(self, a, gait):
        self.model = mujoco.MjModel.from_xml_string(robot(a.joints, load=a.load, sole=a.sole))
        self.data = mujoco.MjData(self.model)
        self.data.qpos[7:] = self.data.ctrl[:] = gait.angles(0)

    def down(self, height):
        self.data.qpos[2] = height

    def order(self, angles, each):
        self.data.ctrl[:] = np.round(angles / STEP) * STEP
        for i in range(round(TICK / self.model.opt.timestep)):
            mujoco.mj_step(self.model, self.data)
            each(self.data)

    def about(self):
        return {}


class Whole:
    def __init__(self, a, gait):
        self.where = Path(tempfile.mkdtemp()) / "walker"
        start = gait.angles(0)
        device.write(self.where, np.degrees(start))
        if a.keep:
            print(self.where, file=sys.stderr)
        self.keep = a.keep
        # Servos and gears have their inertia in Nihilo; MuJoCo has to know it too, to say what the bodies do.
        text = robot(a.joints, actuators=False, load=a.load, sole=a.sole).replace("<joint />", f'<joint armature="{ROTOR}"/>')
        self.simulation = Simulation(self.where, a.nihilo)
        self.limbs = Limbs(self.simulation, mujoco.MjModel.from_xml_string(text), names(a.joints))
        self.model, self.data, self.n = self.limbs.model, self.limbs.data, a.joints
        self.heard, self.log, self.lowest, self.asked, self.answered = b"", [], math.inf, 0, 0
        self.go(800, set={"supply.volts": a.volts, "pc.program": 0})
        for servo in range(1, self.n + 1):
            for register, value in ((55, 0), (21, a.gain), (85, 254), (41, 254), (55, 1)):
                self.go(4, packet(servo, 3, [register, value]))
        for _ in range(50):
            self.order(start, None)
        self.simulation.counts()

    def go(self, milliseconds, data=b"", each=None, **more):
        answer = self.limbs.step(milliseconds, send={"pc": data}, volts=["VSERVO"], each=each and (lambda l: each(l.data)), **more)
        self.lowest = min(self.lowest, answer["volts"]["VSERVO"])
        self.heard += answer["heard"].get("pc", b"")
        self.log += answer["log"]

    def down(self, height):
        self.data.qpos[2] = height
        self.limbs.fixed = False
        self.began, self.lowest, self.asked, self.answered = time.time(), math.inf, 0, 0

    def order(self, angles, each):
        steps = np.round(angles / STEP).astype(int) + 2048
        data = [x for servo, n in enumerate(steps, 1) for x in (servo, int(n) & 255, int(n) >> 8)]
        self.go(HALF, packet(254, 0x83, [42, 2] + data), each)
        # Whoever learns or watches wants to know where the joints are.
        self.heard = b""
        self.go(HALF, packet(254, 0x82, [56, 2, *range(1, self.n + 1)]), each)
        self.asked += self.n
        self.answered += sum(self.found(i, 2) is not None for i in range(1, self.n + 1))

    def found(self, servo, n):
        """`n` bytes that this servo has answered."""
        at = self.heard.find(bytes([255, 255, servo, n + 2]))
        said = self.heard[at : at + 6 + n]
        good = at >= 0 and len(said) == 6 + n and ~sum(said[2:-1]) & 255 == said[-1]
        return list(said[5:-1]) if good else None

    def ask(self, servo, register, n=1):
        self.heard = b""
        self.go(6, packet(servo, 2, [register, n]))
        return self.found(servo, n)

    def about(self):
        took = time.time() - self.began
        counts = self.simulation.counts()
        warm = [self.ask(i, 63) for i in range(1, self.n + 1)]
        # What the guard on the board thinks: state, why, which servo, and the last time.
        board = self.ask(BOARD, 16, 5)
        self.simulation.close()
        if not self.keep:
            shutil.rmtree(self.where.parent)
        return {
            "amps": counts["amps"],
            "peak_amps": counts["peak_amps"],
            "lowest_volts": self.lowest,
            "unanswered": self.asked - self.answered,
            "asked": self.asked,
            "warm": [w and w[0] for w in warm],
            "board": board,
            "log": self.log,
            "took": took,
        }


def balance(data, joints, gain, damping):
    """What a gyroscope and an accelerometer in the body add: the ankles turn the body back to upright, looked at once in a tick."""
    w, x, y, z = data.qpos[3:7]
    roll, pitch = math.atan2(2 * (w * x + y * z), 1 - 2 * (x * x + y * y)), math.asin(2 * (w * y - z * x))
    add = {"ankle_roll": gain * roll + damping * data.qvel[3], "ankle_pitch": gain * pitch + damping * data.qvel[4]}
    return np.array([add.get(name.split("_", 1)[-1], 0.0) for name in names(joints)])


def late(goals, angles):
    """By how many ms each joint is behind its order, where shifting fits best, and what is then left, degrees."""
    left = np.array([np.sqrt(((goals[150 - ms : len(goals) - ms] - angles[150:]) ** 2).mean(0)) for ms in range(150)])
    return left.argmin(0).tolist(), np.degrees(left.min(0)).round(2).tolist()


def walk(a):
    gait = Gait(a.joints, a.length, a.period, lift=a.lift)
    arm = (Ideal if a.which == "ideal" else Whole)(a, gait)
    arm.down(gait.height + ANKLE + 0.001)
    path, goals, seen = [], [], []

    def each(data):
        path.append(data.qpos.copy())
        goals.append(angles)

    fell = None
    ticks = round(a.seconds / TICK)
    for k in range(ticks):
        angles = gait.angles(k * TICK) + balance(arm.data, a.joints, a.balance, a.damping)
        arm.order(angles, each)
        if fell is None and path[-1][2] < 0.6 * (gait.height + ANKLE):
            fell = k * TICK
            break
    path, goals = np.array(path), np.array(goals)
    walked = path[:, 0][-1] - path[0, 0]
    steps = (len(path) * 1e-3 - gait.hold) / gait.period
    moving = slice(int(gait.hold * 1000), None)
    behind = goals[moving] - path[moving, 7:]
    quat = path[:, 3:7]
    tilt = np.degrees(np.arccos(np.clip(1 - 2 * (quat[:, 1] ** 2 + quat[:, 2] ** 2), -1, 1)))
    when, rest = late(goals[moving], path[moving, 7:]) if len(path) > gait.hold * 1000 + 400 else (None, None)
    return {
        "which": a.which, "fell": fell, "seconds": len(path) * 1e-3, "metres": walked, "wanted": gait.length * (steps - 1),
        "sideways": path[-1, 1], "most_tilt_deg": tilt.max(),
        "behind_deg": dict(zip(names(a.joints), np.degrees(np.sqrt((behind**2).mean(0))).round(2).tolist())),
        "late_ms": when, "left_deg": rest,
        **arm.about(),
    }  # fmt: skip


def arguments(text=None):
    p = argparse.ArgumentParser()
    p.add_argument("which", choices=["ideal", "whole"])
    p.add_argument("--nihilo", default="nihilo")
    p.add_argument("--keep", action="store_true")
    for name, value in dict(joints=10, load=0.0, sole=0.03, balance=0.0, damping=0.0, volts=12.0, gain=16, period=0.4, length=0.03, lift=0.015, seconds=8.0).items():
        p.add_argument("--" + name, type=type(value), default=value)
    return p.parse_args(text)


if __name__ == "__main__":
    print(json.dumps(walk(arguments())))
