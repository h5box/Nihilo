"""Tests of servos.py and duck.py against things that answer like the servos.

    python -m unittest test_first            in this directory; needs numpy and pyserial

1. The servo of registry/servo/sts3215 as Nihilo simulates it, three of them on the wire of an adapter: numbers, twins, other speeds, the middle. Needs the program nihilo (in
   the PATH, or NIHILO=its place), clang and gymnasium; without them these tests are skipped, and say so.
2. A stand-in after the registers in sts.h, for what ours do not do: an offset that counts the other way, an adapter that hears itself, a servo that falls silent.
3. The same stand-in with the body of the duck in MuJoCo, moved by the motors of ../walk/walk.py; skipped without mujoco. NIHILO_LONG=1 stops it at 324 moments
   instead of 12.
4. NIHILO_DUCK=1: the whole duck of examples/duck with its main board, as examples/duck/computer/walk.py plays it. It takes many minutes.
"""
import contextlib, fcntl, importlib.util, json, math, os, pty, re, shutil, signal, subprocess, sys, tempfile, termios, threading, time, tty, types, unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path[:0] = [str(HERE), str(ROOT / "plan/duck/walk"), str(ROOT / "python")]
import numpy as np  # noqa: E402

import duck  # noqa: E402
import program  # noqa: E402
import servos as S  # noqa: E402

NETWORK = ROOT / "plan/duck/walk/BEST_WALK_ONNX.onnx"
FACTORY = {
    0: 3, 1: 10, 3: 9, 4: 3, 5: 1, 7: 250, 8: 1, 11: 255, 12: 15, 13: 70, 14: 140, 15: 40, 16: 1000 & 255, 17: 1000 >> 8, 18: 12, 21: 32, 22: 32,
    48: 1000 & 255, 49: 1000 >> 8, 55: 1, 85: 50,
}  # fmt: skip


class Shaft:
    """A servo after the registers in sts.h: it keeps 5 to 39 if the lock is open while they are written, takes hold when it gets a goal, and turns to it."""

    def __init__(self, number=1, angle=0.0, speed=0, sign=-1):
        self.kept = bytearray(87)
        for at, value in FACTORY.items():
            self.kept[at] = value
        self.kept[5], self.kept[6] = number, speed
        self.encoder, self.sign, self.alive, self.speed = 2048 + angle / S.STEP, sign, True, 0.0  # steps, and steps a second
        self.mute = False  # it turns, but nobody hears it
        self.wakes()

    def wakes(self):
        self.reg = bytearray(self.kept)

    def two(self, at):
        return self.reg[at] | self.reg[at + 1] << 8

    def position(self):
        return (round(self.encoder) + self.sign * S.signed(self.reg[31:33], 11)) % 4096

    def writes(self, at, data):
        kept = not self.reg[S.LOCK]
        for i, value in enumerate(data, at):
            self.reg[i] = value
            if kept and i < 40:
                self.kept[i] = value
        if at <= S.GOAL < at + len(data):
            self.reg[S.TORQUE] = 1

    def hears(self, code, data):
        """What it says, without the wire."""
        if self.mute:
            return b""
        said = b""
        if code == S.READ:
            self.reg[56:58] = S.two(self.position(), 15)
            self.reg[58:60] = S.two(round(self.speed / (1 if self.reg[S.PHASE] & 4 else 50)), 15)
            self.reg[62], self.reg[63] = 120, 25
            said = bytes(self.reg[data[0]:data[0] + data[1]])
        body = bytes([self.reg[5], len(said) + 2, 0]) + said
        if code == S.WRITE:
            self.writes(data[0], data[1:])
        return b"\xff\xff" + body + bytes([~sum(body) & 255])

    def turns(self, seconds):
        self.speed = 0.0
        if self.reg[S.TORQUE] and self.alive:
            way = S.near(self.two(S.GOAL) - self.position())
            step = max(-3400 * seconds, min(3400 * seconds, way))  # 4.9 rad/s
            self.encoder += step
            self.speed = step / seconds


class Wire:
    """Servos on one cable, with a clock of its own: what `Cable` is for real ones. `echo`: an adapter that hears itself. `at`: things to do at some second."""

    def __init__(self, shafts, echo=False, at=()):
        self.shafts, self.echo, self.time, self.heard, self.rest, self.baud = list(shafts), echo, 0.0, b"", b"", 1000000
        self.at = sorted(at, key=lambda x: x[0])
        self.log = []  # (second, what was written)
        self.goals = []  # (second, servo, the step of its encoder to which it was sent, where it stood then)

    def speed(self, baud):
        self.baud = baud

    def now(self):
        return self.time

    def sleep(self, seconds):
        until = self.time + max(0.0, seconds)  # as `Cable.sleep`
        while self.time < until - 1e-9:
            step = min(1e-3, until - self.time)
            while self.at and self.at[0][0] <= self.time:
                self.at.pop(0)[1](self)
            self.passes(step)
            self.time += step

    def passes(self, seconds):
        for s in self.shafts:
            s.turns(seconds)

    def read(self):
        said, self.heard = self.heard, b""
        return said

    def write(self, data):
        self.log.append((self.time, bytes(data)))
        if self.echo:
            self.heard += data
        data = self.rest + data
        while (begins := data.find(b"\xff\xff")) >= 0 and len(data) >= begins + 6 and len(data) >= begins + data[begins + 3] + 4:
            n = data[begins + 3] + 4
            self.packet(data[begins:begins + n])
            data = data[begins + n:]
        self.rest = data

    def packet(self, p):
        assert ~sum(p[2:-1]) & 255 == p[-1], "a wrong checksum"
        to, code, d = p[2], p[4], p[5:-1]
        there = [s for s in self.shafts if s.alive and S.SPEEDS[s.reg[6] & 7] == self.baud]
        if code == S.SYNC_WRITE:
            for i in range(2, len(d), d[1] + 1):
                for s in there:
                    if s.reg[5] == d[i]:
                        s.writes(d[0], d[i + 1:i + 1 + d[1]])
                        if d[0] == S.GOAL:
                            self.goals.append((self.time, s, s.two(S.GOAL) - s.sign * S.signed(s.reg[31:33], 11), s.encoder))
        elif code == program.SYNC_READ:
            for n in d[2:]:
                self.says([s.hears(S.READ, d[:2]) for s in there if s.reg[5] == n])
        elif to == S.EVERYBODY:
            assert code == S.PING
            for n in sorted({s.reg[5] for s in there}):
                self.says([s.hears(code, d) for s in there if s.reg[5] == n])
        else:
            self.says([s.hears(code, d) for s in there if s.reg[5] == to])

    def says(self, answers):
        """Two that speak at once pull each other's highs down."""
        if answers:
            self.heard += bytes(x & y for x, y in zip(answers[0], answers[-1]))


def rush(wire):
    """The fastest that any goal went ahead of the one before, degrees a second, each measured from where the shaft stood at first. A goal is a whole step of the
    encoder, so up to one step of the way between two is not speed but rounding."""
    last, most = {}, 0.0
    for t, shaft, goal, stood in wire.goals:
        before, at = last.get(id(shaft), (t - S.TICK, stood))
        most = max(most, max(0.0, abs(goal - at) - 1) * S.STEP / (t - before)) if goal != at else most
        last[id(shaft)] = t, goal
    return most


class Person:
    """Whoever sits before the screen: answers, one after the other, and all that was said."""

    def __init__(self, *answers, chinese=False):
        self.answers, self.said = list(answers), []
        self.talk = S.Talk(chinese, self.said.append, self.hear)

    def hear(self, question):
        self.said.append(question)
        assert self.answers, "one question too many: " + question
        answer = self.answers.pop(0)
        if callable(answer):
            answer = answer() or ""
        return answer

    @property
    def text(self):
        return "\n".join(self.said)


def run(cable, what, *answers, chinese=False, senses=None):
    person = Person(*answers, chinese=chinese)
    code = S.main(what.split(), cable=cable, talk=person.talk, senses=senses)
    return code, person


# ---------------------------------------------------------------- 1. on the servo of Nihilo

NIHILO = os.environ.get("NIHILO") or shutil.which("nihilo")
try:
    from nihilo_gym import Simulation
except ImportError:
    Simulation = None

BENCH = """// Three servos on the wire of an adapter. Each has a supply of its own, so that one can be the only one that is plugged in; the adapter is a node for each speed.
use passive
use servo/sts3215
use world/bench-supply
use world/serial-node

device Bench {
    net V3 3.3V; net GND ground; net DATA
    net V1 12V; net V2 12V; net V4 12V
    V3 -- up: Res(10k) -- DATA
    one: Sts3215C018(id: 1, angle: 40)
    two: Sts3215C018(id: 1, angle: -75)
    three: Sts3215C018(id: 5, angle: 120)
    one.VCC -- V1; one.GND -- GND; one.bus -- DATA
    two.VCC -- V2; two.GND -- GND; two.bus -- DATA
    three.VCC -- V4; three.GND -- GND; three.bus -- DATA
    harness {
        logic: BenchSupply
        p1: BenchSupply
        p2: BenchSupply
        p3: BenchSupply
        logic.P -- V3; logic.N -- GND
        p1.P -- V1; p1.N -- GND; p2.P -- V2; p2.N -- GND; p3.P -- V4; p3.N -- GND
NODES
    }
}
"""


class Simulated:
    """`Cable` to that device: time passes only while the program sleeps."""

    def __init__(self, project):
        self.simulation, self.on, self.out, self.heard, self.sets, self.log = Simulation(project, NIHILO), 0, b"", b"", {"logic.volts": 3.3}, []

    def speed(self, baud):
        self.on, self.heard = S.SPEEDS.index(baud), b""

    def write(self, data):
        self.out += data

    def read(self):
        said, self.heard = self.heard, b""
        return said

    def now(self):
        return self.simulation.seconds

    def sleep(self, seconds):
        if seconds <= 0:
            return
        node = f"b{self.on}"
        answer = self.simulation.step(seconds, send={node: self.out} if self.out else None, set=self.sets)
        self.out, self.sets = b"", {}
        self.heard += answer["heard"].get(node, b"")
        self.log += answer["log"]

    def plug(self, *which):
        """Which of the three are on the cable; the others lose what they do not keep."""
        for s in ({1, 2, 3} - set(which), which):
            self.sets.update({f"p{i}.volts": 12.0 if s is which else 0.0 for i in s})
            self.sleep(0.2)


@unittest.skipUnless(NIHILO and Simulation, "no program nihilo, or no gymnasium: nothing was tried on the simulated servo")
class OnTheServoOfNihilo(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.place = tempfile.TemporaryDirectory()
        nodes = "".join(f"        b{i}: WireNode({baud}baud, hex: 0)\n        b{i}.DATA -- DATA; b{i}.GND -- GND\n" for i, baud in enumerate(S.SPEEDS))
        Path(cls.place.name, "main.nhl").write_text(BENCH.replace("NODES\n", nodes))
        Path(cls.place.name, "nihilo.toml").write_text('[device]\nname = "bench"\nversion = "0.1.0"\nhardware = "main.nhl"\n')

    @classmethod
    def tearDownClass(cls):
        cls.place.cleanup()

    def setUp(self):
        self.cable = Simulated(self.place.name)
        self.addCleanup(self.cable.simulation.close)

    def test_a_new_servo_gets_its_number_and_its_middle_and_keeps_both(self):
        self.cable.plug(1)
        code, person = run(self.cable, "number 7", "y", "", "", "3", "-0.5", "", "")
        self.assertEqual(code, 0, person.text)
        self.assertIn("number 1, 12.0 V, 25 °C.", person.text)
        self.cable.plug()
        self.cable.plug(1)  # it was without a supply
        servos = S.Servos(self.cable)
        self.assertEqual(servos.read(7, S.ID), b"\x07")
        self.assertIsNone(servos.ask(1, S.READ, (S.ID, 1), 1))
        # The disc was turned by 2.5 degrees from where the factory has the middle: that is where it stands now, and it says 0.
        self.assertAlmostEqual((servos.position(7) - S.MIDDLE) * S.STEP, 0, delta=0.3)
        self.assertAlmostEqual(servos.offset(7) * S.STEP, 2.5, delta=0.3)
        self.assertEqual(servos.read(7, S.LOCK), b"\x01")
        self.assertEqual([x["text"] for x in self.cable.log if x["fault"]], [])

    def test_a_knee_waits_as_the_pictures_show_it(self):
        self.cable.plug(2)
        code, person = run(self.cable, "number 9", "y", "", "", "", "", "")
        self.assertEqual(code, 0, person.text)
        self.assertIn("turns on by 78 degrees, like the hands of a clock", person.text)
        self.cable.plug()
        self.cable.plug(2)
        servos = S.Servos(self.cable)
        self.assertAlmostEqual((servos.position(9) - S.MIDDLE) * S.STEP, 78.4, delta=0.3)
        self.assertEqual(servos.read(9, S.TORQUE), b"\x00")
        self.assertAlmostEqual(servos.offset(9) * S.STEP, 0, delta=0.3)  # the middle is where the disc was straight

    def test_nothing_is_changed_without_a_yes(self):
        self.cable.plug(1)
        code, person = run(self.cable, "number 7", "n")
        self.assertEqual(S.Servos(self.cable).read(1, S.ID), b"\x01")
        self.assertIn("Nothing was changed", person.text)

    def test_nobody_two_and_twins_are_refused(self):
        more = "more than one servo on the cable (I hear number "
        for plugged, says in (((), "No servo answers"), ((1, 3), more + "1, 5)"), ((1, 2), more + "1)")):
            with self.subTest(plugged):
                self.cable.plug(*plugged)
                code, person = run(self.cable, "number 7")
                self.assertEqual(code, 1)
                self.assertIn(says, person.text)

    def test_a_servo_at_another_speed_with_another_number_is_found(self):
        self.cable.plug(3)
        servos = S.Servos(self.cable)
        servos.write(5, S.LOCK, (0,))
        servos.ask(5, S.WRITE, (S.SPEED, 7))
        self.cable.plug(3)
        code, person = run(self.cable, "number 14", "y", "", "", "", "")
        self.assertEqual(code, 0, person.text)
        self.assertIn("number 5, 12.0 V, 25 °C, speaking at 38400 baud", person.text)
        servos.speed(1000000)
        self.assertEqual(servos.read(14, S.ID, 2), b"\x0e\x00")

    def test_a_servo_that_counts_its_speed_in_another_way_is_put_right(self):
        self.cable.plug(3)
        servos = S.Servos(self.cable)
        servos.write_kept(5, S.PHASE, (0,))  # speeds in fifties, and a goal without a speed is not gone to
        self.cable.plug(3)
        servos.hold([5], S.SOFT)
        before = servos.position(5)
        servos.aim({5: before + 40})
        self.cable.sleep(0.5)
        self.assertAlmostEqual(servos.position(5), before, delta=2)
        servos.write(5, S.TORQUE, (0,))
        code, person = run(self.cable, "number 5", "y", "", "", "", "", "")
        self.assertEqual(code, 0, person.text)
        self.assertIn("Its register 18 was 0 and is 12 now", person.text)
        self.cable.plug(3)
        self.assertEqual(servos.read(5, S.PHASE), b"\x0c")
        # The speed that it tells while it turns is that at which its position changes.
        servos.hold([5], S.SOFT)
        servos.aim({5: S.MIDDLE + 900})
        said = []
        for _ in range(12):
            self.cable.sleep(0.02)
            state = servos.read(5, S.STATE, 4)
            said.append((self.cable.now(), S.signed(state, 15), S.signed(state[2:], 15)))
        way, told = said[-1][1] - said[2][1], sum((b[0] - a[0]) * (a[2] + b[2]) / 2 for a, b in zip(said[2:], said[3:]))
        self.assertGreater(way, 100)
        self.assertAlmostEqual(told / way, 1, delta=0.05)

    def test_a_larger_offset_makes_the_position_of_our_servo_smaller(self):
        self.cable.plug(1)
        servos = S.Servos(self.cable)
        before = servos.position(1)
        self.assertEqual(servos.offset_sign(1), -1)
        self.assertEqual((servos.position(1), servos.offset(1)), (before, 0))
        servos.shift(1, 700)
        self.assertEqual((servos.position(1), servos.offset(1)), (before + 700, -700))
        # What the maker calls the centering function does the same to it.
        servos.ask(1, S.WRITE, (S.TORQUE, 128))
        self.assertEqual((servos.position(1), servos.offset(1)), (2048, before - 2048))

    def test_a_hand_in_the_way(self):
        self.cable.plug(1)
        self.cable.sets.update({"one.low": 30.0, "one.high": 45.0})  # from 40 degrees it cannot get to 0
        code, person = run(self.cable, "number 7", "y", "")
        self.assertEqual(code, 1)
        self.assertIn("Something blocks the joint right hip roll. It has let go.", person.text)
        self.assertEqual(S.Servos(self.cable).read(7, S.TORQUE), b"\x00")


# ---------------------------------------------------------------- 2. on the stand-in

class OnTheStandIn(unittest.TestCase):
    def test_an_offset_that_counts_the_other_way(self):
        for sign in (-1, 1):
            for old in (0, 900, -2047):
                with self.subTest(sign=sign, old=old):
                    wire = Wire([Shaft(3, 77, sign=sign)])
                    wire.shafts[0].reg[31:33] = wire.shafts[0].kept[31:33] = S.two(old, 11)
                    servos = S.Servos(wire)
                    before = servos.position(3)
                    self.assertEqual(servos.offset_sign(3), sign)
                    servos.shift(3, S.MIDDLE - before)
                    self.assertAlmostEqual(servos.position(3), S.MIDDLE, delta=1)
                    wire.shafts[0].wakes()
                    self.assertAlmostEqual(servos.position(3), S.MIDDLE, delta=1)

    def test_an_adapter_that_hears_itself(self):
        wire = Wire([Shaft(1, 10)], echo=True)
        code, person = run(wire, "number 2", "y", "", "", "", "")
        self.assertEqual(code, 0, person.text)
        self.assertEqual(wire.shafts[0].kept[5], 2)
        wire.shafts[0].alive = False
        code, person = run(wire, "number 2")
        self.assertIn("No servo answers", person.text)

    def test_it_never_turns_fast_and_never_with_full_force(self):
        shaft = Shaft(1, 170)
        wire = Wire([shaft])
        code, person = run(wire, "number 1", "y", "", "", "30", "", "")
        self.assertEqual(code, 0, person.text)
        self.assertGreater(rush(wire), S.SLOW / 2)  # it did turn
        self.assertLessEqual(rush(wire), S.SLOW * 1.001)
        self.assertEqual(shaft.two(S.FORCE), S.SOFT)
        self.assertEqual(shaft.reg[S.TORQUE], 0)

    def test_the_servo_for_7_volts_is_refused(self):
        shaft = Shaft(1)
        shaft.reg[14] = 80
        code, person = run(Wire([shaft]), "number 1", chinese=True)
        self.assertEqual(code, 1)
        self.assertIn("舵机型号不对", person.text)

    def test_look_tells_who_is_missing_and_who_stands_where_it_cannot(self):
        wire = Wire([Shaft(s, stands) for s, (*_, stands) in zip(S.ALL, S.JOINTS)])
        code, person = run(wire, "look")
        self.assertEqual((code, len(person.said)), (0, 16), person.text)
        wire.shafts[3].encoder -= 90 / S.STEP  # put together a quarter turn wrong
        wire.shafts[8].alive = False
        code, person = run(wire, "look")
        self.assertEqual(code, 1)
        self.assertIn("left knee  ! in its shells it can only stand between 44 and 92", person.text)
        self.assertIn("Servo 9 (right knee) does not answer", person.text)
        self.assertIn("Something is wrong with 2 of them", person.text)

    def test_the_table_of_joints_is_that_of_program_py(self):
        for s, (name, _, low, high, stands) in zip(S.ALL, S.JOINTS):
            joint = program.NAMES[s - 1]
            self.assertEqual((name.replace(" ", "_"), low, high), (joint, *program.TURNS[joint]))
            self.assertAlmostEqual(stands, math.degrees(program.HOME[program.JOINTS.index(joint)]), delta=0.06)
            links = json.loads((ROOT / "plan/duck/walk/links.json").read_text())["joints"]
            self.assertAlmostEqual(S.DRAWN.get(s, 0), links[joint]["stands_deg"], delta=0.06)


# ---------------------------------------------------------------- 3. the duck in the clock of the tests

try:
    import mujoco
except ImportError:
    mujoco = None

FLAGS = "limp battery_low going_off left_leg_dead right_leg_dead neck_dead sensor_unknown sensor_bad level_unknown".split()
QUIET = {"battery": 11.7, **dict.fromkeys(FLAGS, False)}


class Fourteen(Wire):
    """All servos of the duck behind its main board, and what that says. Limp joints hang where `hangs` says, and what would move them is kept back, as fw/main.c
    does it."""

    def __init__(self, hangs=None, at=()):
        angles = program.HOME if hangs is None else hangs
        super().__init__([Shaft(s, math.degrees(angles[j])) for s, j in zip(S.ALL, program.ORDER)], at=at)
        self.state, self.count, self.answers = dict(QUIET), 0, True
        self.soft, self.near = {}, 0.0  # numbers of a limb that the board holds by itself, for joints are away from their goals; s since when all are near
        self.deaf = ()  # these hear everything but the word to let go

    def passes(self, seconds):
        super().passes(seconds)
        soft = [s for s in self.shafts if s.reg[5] in self.soft]
        self.near = self.near + seconds if soft and all(abs(s.two(S.GOAL) - s.position()) <= 200 for s in soft) else 0.0
        if self.near > 0.1:
            self.soft = {}

    def packet(self, p):
        if p[4] == S.SYNC_WRITE and p[5] == S.TORQUE and (self.soft or self.deaf):
            said = {p[i]: p[i + 1] for i in range(7, len(p) - 1, 2)}
            if any(said.get(s) == 0 for s in self.soft):  # a limb on its way lets go whole
                said, self.soft = {**dict.fromkeys(self.soft, 0), **said}, {}
            passed = [x for s, on in said.items() if s not in self.soft and s not in self.deaf for x in (s, on)]
            if passed:
                super().packet(S.packet(S.EVERYBODY, S.SYNC_WRITE, [S.TORQUE, 1, *passed]))
            return
        if self.state["limp"] and p[4] in (S.SYNC_WRITE, S.WRITE) and S.TORQUE <= p[5] < S.FORCE + 2:
            if p[4] == S.WRITE:
                self.heard += S.packet(p[2], 0)
            return
        super().packet(p)

    def press(self):
        """The button on the back."""
        self.state["limp"] = not self.state["limp"]
        for s in self.shafts:
            s.reg[S.TORQUE] = 0

    def up(self):
        return np.array([0.0, 0.0, 1.0])

    def turning(self):
        return np.zeros(3)

    def feels(self):
        self.count = (self.count + 1) % 256
        return {**self.state, "up": list(self.up()), "turning": list(np.degrees(self.turning())), "count": self.count}

    @property
    def senses(self):
        wire = self

        class Senses:
            last = None

            def read(self):
                if wire.answers:
                    self.last = wire.feels()
                if self.last is None:
                    raise OSError("the belly board does not answer")
                return self.last

        return Senses()


def with_shells(body):
    """walk.py lets nothing but the soles meet the floor. Here a duck lies down, so the places where its shells do are added, those of examples/duck."""
    machine = (ROOT / "examples/duck/hw/main.nhl").read_text()
    for link, inside in re.findall(r"\n    link (\w+) \{([^}]*)\}", machine):
        pads = re.findall(r"pad ([\d.]+)mm at ([-\d.]+)mm ([-\d.]+)mm ([-\d.]+)mm", inside)
        ball = '<geom type="sphere" size="{}" pos="{} {} {}" mass="0" contype="2" conaffinity="0"/>'
        balls = "".join(ball.format(*(float(v) / 1000 for v in pad)) for pad in pads)
        if balls and not link.endswith("_foot"):
            assert body.count(f'<body name="{link}"') == 1
            body = re.sub(rf'(<body name="{link}" [^>]*>)', rf"\1{balls}", body)
    return body.replace('<geom name="floor"', '<geom name="floor" conaffinity="3"')  # they touch the floor, and not the feet or one another


class Body(Fourteen):
    """The same, and its servos carry the duck: weights and shells of look c in ../walk/links.json, motors and friction of `Servos` in ../walk/walk.py. A hand holds
    the trunk in the air until `put_down`. `wrong`: degrees by which each joint in truth stands further than its servo says, by number."""

    def __init__(self, at=(), wrong=None, volts=11.1):
        super().__init__(at=at)
        import walk

        self.motor = walk.Servos(volts=volts, joints=program.Joints())
        self.state["battery"] = volts
        self.model = mujoco.MjModel.from_xml_string(with_shells(self.motor.body(json.loads((ROOT / "plan/duck/walk/links.json").read_text()), "c")))
        self.model.opt.timestep = 1e-3
        for n in program.JOINTS:  # the shells stop a joint, not the frame
            self.model.jnt_range[self.model.joint(n).id] = np.radians(program.TURNS[n])
        self.data = d = mujoco.MjData(self.model)
        self.q = np.array([self.model.joint(n).qposadr[0] for n in program.JOINTS])
        self.v = np.array([self.model.joint(n).dofadr[0] for n in program.JOINTS])
        self.wrong = np.zeros(14)
        for s, degrees in (wrong or {}).items():
            self.wrong[program.ORDER[s - 1]] = math.radians(degrees)
        d.qpos[self.q] = program.HOME + self.wrong
        d.qpos[2] = 0.3
        mujoco.mj_forward(self.model, d)
        self.trunk, self.held, self.owed, self.leans, self.fastest = self.model.body("trunk").id, True, 0.0, 0.0, 0.0
        self.flat = None  # the foot whose sole a hand presses onto a level book

    def by_joint(self, of):
        """A number of each servo, in the order of the network."""
        found = np.zeros(14)
        for shaft, j in zip(self.shafts, program.ORDER):
            found[j] = of(shaft)
        return found

    def passes(self, seconds):
        self.owed += seconds
        while self.owed > 0.9e-3:
            self.owed -= 1e-3
            self.millisecond()

    def millisecond(self):
        d, m = self.data, self.motor
        firm = self.by_joint(lambda s: s.reg[S.TORQUE]) > 0
        goal = (self.by_joint(lambda s: s.two(S.GOAL) - s.sign * S.signed(s.reg[31:33], 11)) - 2048) * program.STEP + self.wrong
        m.gain = self.by_joint(lambda s: s.reg[program.GAIN])
        m.goal = np.where(firm, goal, d.qpos[self.q])
        m.inner = np.where(firm, m.inner, d.qpos[self.q])
        push = m.push(self.model, d, self.q, self.v)
        most = self.by_joint(lambda s: s.two(S.FORCE)) / 1000 * m.volts * m.of["kt"] / m.of["ohms"]
        d.ctrl[:] = np.where(firm, np.clip(push, -most, most), 0)
        self.model.dof_damping[self.v] = m.of["viscous"] + np.where(firm, m.brake, 0)  # a free motor does not brake
        held = d.qpos[:7].copy()
        mujoco.mj_step(self.model, d)
        if self.held:
            d.qpos[:7], d.qvel[:6] = held, 0
            if self.flat:
                self.level()
        for shaft, j in zip(self.shafts, program.ORDER):
            shaft.encoder, shaft.speed = 2048 + (d.qpos[self.q[j]] - self.wrong[j]) / program.STEP, d.qvel[self.v[j]] / program.STEP
        self.leans = max(self.leans, self.lean())
        self.fastest = max(self.fastest, math.degrees(np.abs(d.qvel[self.v]).max()))

    def lean(self):
        return math.degrees(math.acos(min(1.0, self.up()[2])))

    def up(self):
        return self.data.xmat[self.trunk].reshape(3, 3)[2].copy()

    def turning(self):
        return np.zeros(3) if self.held else self.data.sensor("turns").data.copy()

    def level(self):
        """The trunk turns so that this sole lies level: by the chain of links that MuJoCo has, not by the formula in servos.py."""
        d = self.data
        sole = d.body(self.flat + "_foot").xmat.reshape(3, 3)[:, 2]
        axis, turn = np.cross(sole, [0, 0, 1.0]), np.zeros(4)
        size = np.linalg.norm(axis)
        mujoco.mju_axisAngle2Quat(turn, axis / size if size > 1e-12 else np.array([1.0, 0, 0]), math.atan2(size, sole[2]))
        now = d.qpos[3:7].copy()
        mujoco.mju_mulQuat(d.qpos[3:7], turn, now)
        mujoco.mj_forward(self.model, d)

    def put_down(self):
        d = self.data
        while not d.ncon:
            d.qpos[2] -= 0.0005
            mujoco.mj_forward(self.model, d)
        self.held, self.leans = False, 0.0


class Press:
    """Keys that are pressed at a second of the clock: `(3.0, "ahead")`. `held` until another second: again and again, ten times a second."""

    def __init__(self, clock, *when):
        self.clock, self.gone, self.when = clock, False, []
        for since, key, *until in when:
            n = round((until[0] - since) * 10) if until else 0
            self.when += [(since + i / 10, key) for i in range(n + 1)]
        self.when.sort(key=lambda x: x[0])

    def __enter__(self):
        return self

    def __exit__(self, *_):
        pass

    def read(self):
        due = [k for t, k in self.when if t <= self.clock.now()]
        self.when = self.when[len(due):]
        self.gone |= "gone" in due
        return [k for k in due if k != "gone"]


def play(wire, *keys, chinese=False):
    """`duck.walk` with the clock of this wire. Seconds count from the moment at which somebody has pressed Enter."""
    person = Person("", chinese=chinese)
    person.talk.status = lambda duck: None
    network = program.Network(NETWORK)
    pressed = Press(wire, *keys)
    done = duck.walk(wire, wire.senses, pressed, wire, person.talk, network, watch=False)
    return done, person


class TheDuckOnTheStandIn(unittest.TestCase):
    """`duck.py` with a clock that the test moves on, and servos without a body."""

    def lies(self, wire):
        """Every joint was told to go to the pose in which it lies, and let go after that."""
        down = [2048 + round(program.LYING[j] / program.STEP) for j in program.ORDER]
        self.assertEqual([s.two(S.GOAL) for s in wire.shafts], down)
        self.assertEqual([s.reg[S.TORQUE] for s in wire.shafts], [0] * 14)

    def gait(self, wire, since, until):
        """How far the goals of the left hip pitch went to and fro between two seconds, in steps."""
        goals = [p[8 + 3 * 2] | p[9 + 3 * 2] << 8 for t, p in wire.log if since < t < until and p[4] == S.SYNC_WRITE and p[5] == S.GOAL]
        return max(goals) - min(goals)

    def test_it_walks_while_a_key_is_pressed_and_three_seconds_more(self):
        wire = Fourteen(hangs=program.HOME * 0.5)
        done, person = play(wire, (6, "ahead", 8), (15, "end"))
        self.assertIn("It stands. Put it on the floor", person.text)
        self.assertEqual(self.gait(wire, 4, 6), 0)
        self.assertGreater(self.gait(wire, 7, 10.9), 40)
        self.assertGreater(self.gait(wire, 11.5, 11.95), 20)  # it treads for a second before it stands still, see `rest`
        self.assertEqual(self.gait(wire, 12.5, 15), 0)
        self.lies(wire)
        self.assertEqual(done.late, 0)

    def test_it_begins_where_the_joints_hang_and_goes_slowly(self):
        wire = Fourteen(hangs=np.zeros(14))
        play(wire, (8, "end"))
        self.assertLessEqual(rush(wire), math.degrees(duck.GENTLY) * 1.001)
        self.assertEqual({s.two(S.FORCE) for s in wire.shafts}, {1000})

    def test_the_line_goes_away(self):
        wire = Fourteen()
        done, person = play(wire, (4, "ahead", 5), (5, "gone"))
        self.assertIn("Nobody is at the keys any more. The duck lies down.", person.text)
        self.lies(wire)

    def test_the_battery(self):
        wire = Fourteen(at=[(5, lambda w: w.state.update(battery_low=True)), (8, lambda w: w.state.update(going_off=True))])
        done, person = play(wire, (4, "ahead", 20))
        self.assertIn("The battery is low", person.text)
        self.assertIn("The main board switches off in ten seconds", person.text)
        self.lies(wire)
        self.assertLess(wire.now(), 8 + 6)  # it has ten: one of treading, three to lie down, and four to spare

    def test_the_button_makes_all_joints_limp_and_firm_again(self):
        for chinese, word in ((False, "all joints are limp"), (True, "关节全软了")):
            wire = Fourteen(at=[(5, Fourteen.press), (7, lambda w: setattr(w.shafts[3], "encoder", w.shafts[3].encoder - 150)), (8, Fourteen.press)])
            done, person = play(wire, (4, "ahead", 9), (16, "end"), chinese=chinese)
            self.assertIn(word, person.text)
            self.assertLess(self.gait(wire, 5.5, 8), 12)  # goals stay where it hangs
            self.assertEqual(self.gait(wire, 8.5, 16), 0)  # a key that is still pressed does not make it walk on
            self.lies(wire)

    def test_a_board_that_is_silent_or_says_that_its_sensor_is_broken(self):
        wire = Fourteen(at=[(6, lambda w: setattr(w, "answers", False)), (7, lambda w: setattr(w, "answers", True))])
        done, person = play(wire, (4, "ahead", 6), (12, "end"))
        self.assertIn("The main board is silent. The duck stands.", person.text)
        self.assertNotIn("stays silent", person.text)
        self.assertEqual(self.gait(wire, 8, 12), 0)  # a second of treading, then back into its pose
        wire = Fourteen(at=[(6, lambda w: setattr(w, "answers", False))])
        self.assertIn("The main board stays silent. The duck lies down.", play(wire, (4, "ahead", 20))[1].text)
        self.lies(wire)
        wire = Fourteen(at=[(6, lambda w: w.state.update(sensor_bad=True))])
        self.assertIn("The sensor of the main board is broken. So it cannot walk and lies down.", play(wire, (4, "ahead", 20))[1].text)
        self.lies(wire)
        with self.assertRaises(S.Trouble):
            wire = Fourteen()
            wire.state.update(sensor_bad=True)
            play(wire)

    def test_it_waits_until_the_sensor_is_measured(self):
        wire = Fourteen(at=[(7, lambda w: w.state.update(sensor_unknown=False))])
        wire.state.update(sensor_unknown=True)
        done, person = play(wire, (3, "ahead", 6), (12, "end"))
        self.assertIn("do not touch it for three seconds", person.text)
        self.assertEqual(self.gait(wire, 3, 12), 0)

    def test_a_servo_that_falls_silent(self):
        wire = Fourteen(at=[(6, lambda w: setattr(w.shafts[8], "alive", False)), (6.06, lambda w: setattr(w.shafts[8], "alive", True))])
        done, person = play(wire, (4, "ahead", 9), (14, "end"))
        self.assertNotIn("No answer", person.text)  # two or three answers that are missing are no reason to stop
        self.assertGreater(self.gait(wire, 7, 9), 40)
        wire = Fourteen(at=[(6, lambda w: setattr(w.shafts[8], "alive", False))])
        done, person = play(wire, (4, "ahead", 20))
        self.assertIn("No answer from servo 9 right knee. The duck stands.", person.text)
        self.assertIn("Still no answer from servo 9 right knee. The duck lies down. Look at its cable.", person.text)

    def test_no_key_makes_it_walk_while_something_is_wrong(self):
        wire = Fourteen(at=[(6, lambda w: setattr(w, "answers", False)), (8.5, lambda w: setattr(w, "answers", True))])
        done, person = play(wire, (4, "ahead", 9), (14, "end"))
        self.assertEqual(person.text.count("The main board is silent. The duck stands."), 1)
        self.assertEqual(self.gait(wire, 8, 14), 0)

    def test_whoever_takes_over_goes_fast_only_where_it_walked(self):
        """It is killed in the middle of a step, or while somebody holds the duck and its joints are still far from their pose."""
        for hangs, fast in ((program.HOME + 0.2, True), (np.zeros(14), False)):
            wire = Fourteen(hangs=hangs)
            duck.lay_down(wire, wire)
            self.lies(wire)
            self.assertLessEqual(rush(wire), math.degrees(program.FASTEST if fast else duck.GENTLY) * 1.001)
            stood = next(t for t, s, goal, _ in wire.goals if s is wire.shafts[3] and goal == 2048 + round(program.HOME[program.ORDER[3]] / program.STEP))
            self.assertLess(stood, 0.08 if fast else 3)
        wire = Fourteen(hangs=program.LYING + 0.05)  # it was lying down already
        duck.lay_down(wire, wire)
        self.lies(wire)
        knees = [goal for _, s, goal, _ in wire.goals if s is wire.shafts[3]]
        self.assertLess(max(knees) - min(knees), 0.06 / program.STEP)

    def test_a_leg_without_supply(self):
        wire = Fourteen(at=[(6, lambda w: w.state.update(left_leg_dead=True)), (6.4, lambda w: w.state.update(left_leg_dead=False))])
        done, person = play(wire, (4, "ahead", 6), (12, "end"))
        self.assertIn("has lost its supply. The duck stands", person.text)
        self.assertNotIn("No supply", person.text)
        wire = Fourteen(at=[(6, lambda w: w.state.update(left_leg_dead=True))])
        self.assertIn("No supply: left leg. The duck lies down.", play(wire, (4, "ahead", 20))[1].text)

    def test_all_servos_fall_silent(self):
        wire = Fourteen(at=[(6, lambda w: [setattr(s, "alive", False) for s in w.shafts])])
        self.assertIn("Still no answer from all servos. The duck lies down. Is the main board on?", play(wire, (4, "ahead", 20))[1].text)

    def test_a_servo_that_falls_silent_while_it_takes_its_pose(self):
        wire = Fourteen(hangs=np.zeros(14), at=[(1, lambda w: setattr(w.shafts[8], "alive", False))])
        done, person = play(wire, (20, "end"))
        self.assertNotIn("It stands.", person.text)
        self.assertIn("Still no answer from servo 9 right knee. The duck lies down. Look at its cable.", person.text)

    def test_it_may_be_put_down_only_when_the_board_has_made_it_firm(self):
        said = []
        wire = Fourteen(at=[(6, Fourteen.press), (7, Fourteen.press)])
        says = mock.patch.object(S.Talk, "say", lambda talk, english, chinese: said.append((wire.now(), english)))
        with mock.patch.object(Person, "hear", lambda self, question: ""), says:
            play(wire, (12, "end"))
        first, again = (t for t, text in said if text.startswith("It stands."))
        self.assertGreater(first, 3)
        self.assertGreater(again, 7 + 3)

    def test_a_limb_on_its_way_and_one_that_does_not_let_go(self):
        """It lies on its right leg, whose joints are far from their goals: the board leads them there by itself, but it lets go when it is told to."""

        def soft(wire):
            wire.soft = dict.fromkeys(range(6, 11), False)
            for s in wire.shafts[5:10]:
                s.writes(S.GOAL, S.two(s.position() + 300, 15))
                s.turns = lambda seconds: None  # the floor is in their way

        wire = Fourteen()
        soft(wire)
        servos = S.Servos(wire)
        before = wire.now()
        servos.release(S.ALL)
        self.assertLess(wire.now() - before, 0.15)  # it has not to be told again
        self.assertEqual([s.reg[S.TORQUE] for s in wire.shafts], [0] * 14)
        wire = Fourteen(at=[(12.5, soft)])
        done, person = play(wire, (4, "ahead", 5), (10, "end"))
        self.assertTrue(person.text.endswith("The end. The joints are limp."))
        self.assertEqual([s.reg[S.TORQUE] for s in wire.shafts], [0] * 14)
        wire = Fourteen(at=[(12.5, lambda wire: setattr(wire, "deaf", range(6, 11)))])  # and one that never does
        done, person = play(wire, (4, "ahead", 5), (10, "end"))
        self.assertIn("The end. Servo 6, 7, 8, 9, 10 still holds. Press the button", person.text)

    def test_who_is_missing_is_told_before_anything_moves(self):
        wire = Fourteen()
        wire.shafts[11].alive = False
        with self.assertRaises(S.Trouble) as e:
            play(wire)
        self.assertIn("Servo 12 (head pitch) does not answer", str(e.exception))
        self.assertEqual([p for _, p in wire.log if p[4] != S.READ], [])

    def test_a_computer_that_is_late(self):
        wire = Fourteen(at=[(6, lambda w: setattr(w, "time", w.time + 0.02)), (7, lambda w: setattr(w, "time", w.time + 0.5))])
        done, person = play(wire, (4, "ahead", 7), (14, "end"))
        self.assertEqual(done.late, 2)
        self.assertAlmostEqual(done.worst, 0.5, delta=0.02)
        self.assertIn("The computer was busy for 0.5 s. The duck stands.", person.text)

    def test_try_moves_every_joint_alone_a_little_and_back(self):
        wire = Fourteen()
        person = Person("", *["y"] * 14, "", "")
        begins = [s.encoder for s in wire.shafts]
        most = []
        self.assertEqual(duck.tries(S.Servos(wire), person.talk), [])
        for n in S.ALL:  # the goals of this one, while the others were not told anything
            alone = [p for _, p in wire.log if p[4] == S.SYNC_WRITE and p[5] == S.GOAL and p[3] == 4 + 3 and p[7] == n]
            most.append(max(abs((p[8] | p[9] << 8) - begins[n - 1]) for p in alone))
        self.assertTrue(all(abs(m - duck.WIDE / S.STEP) <= 1 for m in most), most)
        self.assertLessEqual(rush(wire), S.SLOW * 1.001)
        self.assertEqual([s.reg[S.TORQUE] for s in wire.shafts], [0] * 14)
        self.assertEqual({s.two(S.FORCE) for s in wire.shafts}, {1000})
        person = Person("", *["y"] * 3, "n", "", "y", *["y"] * 9, "")
        self.assertEqual(duck.tries(S.Servos(Fourteen()), person.talk), [4])
        self.assertIn("Not right: 4. Do not let it walk yet.", person.text)


class Killed(BaseException):
    pass


def killed(body):
    raise Killed


STOPS = {
    "the line goes away": lambda b: None,
    "the computer was busy": lambda b: b.sleep(0.15),
    "the board is silent": lambda b: setattr(b, "answers", False),
    "a knee is silent": lambda b: setattr(b.shafts[3], "mute", True),
    "an ankle is silent": lambda b: setattr(b.shafts[9], "mute", True),
    "it is killed": killed,
}


def stopped(name, key, later):
    """The duck walks for two seconds by this key, and so many seconds later something stops it. (how many degrees it leaned from the moment at which it was put down
    until it lies down, the body in the end)."""
    does, when, leaned, lies = STOPS[name], 6 + later, [], duck.Careful.lie_down
    body = Body(at=[(3.5, Body.put_down), (when, does)])
    with mock.patch.object(duck.Careful, "lie_down", lambda program, *a: (leaned.append(body.leans), lies(program, *a))):
        with contextlib.suppress(Killed):
            play(body, (4, key, when), (when, "gone") if name == "the line goes away" else (when + 3, "end"))
        if does is killed:
            duck.lay_down(body, body)
    body.sleep(1)
    return leaned[0] if leaned else math.inf, body


@unittest.skipUnless(mujoco, "no mujoco: nobody has looked whether it falls")
class TheDuckWithItsBody(unittest.TestCase):
    def test_a_full_battery_pulls_no_harder(self):
        """Told of its battery the program gets the torque out of the servos that it wants, whatever they are supplied with."""
        off = np.full(14, 0.02)
        for volts in (9.6, 11.1, 12.6):
            body = Body(volts=volts)
            p = program.Program(None, None, None, battery=lambda: volts)  # noqa: B023
            p.weigh()
            goals = p.joints.goals(program.HOME + off, program.HOME, np.zeros(14))
            pull = (goals - program.HOME) / program.STEP // 1 * program.STEP * p.joints.GAIN * body.motor.of["gain"] * volts * body.motor.of["kt"] / body.motor.of["ohms"]
            wanted = p.joints.WANT * off + p.joints.RUB * np.tanh(p.joints.WANT * off / 0.3)
            np.testing.assert_allclose(pull, wanted, atol=0.04)  # a step of the encoder

    def test_it_reckons_with_the_mean_of_its_battery(self):
        """It sags by half a volt with each step of 0.54 s, and is asked every 20 ms."""
        said = iter(12.0 - 0.5 * (i % 27 < 9) for i in range(1000))
        p = program.Program(None, None, None, battery=lambda: next(said))
        for _ in range(900):
            p.weigh()
        self.assertAlmostEqual(p.volts, 12.0 - 0.5 / 3, delta=0.05)
        alone = program.Program(None, None, None)
        alone.weigh()
        self.assertEqual(alone.joints.stiff, program.Joints(11.1).stiff)
        self.assertEqual(program.Joints(0.0).stiff, program.Joints(9.0).stiff)

    def test_it_leans_no_more_on_a_full_battery(self):
        import walk

        links = json.loads((ROOT / "plan/duck/walk/links.json").read_text())
        network = program.Network(ROOT / "plan/duck/walk/BEST_WALK_ONNX.onnx")

        def leans(volts, reckons):
            most = []
            for ahead in (0.14, 0.145, 0.15, 0.155, 0.16, 0.165, 0.17):
                motor = walk.Servos(volts=volts, joints=program.Joints(reckons))
                model = mujoco.MjModel.from_xml_string(motor.body(links, "a"))
                most.append(walk.walk(model, network, motor, ahead, seconds=7.0, straight=2.0)["worst"])
            return np.mean(most)

        usual = leans(11.1, 11.1)
        self.assertGreater(leans(12.3, 11.1), 1.15 * usual)  # what it did before it was told
        self.assertLess(leans(12.3, 12.3), 1.1 * usual)

    def test_the_words_of_try_are_true(self):
        """Each joint of the standing duck goes a little further, and MuJoCo says where toes, foot, bill and crown go. Axes: x ahead, y to the left of the duck, z
        up."""
        body = Body()
        d = body.data

        def places():
            toes = {side: d.body(side + "_foot").xpos + d.body(side + "_foot").xmat.reshape(3, 3) @ [0.06, 0, -0.03] for side in ("left", "right")}
            heel = {side: d.body(side + "_foot").xpos + d.body(side + "_foot").xmat.reshape(3, 3) @ [-0.03, 0, -0.03] for side in ("left", "right")}
            head = d.body("head")
            crown, bill = (head.xpos + head.xmat.reshape(3, 3) @ v for v in ([0, 0, 0.06], [0.1, 0, 0]))
            hip = {side: d.body(side + "_thigh").xpos.copy() for side in ("left", "right")}
            return toes, heel, crown, bill, hip

        toes, heel, crown, bill, hip = places()
        for s in S.ALL:
            j = program.ORDER[s - 1]
            d.qpos[body.q] = program.HOME
            d.qpos[body.q[j]] += 0.1
            mujoco.mj_forward(body.model, d)
            toes2, heel2, crown2, bill2, hip2 = places()
            side = "left" if s < 6 else "right"
            out = 1 if side == "left" else -1
            words = duck.WAYS[s][0]
            foot = (toes2[side] + heel2[side] - toes[side] - heel[side]) / 2
            seen = {
                "outward": lambda: out * ((toes2[side] - heel2[side])[1] - (toes[side] - heel[side])[1] if "toes" in words else foot[1]) > 0.002,
                "inward": lambda: out * ((toes2[side] - heel2[side])[1] - (toes[side] - heel[side])[1] if "toes" in words else foot[1]) < -0.002,
                "swings ahead": lambda: foot[0] > 0.005,
                "swings back": lambda: foot[0] < -0.005,
                "bends": lambda: np.linalg.norm(heel2[side] - hip2[side]) < np.linalg.norm(heel[side] - hip[side]) - 0.001,
                "toes of the left foot go up": lambda: (toes2[side] - heel2[side])[2] > (toes[side] - heel[side])[2] + 0.002,
                "toes of the right foot go up": lambda: (toes2[side] - heel2[side])[2] > (toes[side] - heel[side])[2] + 0.002,
                "leans back": lambda: crown2[0] < crown[0] - 0.005,
                "bill goes up": lambda: bill2[2] > bill[2] + 0.005,
                "turns to its left": lambda: bill2[1] > bill[1] + 0.005,
                "tilts to its left": lambda: crown2[1] > crown[1] + 0.003,
            }
            hits = [check for word, check in seen.items() if word in words]
            self.assertEqual(len(hits), 1, words)
            self.assertTrue(hits[0](), words)
        opposite = {"outward": "inward", "inward": "outward", "ahead": "back", "back": "ahead", "bends": "stretches", "up": "down", "left": "right", "right": "left"}
        for more, less, *_ in duck.WAYS.values():
            changed = [(a, b) for a, b in zip(more.replace(", to the other leg", "").split(), less.replace(", to the other leg", "").split()) if a != b]
            self.assertEqual([b for _, b in changed], [opposite[a] for a, _ in changed], more)
            self.assertEqual(len(changed), 1)

    def test_it_stands_walks_turns_stops_and_lies_down(self):
        body = Body(at=[(4, Body.put_down)])
        marks = {}
        for name, second in dict(put=5.5, walked=12.5, turned=20, rests=22).items():
            body.at.append((second, lambda w, n=name: marks.update({n: (w.lean(), w.leans, w.data.qpos[:7].copy())})))
        done, person = play(body, (6, "ahead", 9.5), (13.5, "left", 16.5), (22, "end"))
        self.assertGreater(marks["walked"][2][0] - marks["put"][2][0], 0.25)
        self.assertLess(marks["rests"][1], 15)
        self.assertLess(marks["rests"][0], 3)
        body.fastest = 0.0
        body.sleep(1.5)
        self.assertGreater(body.lean(), 60)  # it lies on its breast
        self.assertLess(body.fastest, 60)  # degrees a second: nothing falls when the joints let go

    def test_whatever_stops_it_in_the_middle_of_a_step_it_does_not_fall(self):
        """Out of two moments of a step each. With NIHILO_LONG=1 out of 18, one every 30 ms, the whole of it, and that ahead, left and right: 324 stops, half an hour."""
        keys = "ahead", "left", "right"
        jobs = [(name, keys[(i + m) % 3], m * 0.27) for i, name in enumerate(STOPS) for m in range(2)]
        if os.environ.get("NIHILO_LONG"):
            jobs = [(name, key, m * 0.03) for name in STOPS for key in keys for m in range(18)]
        for job in jobs:
            with self.subTest(job):
                leaned, body = stopped(*job)
                self.assertLess(leaned, 20)
                self.assertLess(body.up()[0], -0.7)  # on its breast
                self.assertEqual([s.reg[S.TORQUE] for s in body.shafts], [0] * 14)

    def test_errors_py_turns_the_joints_and_changes_nothing_else(self):
        import errors
        import walk

        links, wrong = json.loads((ROOT / "plan/duck/walk/links.json").read_text()), np.linspace(-5, 5, 14)
        motor = walk.Servos(volts=errors.VOLTS, joints=program.Joints())
        plain = mujoco.MjModel.from_xml_string(motor.body(links, "c"))
        walked = walk.walk(plain, program.Network(NETWORK), motor, 0.1, 0.0, 0.0, 8.0, straight=2.0)
        self.assertEqual(errors.one((0, False, 0, 0.1, 0.0))[1:3], (walked["fell"], walked["moved"][0]))
        places = []
        for model, reads in ((plain, program.HOME + np.radians(wrong)), (errors.model(wrong), program.HOME)):
            d = mujoco.MjData(model)
            d.qpos[[model.joint(n).qposadr[0] for n in program.JOINTS]] = reads
            mujoco.mj_forward(model, d)
            places.append(d.xmat.copy())
        np.testing.assert_allclose(places[0], places[1], atol=1e-12)

    def test_the_floor_puts_the_legs_right(self):
        wrong = {1: 1.5, 2: -2, 3: 3, 4: 2, 5: 1.5, 6: 1, 7: 2, 8: 2, 9: -2, 10: -1, 12: 4}
        body = Body(wrong=wrong)
        left, right = lambda: setattr(body, "flat", "left"), lambda: setattr(body, "flat", "right")
        twice = [left, right, left, right]
        code, person = run(body, "trim", "", *twice, "y", "", *twice, "", senses=body.senses)
        self.assertEqual(code, 0, person.text)
        self.assertIn("left foot +6.", person.text)
        self.assertIn("right foot -5.", person.text)
        # What the servos say now against what is true.
        says = {s: (shaft.position() - 2048) * S.STEP for s, shaft in zip(S.ALL, body.shafts)}
        true = {s: math.degrees(body.data.qpos[body.q[program.ORDER[s - 1]]]) for s in S.ALL}
        off = {s: true[s] - says[s] for s in S.ALL}
        self.assertAlmostEqual(off[3] + off[4] + off[5], 0, delta=0.5)
        self.assertAlmostEqual(-off[8] + off[9] + off[10], 0, delta=0.5)
        for s in (1, 2, 6, 7, 12):
            self.assertAlmostEqual(off[s], wrong[s], delta=0.1)  # nobody has touched those
        self.assertEqual([s.kept[S.LOCK] for s in body.shafts], [1] * 14)


def at_a_terminal():
    """As a shell starts a program for a person: the terminal is its own, and Ctrl and C reach it. Whoever runs these tests in the background may ignore them, and a child
    would do the same."""
    fcntl.ioctl(0, termios.TIOCSCTTY, 0)
    signal.signal(signal.SIGINT, signal.SIG_DFL)


class OnARealPort(unittest.TestCase):
    """The programs as they are started, with a real clock, on pseudo terminals: one for the servos, one for the screen and the keys. The board answers through a
    module that takes the place of spidev."""

    SPIDEV = """import struct, sys
from pathlib import Path

class SpiDev:
    count = 0
    def open(self, *_): pass
    def xfer2(self, _):
        from duck_senses import crc
        SpiDev.count = (SpiDev.count + 1) % 256
        frame = b"\\xd5\\x0c" + struct.pack("<3h3h2h4B", 0, 0, 16384, 0, 0, 0, 0, 0, 167, int(Path(__file__).with_name("state").read_text()), SpiDev.count, 0)
        return list(frame + struct.pack("<H", crc(frame)))
"""

    def setUp(self):
        self.place = tempfile.TemporaryDirectory()
        self.addCleanup(self.place.cleanup)
        Path(self.place.name, "spidev.py").write_text(self.SPIDEV)
        self.state(0)
        self.wire = Fourteen(hangs=program.HOME * 0.8)
        self.near_end, far = pty.openpty()
        tty.setraw(far)
        self.name = os.ttyname(far)
        self.far = far
        self.stop = False
        self.thread = threading.Thread(target=self.serve, daemon=True)
        self.thread.start()
        self.addCleanup(self.end)

    def state(self, bits):
        Path(self.place.name, "state").write_text(str(bits))

    def serve(self):
        os.set_blocking(self.near_end, False)
        before = time.monotonic()
        while not self.stop:
            time.sleep(0.0005)
            with contextlib.suppress(BlockingIOError):
                self.wire.write(os.read(self.near_end, 4096))
            now = time.monotonic()
            self.wire.sleep(now - before)
            before = now
            if said := self.wire.read():
                os.write(self.near_end, said)

    def end(self):
        self.stop = True
        self.thread.join()
        os.close(self.near_end)
        os.close(self.far)

    def start(self, *what):
        keys, screen = pty.openpty()
        env = {**os.environ, "PYTHONPATH": self.place.name}
        command = [sys.executable, str(HERE / "duck.py"), *what, "--port", self.name]
        process = subprocess.Popen(command, stdin=screen, stdout=screen, stderr=screen, env=env, start_new_session=True, preexec_fn=at_a_terminal)
        os.close(screen)
        self.addCleanup(process.wait)
        self.addCleanup(process.kill)
        self.keys, self.said = keys, ""
        return process

    def until(self, words, seconds=20):
        end = time.monotonic() + seconds
        os.set_blocking(self.keys, False)
        while words not in self.said:
            self.assertLess(time.monotonic(), end, f"it does not say `{words}` but:\n{self.said}")
            time.sleep(0.01)
            with contextlib.suppress(BlockingIOError, OSError):
                self.said += os.read(self.keys, 4096).decode()

    def walks(self):
        """Up to the moment at which it walks."""
        process = self.start("walk")
        self.until("Enter: it slowly takes its pose.")
        os.write(self.keys, b"\n")
        self.until("It stands.")
        os.write(self.keys, b"w")
        self.until("walks")
        time.sleep(0.5)
        return process

    def lies(self, seconds=8):
        end = time.monotonic() + seconds
        down = [2048 + round(program.LYING[j] / program.STEP) for j in program.ORDER]
        while [s.two(S.GOAL) for s in self.wire.shafts] != down or any(s.reg[S.TORQUE] for s in self.wire.shafts):
            self.assertLess(time.monotonic(), end, "it does not lie down")
            time.sleep(0.02)

    def test_it_walks_and_ends_with_a_key(self):
        process = self.walks()
        second = subprocess.run([sys.executable, str(HERE / "servos.py"), "look", "--port", self.name], capture_output=True, text=True, timeout=30)
        self.assertEqual(second.returncode, 1)
        self.assertIn("Is another program using it?", second.stdout)
        os.write(self.keys, b"\x1b[C")
        self.until("turns")
        os.write(self.keys, b"q")
        self.until("The end. The joints are limp.")
        self.assertEqual(process.wait(5), 0)
        self.lies(0.1)

    def test_whatever_ends_it_the_duck_lies_down(self):
        for how in ("kill -9", "kill", "the line"):
            with self.subTest(how):
                process = self.walks()
                if how == "the line":
                    os.close(self.keys)
                else:
                    process.send_signal(signal.SIGKILL if how == "kill -9" else signal.SIGTERM)
                self.lies()
                process.wait(5)
                time.sleep(0.6)

    def test_try_and_somebody_who_stops_it(self):
        process = self.start("try")
        self.until("All fourteen are there, and nothing is wrong.")
        self.until("Enter: go.")
        os.write(self.keys, b"\n")
        self.until("1, left hip yaw: now the toes of the left foot turn")
        self.until("Was it so?")
        os.write(self.keys, b"y\n")
        self.until("2, left hip roll: now")
        os.write(self.keys, b"\x03")
        self.until("Stopped. The joints stay as they are: hold the duck and press the button on its back.")
        self.assertEqual(process.wait(5), 1)

    def test_who_is_a_little_late_does_not_wait(self):
        for clock in (S.Cable, self.wire):
            before = clock.now()
            clock.sleep(-0.002)
            self.assertLess(clock.now() - before, 0.001)

    def test_what_is_missing_is_said_in_a_sentence(self):
        off = "class SpiDev:\n    def open(self, *_): raise FileNotFoundError(2, 'No such file or directory')\n"
        for text, says in (("raise ImportError", "Python has no spidev here."), (off, "SPI is off")):
            Path(self.place.name, "spidev.py").write_text(text)
            self.start("walk")
            self.until(says)
            self.assertNotIn("Traceback", self.said)
        with mock.patch.dict(sys.modules, {"serial": None}), self.assertRaises(S.Trouble) as e:
            S.Cable(self.name)
        self.assertIn("pip install pyserial", str(e.exception))

    def test_look_at_the_pseudo_terminal(self):
        out = subprocess.run([sys.executable, str(HERE / "servos.py"), "look", "--port", self.name, "--zh"], capture_output=True, text=True, timeout=30)
        self.assertIn("十四个都在", out.stdout + out.stderr)


# ---------------------------------------------------------------- 4. the whole duck

class Whole:
    """`Cable`, clock and `Senses` of the duck in examples/duck, whose servos, board, bodies and floor Nihilo simulates; examples/duck/computer/walk.py lets its
    sensor feel what the trunk does. Until it is let go all joints are held where they stand."""

    LINE = re.compile(rb"up=(-?\d+),(-?\d+),(-?\d+) turn=(-?[\d.]+),(-?[\d.]+),(-?[\d.]+) battery=([\d.]+) state=(\d+) n=(\d+)\r\n")
    STATE = dict(limp=4, battery_low=8, going_off=16, left_leg_dead=32, right_leg_dead=64, neck_dead=128)

    def __init__(self, project):
        spec = importlib.util.spec_from_file_location("played", ROOT / "examples/duck/computer/walk.py")
        played = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(played)
        whole, self.said, self.owed, self.leans, self.at = self, b"", 0.0, 0.0, []

        class Player(played.Duck):
            def hears(self, said):
                whole.said = (whole.said + said)[-2000:]
                super().hears(said)
                whole.leans = max(whole.leans, self.lean())

        self.duck = Player(Simulation(project, NIHILO), "board/zero", played.ON, played.PRESSES, True, False)
        self.write, self.read = self.duck.write, self.duck.read
        self.senses = types.SimpleNamespace(read=self.feels)

    def speed(self, baud):
        assert baud == 1000000

    def now(self):
        return self.duck.ms / 1000

    def sleep(self, seconds):
        self.owed += max(0.0, seconds) * 1000  # it goes by whole milliseconds
        ms = int(self.owed + 1e-6)
        self.owed -= ms
        self.duck.go(ms)
        while self.at and self.at[0][0] <= self.now():
            self.at.pop(0)[1]()

    def press(self):
        """The button on the back, for a tenth of a second."""
        self.duck.later += [(self.duck.ms + 1, "board/button.pressed", 1), (self.duck.ms + 101, "board/button.pressed", 0)]

    def feels(self):
        """What duck_senses.py would say: the computer in the simulation has asked the board over the same wires and written it down."""
        lines = self.LINE.findall(self.said)
        if not lines:
            raise OSError("the belly board does not answer")
        v = [float(x) for x in lines[-1]]
        return {
            "up": [x / 16384 for x in v[:3]], "turning": v[3:6], "battery": v[6], "count": int(v[8]),
            "sensor_unknown": not self.duck.measured, "sensor_bad": self.duck.bad, "level_unknown": True,
            **{name: bool(int(v[7]) & bit) for name, bit in self.STATE.items()},
        }  # fmt: skip

    def places(self):
        return np.array(self.duck.now["base"]["at"])


@unittest.skipUnless(os.environ.get("NIHILO_DUCK") and NIHILO and Simulation, "NIHILO_DUCK=1 plays the whole duck, many minutes long")
class TheWholeDuckOfNihilo(unittest.TestCase):
    def setUp(self):
        place = tempfile.TemporaryDirectory()
        self.addCleanup(place.cleanup)
        project = Path(place.name, "duck")  # a simulation writes beside its source
        shutil.copytree(ROOT / "examples/duck", project, ignore=shutil.ignore_patterns("build", "nihilo.lock"))
        self.whole = Whole(project)
        self.addCleanup(self.whole.duck.simulation.close)
        while not self.whole.duck.measured:
            self.assertLess(self.whole.now(), 8)
            self.whole.sleep(0.05)

    def walk(self, keys, things):
        """`duck.walk`. When it stands for the first time nobody holds its joints any more; `keys` are pressed and `things` done so many seconds after that."""
        whole, person, pressed = self.whole, Person(""), Press(self.whole)
        said, stood = person.talk.tell, []

        def tell(text):
            said(text)
            print(f"{whole.now():7.2f} s  {text}", file=sys.stderr)  # it takes so long that one wants to see that it goes on
            if text.startswith("It stands.") and not stood:
                stood.append(whole.now())
                whole.duck.hold(False)
                pressed.when = [(whole.now() + t, key) for t, key in keys]
                whole.at = [(whole.now() + t, thing) for t, thing in things]

        person.talk.tell, person.talk.status = tell, lambda duck: None
        return duck.walk(whole, whole.senses, pressed, whole, person.talk, program.Network(NETWORK), watch=False), person

    def test_it_walks_turns_stands_and_lies_down_and_the_board_lets_look_and_trim_through(self):
        whole, marks = self.whole, {}
        code, person = run(whole, "look")
        self.assertEqual(code, 0, person.text)

        def mark(name):
            return lambda: marks.update({name: (np.array(whole.duck.now["base"]["at"]), whole.duck.round, whole.leans)})

        keys = [(1 + i / 10, "ahead") for i in range(16)] + [(6.5, "left"), (8.5, "stop"), (10.5, "end")]
        done, person = self.walk(keys, [(1, mark("put down")), (5.5, mark("walked")), (6.5, mark("rested")), (8.5, mark("turned")), (10.4, mark("stood"))])
        ahead, turned, leans = marks["walked"][0][0] - marks["put down"][0][0], marks["turned"][1] - marks["rested"][1], marks["stood"][2]
        told = f"{ahead:.2f} m ahead in 4.5 s, turned {turned:.0f} degrees in 2 s, leaned {leans:.1f} at most, late {done.late}, lies at {whole.duck.lean():.0f}"
        print(told, file=sys.stderr)
        self.assertEqual(done.late, 0)
        self.assertGreater(ahead, 0.15)
        self.assertGreater(turned, 20)
        self.assertLess(leans, 20)
        self.assertGreater(whole.duck.lean(), 60)  # on its breast
        # What `servos.py trim` does to the servos, through the board; only the hand that holds the duck is missing.
        servos = S.Servos(whole)

        def wrong(s):
            """What it says less what is true, for limp joints sink a little under the duck that lies on them."""
            return servos.position(s) - math.degrees(whole.duck.now["joints"][program.NAMES[s - 1]]["angle"]) / S.STEP

        for s in (3, 14):
            before = wrong(s)
            servos.shift(s, 11)
            self.assertAlmostEqual(wrong(s), before + 11, delta=2)
            self.assertEqual(servos.offset(s), -11)
        servos.hold(S.ALL, S.FIRM)
        servos.glide({s: servos.goals[s] + 30 for s in S.ALL})
        servos.release(S.ALL)
        self.assertEqual([servos.read(s, S.TORQUE)[0] for s in S.ALL], [0] * 14)

    def test_somebody_presses_the_button_while_it_walks(self):
        whole, limp = self.whole, []
        keys = [(1 + i / 10, "ahead") for i in range(50)] + [(10, "end")]
        done, person = self.walk(keys, [(3, whole.press), (4, lambda: limp.append(whole.feels()["limp"])), (5, whole.press)])
        self.assertEqual(limp, [True])
        self.assertIn("all joints are limp", person.text)
        self.assertIn("It takes its pose again.", person.text)
        self.assertIn("The duck lies down.", person.text)
        self.assertFalse(whole.feels()["limp"])
        servos = S.Servos(whole)
        self.assertEqual([servos.read(s, S.TORQUE)[0] for s in S.ALL], [0] * 14)


if __name__ == "__main__":
    unittest.main()
