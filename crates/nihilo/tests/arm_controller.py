"""One controller on three arms: what a servo, and what the electronics around it, make of a loop that was tuned in MuJoCo.

    arm_controller.py <nihilo> <project> <so101.xml> < {"servo": numbers of the package, "runs": [[style, gain, arm] ..]}

The loop runs at 50 Hz. It reads six angles in whole steps of the encoder, works out where the fingers are, and tells the
joints where to go so that the fingers come nearer to a goal. `style` says what it adds its step to: `seen`, the angles that
it has just read, or `told`, where it sent the joints last. Eight goals, 1.2 s for each.

Arms: `menagerie`, MuJoCo with the actuators of its own model; `servos`, MuJoCo with the servo written down
once more below after BAM (https://github.com/Rhoban/bam, model M6), a supply that never gives way and a bus that takes no time; `whole`, the board, its firmware, USB, bus, servos
and supply in `nihilo step`, or `whole <volts>`; anything else is the name of a file with a model, such as `nihilo fit` writes.
"""
import json
import math
import struct
import sys
import time

import mujoco
import numpy as np
from nihilo_gym import Simulation

JOINTS = ["shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper"]
STEP = 2 * np.pi / 4096  # of the encoder
FINE = 10  # steps of MuJoCo in one of the servo
TICK = 0.02  # s
LOOK = 0.005  # s between two looks at where the arm is in truth
LAST = 0.4  # s before the next goal, in which an arm that is calm only creeps
FOLDED = np.radians([0, -100, 96.8, 50, 0, 0])  # as in hw/main.nhl
MIDDLE = np.array([0, -0.6, 0.6, 0.3, 0, 0.6])
SPAN = np.array([0.7, 0.5, 0.5, 0.5, 0, 0])
GAIN_P = 16  # what LeRobot writes into the servos


class Hand:
    """Where the fingers are, and how each joint moves them, from the angles alone."""

    def __init__(self, xml):
        self.model = mujoco.MjModel.from_xml_path(xml)
        self.data = mujoco.MjData(self.model)
        self.site = self.model.site("gripperframe").id

    def look(self, angles):
        self.data.qpos[:] = angles
        mujoco.mj_kinematics(self.model, self.data)
        mujoco.mj_comPos(self.model, self.data)
        way = np.zeros((3, self.model.nv))
        mujoco.mj_jacSite(self.model, self.data, way, None, self.site)
        return self.data.site_xpos[self.site].copy(), way


class Simulated:
    def __init__(self, xml):
        self.model = mujoco.MjModel.from_xml_path(xml)
        assert [self.model.joint(i).name for i in range(self.model.njnt)] == JOINTS
        self.data = mujoco.MjData(self.model)
        # Links pass through each other in what this is compared with.
        self.model.opt.disableflags |= mujoco.mjtDisableBit.mjDSBL_CONTACT
        self.model.opt.integrator = mujoco.mjtIntegrator.mjINT_IMPLICITFAST
        self.model.opt.timestep = 5e-4
        self.data.qpos[:] = FOLDED
        self.path = []

    def see(self):
        return np.round(self.data.qpos / STEP) * STEP

    def tell(self, goal):
        self.data.ctrl[:] = np.round(goal / STEP) * STEP
        each = round(LOOK / self.model.opt.timestep)
        for i in range(round(TICK / self.model.opt.timestep)):
            mujoco.mj_step(self.model, self.data)
            if (i + 1) % each == 0:
                self.path.append(self.data.qpos.copy())

    def about(self):
        return {}


def goal_moves(goal, inner, speed, most, change):
    """One millisecond of the profile: there in the shortest time, and not faster than `most`."""
    left = goal - inner
    n = np.floor(np.sqrt(0.25 + 2 * np.abs(left) / (change * 1e-3)) - 0.5)
    want = np.minimum((np.abs(left) / (change * 1e-3) / (n + 1) + n / 2) * change, most)
    return speed + np.clip(np.copysign(want, left) - speed, -change, change)


def friction(servo, motor, load, speed):
    """What the gears hold at most between the torques of motor and load, positive in the same direction."""
    m, w = np.abs(motor), np.abs(load)
    dry = servo["friction"] + np.abs(load * servo["by_load"] - motor * servo["by_motor"]) + servo["gear"] * m**1.5
    still = servo["still"] + np.abs(load * servo["still_by_load"] - motor * servo["still_by_motor"])
    squares = np.where(w < m, servo["still_by_load2"] * w**2, servo["still_by_motor2"] * m**2)
    still += np.where(motor * load < 0, squares, 0)
    return dry + still * np.exp(-((np.abs(speed) / servo["slow"]) ** servo["steep"]))


class Servos(Simulated):
    def __init__(self, xml, servo):
        super().__init__(xml)
        self.servo = servo
        self.model.opt.timestep = 1e-3 / FINE
        self.model.opt.disableflags |= mujoco.mjtDisableBit.mjDSBL_ACTUATION
        self.model.dof_armature[:] = servo["inertia"]
        self.model.dof_damping[:] = servo["viscous"] + servo["kt"] ** 2 / servo["ohms"]
        self.inner, self.speed, self.passed = FOLDED.copy(), np.zeros(6), np.zeros(6)

    def tell(self, goal):
        model, data, servo = self.model, self.data, self.servo
        goal = np.round(goal / STEP) * STEP
        for ms in range(round(TICK * 1e3)):
            self.speed = goal_moves(goal, self.inner, self.speed, servo["speed"], 254 * 100 * STEP * 1e-3)
            self.inner += self.speed * 1e-3
            error = (np.floor(self.inner / STEP + 0.5) - np.floor(data.qpos / STEP + 0.5)) * STEP
            drive = servo["kt"] / servo["ohms"] * 11.97 * np.clip(error * GAIN_P * servo["gain"], -0.97, 0.97)
            for _ in range(FINE):
                motor = drive - servo["kt"] ** 2 / servo["ohms"] * data.qvel
                model.dof_frictionloss[:] = friction(servo, motor, -self.passed, data.qvel)
                data.qfrc_applied[:] = drive
                before = data.qvel.copy()
                mujoco.mj_step(model, data)
                faster, whole = (data.qvel - before) / model.opt.timestep, np.zeros(6)
                mujoco.mj_mulM(model, data, whole, faster)
                self.passed = whole - servo["inertia"] * faster + data.qfrc_bias
            if (ms + 1) % round(LOOK * 1e3) == 0:
                self.path.append(data.qpos.copy())


def packet(servo, instruction, data):
    body = bytes([servo, len(data) + 2, instruction]) + bytes(data)
    return b"\xff\xff" + body + bytes([~sum(body) & 255])


class Whole:
    """The arm on its USB port, in packets of the servos."""

    def __init__(self, program, project, volts):
        self.began = time.time()
        self.sim = Simulation(project, program)
        self.buffer, self.text, self.path = b"", "", []
        self.angles, self.new, self.garbled, self.lost, self.waits = FOLDED.copy(), set(), 0, 0, []
        self.lowest = math.inf
        self.sim.step(0.8, set={"supply.volts": volts, "pc.program": 0, "arm.report": LOOK * 1e3})
        for servo in range(1, 7):
            # As LeRobot sets them up: unlocked, gain, the acceleration that is allowed, locked.
            for register, value in ((55, 0), (21, GAIN_P), (85, 254), (41, 254), (55, 1)):
                self.go(0.004, packet(servo, 3, [register, value]))
        self.see()
        self.path = []
        self.go(TICK - self.waits[0])
        self.sim.counts()

    def go(self, seconds, data=b""):
        answer = self.sim.step(seconds, send={"pc": data}, volts=["VSERVO"])
        self.lowest = min(self.lowest, answer["volts"]["VSERVO"])
        *lines, self.text = (self.text + answer["heard"].get("arm", b"").decode()).split("\n")
        self.path += [np.radians([float(x) for x in line.split()[1:]]) for line in lines]
        self.buffer += answer["heard"].get("pc", b"")
        while (at := self.buffer.find(b"\xff\xff")) >= 0 and len(self.buffer) >= at + 4:
            end = at + 4 + self.buffer[at + 3]
            if len(self.buffer) < end:
                break
            said, self.buffer = self.buffer[at + 2 : end], self.buffer[end:]
            if ~sum(said[:-1]) & 255 != said[-1]:
                self.garbled += 1
            elif 1 <= said[0] <= 6 and len(said) == 6:
                self.angles[said[0] - 1] = (struct.unpack("<H", said[3:5])[0] - 2048) * STEP
                self.new.add(said[0])

    def see(self):
        self.new, self.start = set(), self.sim.seconds
        question = packet(254, 0x82, [56, 2, 1, 2, 3, 4, 5, 6])
        for _ in range(15):  # ms of patience
            self.go(0.001, question)
            question = b""
            if len(self.new) == 6:
                break
        self.lost += 6 - len(self.new)
        self.waits.append(self.sim.seconds - self.start)
        return self.angles.copy()

    def tell(self, goal):
        steps = np.round(goal / STEP).astype(int) + 2048
        order = [x for servo, n in enumerate(steps, 1) for x in (servo, n & 255, n >> 8)]
        self.go(self.start + TICK - self.sim.seconds, packet(254, 0x83, [42, 2] + order))

    def about(self):
        counts = self.sim.counts()
        self.sim.close()
        waits = np.array(self.waits) * 1e3
        return {
            "lost": self.lost,
            "garbled": self.garbled,
            "wait_ms": float(np.median(waits)),
            "longest_wait_ms": float(waits.max()),
            "lowest_volts": self.lowest,
            "peak_amps": counts["peak_amps"],
            "amps": counts["amps"],
            "real_seconds": time.time() - self.began,
            "seconds": self.sim.seconds,
        }


def to_and_fro(path):
    """How far the fingers go to and fro: their distance from the straight and even way that fits best, root of the mean square."""
    looks = np.arange(len(path)) - (len(path) - 1) / 2
    path = path - path.mean(axis=0)
    path = path - np.outer(looks, looks @ path / (looks @ looks))
    return float(np.sqrt((path**2).sum(axis=1).mean()))


def play(arm, hand, goals, style, gain):
    for i in range(1, 61):
        arm.see()
        arm.tell(FOLDED + (MIDDLE - FOLDED) * (1 - math.cos(math.pi * i / 60)) / 2)
    for _ in range(25):
        arm.see()
        arm.tell(MIDDLE)
    told, marks = MIDDLE.copy(), []
    low, high = hand.model.jnt_range.T
    for goal in goals:
        marks.append(len(arm.path))
        for _ in range(60):
            seen = arm.see()
            at, way = hand.look(seen)
            way = way[:, :4]  # neither the roll nor the jaw moves that point much
            step = gain * (goal - at)
            step *= min(1, 0.02 / max(np.linalg.norm(step), 1e-9))
            if style == "seen":
                told = np.concatenate([seen[:4], MIDDLE[4:]])
            told[:4] += way.T @ np.linalg.solve(way @ way.T + 1e-4 * np.eye(3), step)
            told = np.clip(told, low, high)
            arm.tell(told)
    marks.append(len(arm.path))
    reached, ends, swings, beyond = [], [], [], 0.0
    for goal, a, b in zip(goals, marks, marks[1:]):
        at = np.array([hand.look(q)[0] for q in arm.path[a:b]])
        far = np.linalg.norm(at - goal, axis=1)
        late = np.nonzero(far > 0.01)[0]
        settled = (late[-1] + 1) * LOOK if len(late) else 0.0
        if settled < (b - a) * LOOK - 0.05:
            reached.append(settled)
        ends.append(far[-20:].mean() * 1e3)
        swings.append(to_and_fro(at[-round(LAST / LOOK) :]) * 1e3)
        ahead = (goal - at[0]) / np.linalg.norm(goal - at[0])
        beyond = max(beyond, float(((at - goal) @ ahead).max()) * 1e3)
    return {
        "reached": len(reached),
        "seconds_to_goal": reached,
        "end_mm": float(np.mean(ends)),
        "swing_mm": float(np.mean(swings)),
        "beyond_mm": beyond,
    }


def main(program, project, xml):
    asked = json.load(sys.stdin)
    hand = Hand(xml)
    random = np.random.default_rng(1)
    goals = [hand.look(MIDDLE + SPAN * random.uniform(-1, 1, 6))[0] for _ in range(8)]
    for style, gain, name in asked["runs"]:
        if name.startswith("whole"):
            arm = Whole(program, project, float((name.split() + ["12"])[1]))
        elif name == "servos":
            arm = Servos(xml, asked["servo"])
        else:
            arm = Simulated(xml if name == "menagerie" else name)
        result = play(arm, hand, goals, style, gain)
        print(json.dumps({"style": style, "gain": gain, "arm": name, **result, **arm.about()}), flush=True)


if __name__ == "__main__":
    main(*sys.argv[1:])
