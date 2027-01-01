"""The program on the computer of the duck. Fifty times a second it asks fourteen servos where they are and how fast they turn, asks the board how the body
stands and turns, lets a trained network say where the joints shall go, and sends fourteen goals. Needs numpy.

`Program` sees one serial port at 1 Mbit/s with `write(bytes)` and `read() -> bytes`, what has come since the last call, and `feel() -> (turns, up)`: rates
of turn in rad/s and the way up, of length 1, in the axes of the body (x ahead, y to the left, z up), not older than 20 ms. `run` hands back the
milliseconds that it sleeps, so that a real clock or a simulator can keep the time. README.md says what the network wants to know, and what `Joints` is for."""
import math, struct

import numpy as np

LEG = ("hip_yaw", "hip_roll", "hip_pitch", "knee", "ankle")
JOINTS = ["left_" + n for n in LEG] + ["neck_pitch", "head_pitch", "head_yaw", "head_roll"] + ["right_" + n for n in LEG]
# The pose round which the network was trained, rad: init_pos in experiments/v2/onnx_AWD_mujoco.py of the project, without its two antennas.
HOME = np.array([0.002, 0.053, -0.63, 1.368, -0.784, 0, 0, 0, 0, -0.003, -0.065, 0.635, 1.379, -0.796])
# How it lies when all joints are free: on its breast, the knees bent as far as the shells let them, the feet flat, the bill up. Rad from HOME, left and right.
DOWN = dict(left_hip_pitch=0.48, right_hip_pitch=-0.48, left_knee=0.235, right_knee=0.225, left_ankle=0.6, right_ankle=0.6, neck_pitch=0.28, head_pitch=0.36)
LYING = HOME + [DOWN.get(n, 0) for n in JOINTS]
TICK = 0.02  # s between two answers of the network
BEAT = 27  # ticks for two steps
REACH = 0.25  # rad for an answer of 1
FASTEST = 5.24  # rad/s that a goal may move
# The duck in a mirror: which joint takes the place of each, and whether it turns the other way round there.
OTHER = [JOINTS.index({"left": "right", "right": "left"}.get(n.split("_")[0], n.split("_")[0]) + "_" + n.split("_", 1)[1]) for n in JOINTS]
ROUND = np.array([-1.0 if n.endswith(("hip_yaw", "hip_roll", "hip_pitch", "head_yaw", "head_roll")) else 1.0 for n in JOINTS])


def mirrored(x):
    """Angles from HOME, speeds or answers of all joints, with left and right changed over."""
    return np.asarray(x)[OTHER] * ROUND


# ---- the network: an ONNX file is a protobuf, and this one holds nothing but a mean, a spread and four layers

def varint(b, i):
    v = s = 0
    while True:
        c = b[i]
        i += 1
        v |= (c & 127) << s
        s += 7
        if not c & 128:
            return v, i


def fields(b):
    i = 0
    while i < len(b):
        key, i = varint(b, i)
        if key & 7 == 0:
            v, i = varint(b, i)
        else:
            n = {1: 8, 5: 4}.get(key & 7)
            if n is None:
                n, i = varint(b, i)
            v = b[i:i + n]
            i += n
        yield key >> 3, v


class Network:
    """101 numbers in, 14 out, each between -1 and 1."""

    def __init__(self, path):
        with open(path, "rb") as file:
            graph = next(v for n, v in fields(file.read()) if n == 7)
        w = {}
        for number, value in fields(graph):
            if number == 5:
                t = list(fields(value))
                dims = [x if isinstance(x, int) else varint(x, 0)[0] for n, x in t if n == 1]
                raw = next((x for n, x in t if n == 9), None)
                if raw is not None:
                    w[next(x for n, x in t if n == 8).decode()] = np.frombuffer(raw, "<f4").reshape(dims)
        find = lambda part: next(a for n, a in w.items() if part in n)
        self.mean, self.scale = find("/sub/Read"), find("truediv_recip")
        self.layers = [(find(f"hidden_{i}_1/Cast"), find(f"hidden_{i}_1/BiasAdd")) for i in range(4)]

    def __call__(self, seen):
        x = (np.asarray(seen, np.float32) - self.mean) * self.scale
        for a, b in self.layers[:3]:
            x = x @ a + b
            x = x / (1 + np.exp(-np.clip(x, -60, 60)))
        a, b = self.layers[3]
        return np.tanh((x @ a + b)[:14]).astype(float)


class Walker:
    """What the network is asked, and the goals of the joints that come of its answers: one `step` for each tick."""

    def __init__(self, network, beat=BEAT, straight=2.0):
        """`straight`: rad/s of turn asked for each rad that the duck has turned away while nobody wants it to turn."""
        self.network, self.beat, self.straight = network, beat, straight
        self.rest()

    def rest(self):
        self.goal, self.answers, self.ticks, self.away = HOME.copy(), [np.zeros(14)] * 3, 0, 0.0

    def step(self, turns, pull, angles, speeds, ahead, aside=0.0, turn=0.0, up=None, stands=(0, 0)):
        """`pull`: 9.81 times the way up, or what an accelerometer says; `up`: the way up, if `pull` is not it."""
        self.ticks += 1
        self.away = self.away + float(np.dot(turns, pull / 9.81 if up is None else up)) * TICK if turn == 0 else 0.0
        # On the spot the network turns well to the right only, and while it walks to the left only. For the other two it sees the duck in a mirror.
        mirror = turn != 0 and (turn > 0) == (abs(ahead) < 0.05)
        turn = turn or min(1.0, max(-1.0, -self.straight * self.away))
        phase = 2 * math.pi * self.ticks / self.beat
        angles, answers, goal = angles - HOME, self.answers, self.goal
        if mirror:
            turns, pull, stands, phase = turns * [-1, 1, -1], pull * [1, -1, 1], stands[::-1], phase + math.pi
            aside, turn, angles, speeds, answers, goal = -aside, -turn, mirrored(angles), mirrored(speeds), [mirrored(x) for x in answers], HOME + mirrored(goal - HOME)
        seen = [turns, pull, [ahead, aside, turn, 0, 0, 0, 0], angles, speeds * 0.05, *answers, goal, stands, [math.cos(phase), math.sin(phase)]]
        answer = self.network(np.concatenate(seen))
        self.answers = [mirrored(answer) if mirror else answer] + self.answers[:2]
        self.goal = np.clip(HOME + REACH * self.answers[0], self.goal - FASTEST * TICK, self.goal + FASTEST * TICK)
        return self.goal


# How far each joint turns in its shells, in degrees as they are counted here: `range` in examples/duck and `stands_deg` in links.json added together.
TURNS = dict(
    left_hip_yaw=(-12.5, 15.1), left_hip_roll=(-13.2, 21.7), left_hip_pitch=(-70, -2), left_knee=(43.5, 92.4), left_ankle=(-76.9, -9.8),
    neck_pitch=(-18.7, 16.9), head_pitch=(-23.7, 21.2), head_yaw=(-110, 110), head_roll=(-14.3, 14.3),
    right_hip_yaw=(-15.1, 12.5), right_hip_roll=(-21.8, 13.2), right_hip_pitch=(2, 70), right_knee=(43.5, 92.5), right_ankle=(-76.9, -9.8),
)
FREE = np.radians([TURNS[n] for n in JOINTS]) + np.radians([0.5, -0.5])  # half a degree is for the play of the gears


class Joints:
    """Makes a servo for 12 V act like the joints on which the network was trained: `goals` asks it for the place where it gives the torque that such a
    joint would have given, but for none where shells meet. The numbers of the servo are those of `servo/sts3215` in registry/. The other five were found by
    trying: they are the ones with which the duck got on best with other looks, weights, floors, volts and frictions, and when it was pushed."""

    GAIN = 22  # register 21 of the servo
    WANT, DAMP = 25.6, 0.63  # Nm/rad and Nm s/rad of the joint that it shall be; those of the training: 17.1 and 0.6
    MORE = 1.5  # of what the motor brakes beyond DAMP; more than all of it, because the speed is some ms old
    RUB = 0.26  # Nm of friction
    BRAKE = 2.2617**2 / 4.1581 + 0.037772  # Nm s/rad that the servo brakes with by itself

    EMPTY, FULL = 9.0, 12.6  # V of three cells

    def __init__(self, volts=11.1):
        self.supplied(volts)

    def supplied(self, volts):
        """A servo turns the way left to its goal into a share of its supply, so the same goal pulls harder on a full battery. What no battery of three cells has is not believed."""
        self.stiff = self.GAIN * 0.17827 * min(self.FULL, max(self.EMPTY, volts)) * 2.2617 / 4.1581  # Nm/rad of the servo by itself

    def goals(self, goal, angles, speeds):
        pull = self.WANT * (goal - angles)
        pull += self.MORE * (self.BRAKE - self.DAMP) * speeds + self.RUB * np.tanh((pull - self.DAMP * speeds) / 0.3)
        return np.clip(angles + pull / self.stiff, FREE[:, 0], FREE[:, 1])


# ---- the bus

SERVOS = range(1, 15)  # five in the left leg, five in the right one, four in neck and head
NAMES = ["left_" + n for n in LEG] + ["right_" + n for n in LEG] + JOINTS[5:9]
ORDER = [JOINTS.index(n) for n in NAMES]  # where the network has the joint of each servo
WRITE, SYNC_READ, SYNC_WRITE = 3, 0x82, 0x83
EVERYBODY = 254
LOCK, GAIN, FASTEST_CHANGE, ACCELERATION, GOAL, POSITION = 55, 21, 85, 41, 42, 56  # registers of the STS3215
MIDDLE, STEP = 2048, 2 * math.pi / 4096  # position of a joint at 0 of the public robot, and rad for a step of the encoder


def packet(servo, code, data):
    body = bytes([servo, len(data) + 2, code, *data])
    return b"\xff\xff" + body + bytes([~sum(body) & 255])


def found(heard, servo, n):
    """The `n` bytes that this servo has answered, or None."""
    at = heard.find(bytes([255, 255, servo, n + 2]))
    said = heard[at:at + 6 + n]
    good = at >= 0 and len(said) == 6 + n and ~sum(said[2:-1]) & 255 == said[-1]
    return said[5:-1] if good else None


def signed(at, said):
    """A register of two bytes whose highest bit is the sign."""
    v = struct.unpack_from("<H", said, at)[0]
    return -(v & 0x7FFF) if v & 0x8000 else v


class Program:
    def __init__(self, port, feel, network, joints=None, battery=None):
        """`battery`: asks how many volts it has; without it `joints` goes on with those that it has been made for."""
        self.battery, self.volts = battery, None
        self.port, self.feel, self.walker, self.joints = port, feel, Walker(network), joints or Joints()
        self.wish = None  # m/s ahead, m/s to the left, rad/s to the left, from whoever steers; None: it stands in its pose and the network rests
        self.pose, self.goes = HOME, iter(())  # where it is while nobody steers, and the poses on the way to where it shall be
        self.asked, self.missing, self.silent = 0, 0, []
        self.forgot = set()  # servos that have been silent: without supply they forget how they shall move
        self.angles, self.speeds = HOME.copy(), np.zeros(14)  # in the order of the network

    def lie_down(self, seconds=3.0):
        """Before all joints are let go: who stands then falls on the bill, and the stops of the knees take the blow."""
        self.wish, begins, n = None, self.pose, round(seconds / TICK)
        self.goes = iter([begins + (LYING - begins) * (1 - math.cos(math.pi * (i + 1) / n)) / 2 for i in range(n)])

    def lies(self):
        return self.pose is not HOME and np.allclose(self.pose, LYING)

    def say(self, goal):
        steps = [min(4095, max(0, round(goal[j] / STEP) + MIDDLE)) for j in ORDER]
        self.port.write(packet(EVERYBODY, SYNC_WRITE, [GOAL, 2] + [x for s, g in zip(SERVOS, steps) for x in (s, g & 255, g >> 8)]))

    def weigh(self):
        """What the servos are supplied with, in the mean of about a second: it sags with each step, and the goals must not follow that."""
        if self.battery:
            volts = self.battery()
            self.volts = volts if self.volts is None else self.volts + TICK * (volts - self.volts)
            self.joints.supplied(self.volts)

    def listen(self, heard):
        for j, servo in zip(ORDER, SERVOS):
            said = found(heard, servo, 4)
            self.asked += 1
            if said is None:
                self.missing += 1  # and it goes on with what it knew
                self.forgot.add(servo)
            else:
                self.angles[j], self.speeds[j] = (signed(0, said) - MIDDLE) * STEP, signed(2, said) * STEP

    def run(self):
        # Every servo has to be there, and gets told how it shall move: without a ramp of its own, for a goal comes every 20 ms.
        for servo in SERVOS:
            for register, value in ((LOCK, 0), (GAIN, self.joints.GAIN), (FASTEST_CHANGE, 0), (ACCELERATION, 0), (LOCK, 1)):
                self.port.read()
                self.port.write(packet(servo, WRITE, [register, value]))
                yield 4
                if found(self.port.read(), servo, 0) is None and servo not in self.silent:
                    self.silent.append(servo)
        self.say(HOME)
        yield 10
        told = None
        while True:
            if told and found(self.port.read(), told, 0) is not None:
                self.forgot.discard(told)
            self.port.read()
            self.port.write(packet(EVERYBODY, SYNC_READ, [POSITION, 4, *SERVOS]))
            yield 10
            heard = self.port.read()
            self.listen(heard)
            if self.wish is None:
                self.walker.rest()
                self.pose = next(self.goes, self.pose)
                self.say(self.pose)
            else:
                self.pose, self.goes = HOME, iter(())
                turns, up = self.feel()
                self.weigh()
                goal = self.walker.step(turns, 9.81 * up, self.angles, self.speeds, *self.wish)
                self.say(self.joints.goals(goal, self.angles, self.speeds))
            told = next((s for s in sorted(self.forgot) if found(heard, s, 4) is not None), None)
            if told:
                self.port.write(packet(told, WRITE, [FASTEST_CHANGE, 0]))
            yield 10
