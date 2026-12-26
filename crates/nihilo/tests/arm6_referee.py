"""examples/arm6 in MuJoCo, for what was simulated of it here.

    arm6_referee.py <arm6.xml of `nihilo motion`> <registry/firmware> <motion.csv> < {"volts": of the servos, "gear": of
        their package, "orders": [[s, [deg ..] or null for `rest`] ..], "loose": [s, [joint ..]] or null}

The bodies are MuJoCo's. No board, no firmware and no bus is in it: a brushless joint is the law that it is told to follow,
120 Nm/rad and 3 Nm s/rad about the way of the hub and ahead of them what the arm weighs, with the friction that the package of the motor says and the efficiency of its gear;
let go it is a motor whose wires are joined, once the relays have fallen. A
servo of the wrist with its friction is that of BAM (https://github.com/Rhoban/bam, Apache-2.0), from their package. The way itself is computed by
`firmware/motion`, as in the hub: it is what both are asked to do.
"""
import csv
import ctypes
import json
import subprocess
import sys
import tempfile
from pathlib import Path

import mujoco
import numpy as np
from bam.model import load_model
from bam.mujoco import MujocoController

STEP = 1e-4  # s
NAMES = ["turn", "shoulder", "elbow", "nod", "aside", "roll"]
DRIVES, WRIST = slice(0, 3), slice(3, 6)
# `ARM` and SERVO_LIMIT of examples/arm6/hub/fw/hub.c.
LIMITS = [(2, 8, 100)] * 3 + [(1.2, 6, 100)] * 3
KP, KD, MOST = 120.0, 3.0, 8.0  # Nm/rad, Nm s/rad, Nm
SERVO_SHARE, SERVO_SECONDS, SERVO_STEP = 0.33, 0.01, 2 * np.pi / 4096
# Dry friction and what turns with the speed, of the mj5208 behind 15:1: Nm and Nm s/rad at the joint.
FRICTION, DAMPING = 0.193, 0.0053
# Its magnets pull at its teeth: Nm at the shaft and waves per turn, as its package says. A joint that creeps at the edge of its friction feels it.
COGGING, COGS = 0.005, 84
# What the source says of the cycloid gears. Teeth that lose a share of the torque by rubbing lose more of it backwards.
FORWARDS = 0.78
BACKWARDS = 2 - 1 / FORWARDS
# The mj5208: ohms of a phase, Nm per ampere, and the turns of its gear. The relays of its board: ohms of a contact, the most that their
# sheet allows, one each before two of the three wires; seconds until they have fallen, 10 ms of the sheet and one for the current in their coils.
PHASE, KT, TURNS, CONTACT, FALLS = 0.047, 0.0273, 15, 0.1, 0.011
# What a current makes of such a contact: its spots get soft and grow until no more than this voltage
# is left across them (R. Holm, Electric Contacts, 1967: 0.09 V for silver), and they stay so large. Terminals and springs, ohms: an estimate, as in the package of the relay.
SOFT, METAL = 0.09, 0.003
PAIRS = 7  # of poles, mj5208


def shorted(ohms=(PHASE + CONTACT, PHASE, PHASE + CONTACT)):
    """Nm s/rad at the joint by which a motor brakes whose three wires are joined, the mean of a turn: Kirchhoff in a star."""
    angles = np.linspace(0, 2 * np.pi, 360, endpoint=False)
    # Volts of each phase at 1 rad/s; a current of the peak i in all three makes KT i.
    volts = KT / 1.5 * np.sin(angles[:, None] + np.array([0, 2, 4]) * np.pi / 3)
    siemens = 1 / np.array(ohms)
    star = (volts * siemens).sum(axis=1, keepdims=True) / siemens.sum()
    return float((volts * (volts - star) * siemens).sum(axis=1).mean()) * TURNS**2


class Contacts:
    """The two of one motor from the moment at which they close. In the time that a joint takes to slow down its rotor may turn by less than one
    pair of poles, so what flows is reckoned where the rotor stands, and not as a mean."""

    def __init__(self):
        self.ohms = np.array([CONTACT, 0, CONTACT])

    def brakes(self, place, speed):
        """Nm at the joint. At 0 the magnets lie along the first phase, and the rotor turns against the joint."""
        volts = KT / 1.5 * TURNS * speed * np.sin(-PAIRS * TURNS * place - np.array([0, 2, 4]) * np.pi / 3)
        siemens = 1 / (PHASE + self.ohms)
        amps = (volts - (volts * siemens).sum() / siemens.sum()) * siemens
        self.ohms = np.minimum(self.ohms, METAL + SOFT / np.maximum(np.abs(amps), 1e-9)) * [1, 0, 1]
        return -float((volts * amps).sum()) / speed if speed else 0.0


class State(ctypes.Structure):
    _fields_ = [(n, ctypes.c_float) for n in ("position", "velocity", "acceleration")]


class Limits(ctypes.Structure):
    _fields_ = [(n, ctypes.c_float) for n in ("velocity", "acceleration", "jerk")]


class Way(ctypes.Structure):
    _fields_ = [
        ("start", State),
        ("to", ctypes.c_float),
        ("seconds", ctypes.c_float),
        ("piece", ctypes.c_float * 7),
        ("jerk", ctypes.c_float * 7),
        ("rounding", ctypes.c_float),
    ]


class Hub:
    """Where the hub wants the joints, in rad and rad/s."""

    def __init__(self, firmware, orders):
        with tempfile.TemporaryDirectory() as place:
            library = str(Path(place) / "motion.so")
            sources = [f"{firmware}/motion/motion.c", f"{firmware}/foc/foc.c"]
            subprocess.run(["clang", "-O2", "-shared", "-fPIC", "-o", library, *sources], check=True)
            lib = ctypes.CDLL(library)
        lib.motion_at.restype = State
        lib.motion_at.argtypes = [ctypes.POINTER(Way), ctypes.c_float]
        self.at_way, self.legs = lib.motion_at, []
        limits = (Limits * 6)(*[Limits(*x) for x in LIMITS])
        for begin, goal in orders:
            now, ways = (State * 6)(*(self.states(begin) if self.legs else [])), (Way * 6)()
            if goal is None:
                lib.motion_stop.argtypes = [ctypes.POINTER(Way), State, ctypes.POINTER(Limits)]
                for i in range(6):
                    lib.motion_stop(ctypes.byref(ways[i]), now[i], ctypes.byref(limits[i]))
            else:
                lib.motion_together(ways, now, (ctypes.c_float * 6)(*np.radians(goal)), limits, 6)
            self.legs.append((begin, ways))

    def states(self, t):
        begin, ways = next((leg for leg in reversed(self.legs) if leg[0] <= t), self.legs[0])
        return [self.at_way(ctypes.byref(w), max(t - begin, 0.0)) for w in ways]

    def wants(self, t):
        return np.array([(s.position, s.velocity) for s in self.states(t)]).T


class Arm:
    def __init__(self, xml, volts, gear, start):
        spec = mujoco.MjSpec.from_file(xml)
        for actuator in list(spec.actuators):
            spec.delete(actuator)
        for name in NAMES[WRIST]:
            spec.add_actuator(name=name, target=name, trntype=mujoco.mjtTrn.mjTRN_JOINT)
        self.model = m = spec.compile()
        self.data, self.there = mujoco.MjData(m), mujoco.MjData(m)
        m.opt.timestep = STEP
        # Dry friction that holds as well as a step allows.
        m.dof_solref[:], m.dof_solimp[:] = [2 * STEP, 1], [0.999, 0.9999, 0.0001, 0.5, 2]
        m.dof_frictionloss[DRIVES], m.dof_damping[DRIVES] = FRICTION, DAMPING
        servo = load_model(motor_name="feetech_sts3215_12V", model="m6")
        published = servo.compute_frictions

        def frictions(motor, load, speed):
            dry, viscous = published(motor, load, speed)
            return dry + gear * np.abs(motor) ** 1.5, viscous

        servo.compute_frictions = frictions
        servo.actuator.vin, servo.actuator.kp, servo.actuator.max_pwm = volts, 32, SERVO_SHARE
        servo.actuator.profile_acceleration = servo.actuator.register_acceleration(254, 254)
        self.data.qpos[:] = start
        self.servo = MujocoController(servo, NAMES[WRIST], m, self.data)
        self.servo.q_target[:] = start[WRIST]
        self.told = -1
        self.contacts = [Contacts() for _ in NAMES[DRIVES]]

    def step(self, t, hub, loose, braked):
        place, speed = hub.wants(t)
        d, tick = self.data, int((t + STEP / 2) / SERVO_SECONDS)
        torque = self.weight(d.qpos)[DRIVES] + KP * (place - d.qpos)[DRIVES] + KD * (speed - d.qvel)[DRIVES]
        torque = np.clip(torque, -MOST, MOST)
        for i in np.flatnonzero(loose[DRIVES]):
            torque[i] = self.contacts[i].brakes(d.qpos[i], d.qvel[i]) if braked else 0
        torque += COGGING * TURNS * np.sin(COGS * TURNS * d.qpos[DRIVES])
        d.qfrc_applied[DRIVES] = torque
        # What comes through the teeth to the side of the motor, from the step before.
        turning = d.qvel[DRIVES]
        teeth = torque - np.sign(turning) * FRICTION - DAMPING * turning - (self.model.dof_armature * d.qacc)[DRIVES]
        lost = np.where(teeth * turning > 0, 1 - FORWARDS, (1 - BACKWARDS) / BACKWARDS) * np.abs(teeth)
        self.model.dof_frictionloss[DRIVES] = FRICTION + lost
        if tick != self.told:
            self.told = tick
            self.servo.q_target[:] = np.round(place[WRIST] / SERVO_STEP) * SERVO_STEP
        self.servo.torque_enable = not loose[WRIST].any()
        self.servo.update()
        mujoco.mj_step(self.model, d)

    def weight(self, q):
        """What holds the arm at rest there, Nm: as MuJoCo knows its masses, not as the hub does."""
        self.there.qpos[:], self.there.qvel[:] = q, 0
        mujoco.mj_forward(self.model, self.there)
        return self.there.qfrc_bias.copy()

    def hand(self, q):
        """The end of the arm, 60.2 mm behind the last axis but one, in mm."""
        self.there.qpos[:] = q
        mujoco.mj_kinematics(self.model, self.there)
        return self.there.body("grip").xpos * 1e3


def main(xml, firmware, record):
    asked = json.load(sys.stdin)
    with open(record) as f:
        rows = list(csv.DictReader(f))
    time = np.array([float(r["time"]) for r in rows])
    ours = np.array([[float(r[f"{n}.angle"]) for n in NAMES] for r in rows])
    first = int(np.argmax(time >= asked["orders"][0][0]))
    hub, arm = Hub(firmware, asked["orders"]), Arm(xml, asked["volts"], asked["gear"], ours[first])
    since, which = asked["loose"] or (np.inf, [])
    theirs = []
    for look in time[first:]:
        while time[first] + arm.data.time < look - STEP / 2:
            t = time[first] + arm.data.time
            arm.step(t, hub, np.array([n in which and t >= since for n in NAMES]), t >= since + FALLS)
        theirs.append(arm.data.qpos.copy())
    ours, theirs = ours[first:], np.array(theirs)
    apart = np.degrees(np.abs(ours - theirs))
    hands = [np.linalg.norm(arm.hand(a) - arm.hand(b)) for a, b in zip(ours, theirs)]
    looks = [k for k in range(len(ours)) if k % 100 == 0 or k == len(ours) - 1]
    for k in looks:
        print(f"{time[first + k]:.3f} s", np.degrees(ours[k]).round(2), np.degrees(theirs[k]).round(2), f"{hands[k]:.2f} mm")
    said = {
        "moved": np.degrees(np.ptp(ours, axis=0)).round(2).tolist(),
        "most": apart.max(axis=0).round(3).tolist(),
        "end": apart[-1].round(3).tolist(),
        "hand": round(max(hands), 2),
        "hand_end": round(hands[-1], 2),
        "ours": np.degrees(ours[-1]).round(2).tolist(),
        "theirs": np.degrees(theirs[-1]).round(2).tolist(),
    }
    print(json.dumps(said))


if __name__ == "__main__":
    main(*sys.argv[1:])
