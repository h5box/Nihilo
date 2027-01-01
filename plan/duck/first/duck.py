#!/usr/bin/env python3
"""The duck on its own computer, a Raspberry Pi Zero 2 W.

    python3 duck.py try      every joint alone, a little: you see whether it is the right one and goes the right way
    python3 duck.py walk     it takes its pose in your hands, stands on the floor and walks by the keys
    --zh: speaks Chinese     --port NAME: another serial port than /dev/serial0

Beside this file lie servos.py, program.py, BEST_WALK_ONNX.onnx and duck_senses.py; in the repository they are found where they are. Needs numpy, pyserial and
spidev.

It walks only while somebody presses keys: three seconds after the last one it stands. Whatever goes wrong - the button, the battery, the sensor, a servo, the
keyboard, the line, a signal - it stands or lies down. A second process waits beside it: if the first one is killed, that one lays the duck down. README.md says how
to use it."""
import argparse, gc, math, os, select, signal, sys

os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")  # four threads for a small network would wait for one another
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "../walk"), os.path.join(HERE, "../../../examples/duck/board/pi")]
import numpy as np  # noqa: E402
from program import FASTEST, HOME, LYING, ORDER, POSITION, SERVOS, SYNC_READ, TICK, Network, Program, found  # noqa: E402
from servos import ALL, EVERYBODY, FORCE, JOINTS, MIDDLE, STATE, STEP, SYNC_WRITE, TORQUE, WRITE, Cable, Servos, Talk, Trouble, look, main_board, packet  # noqa: E402

AHEAD, TURN = 0.1, 0.6  # m/s and rad/s: with these it was tried in the simulator
LASTS = 3.0  # s that one press of a key lasts
FIRM = 3.0  # s until it may be put down: the main board lets joints that were limp take hold over two seconds
CALM = 1.0  # s of treading on the spot between walking and standing still, see `rest`
GENTLY = math.radians(45)  # rad/s, the fastest that a goal moves while it does not walk
LATE = 0.004  # s behind the clock that count as late
STUMBLE = 0.1  # s: so late, or so long without an answer, and it does not go on walking
PATIENT = 1.0  # s of that, and it lies down
FALLEN = 50  # degrees
STRIDE = math.radians(30)  # as far as a joint may be from the pose in which it stands and still count as walking: 17 degrees were the most in the simulator
TRY = 350  # of 1000 of its force, for a joint that is tried
WIDE = 8  # degrees that it moves then

# What one sees when the count of a joint grows, and when it falls. From the axes in ../frame/frame.json; left and right are those of the duck.
WAYS = {
    1: ("the toes of the left foot turn outward", "the toes of the left foot turn inward", "左脚脚尖向外转", "左脚脚尖向里转"),
    2: ("the left leg swings inward, to the other leg", "the left leg swings outward", "左腿向里摆，靠近另一条腿", "左腿向外摆"),
    3: ("the left leg swings ahead", "the left leg swings back", "左腿向前摆", "左腿向后摆"),
    4: ("the left knee bends", "the left knee stretches", "左膝弯起来", "左膝伸直一点"),
    5: ("the toes of the left foot go up", "the toes of the left foot go down", "左脚脚尖抬起", "左脚脚尖放下"),
    6: ("the toes of the right foot turn inward", "the toes of the right foot turn outward", "右脚脚尖向里转", "右脚脚尖向外转"),
    7: ("the right leg swings outward", "the right leg swings inward, to the other leg", "右腿向外摆", "右腿向里摆，靠近另一条腿"),
    8: ("the right leg swings back", "the right leg swings ahead", "右腿向后摆", "右腿向前摆"),
    9: ("the right knee bends", "the right knee stretches", "右膝弯起来", "右膝伸直一点"),
    10: ("the toes of the right foot go up", "the toes of the right foot go down", "右脚脚尖抬起", "右脚脚尖放下"),
    11: ("the neck leans back", "the neck leans ahead", "脖子向后仰", "脖子向前倾"),
    12: ("the bill goes up", "the bill goes down", "嘴巴抬起", "嘴巴低下"),
    13: ("the head turns to its left", "the head turns to its right", "头向它自己的左边转", "头向它自己的右边转"),
    14: ("the head tilts to its left", "the head tilts to its right", "头向它自己的左边歪", "头向它自己的右边歪"),
}


class Board:
    """What the main board tells about itself and the body, without ever stopping the walk: whether it is silent for too long somebody else judges."""

    def __init__(self, senses, clock):
        self.senses, self.clock, self.said, self.asked, self.heard = senses, clock, None, 0.0, -math.inf

    def look(self):
        self.asked = self.clock.now()
        try:
            said = self.senses.read()
        except OSError:
            return
        if self.said is None or said["count"] != self.said["count"]:  # an old answer comes again while the board is silent
            self.heard = self.asked
        self.said = said

    def silent(self):
        """s, up to the last question: while the computer was busy the board has not been asked."""
        return self.asked - self.heard

    def feel(self):
        self.look()
        return np.radians(self.said["turning"]), np.array(self.said["up"])

    def lean(self):
        return math.degrees(math.acos(max(-1.0, min(1.0, self.said["up"][2] / (np.linalg.norm(self.said["up"]) or 1)))))

    def __getitem__(self, name):
        return self.said[name]


class Careful(Program):
    """`Program`, which begins where the joints are, moves gently while it does not walk, and knows how long each servo has been silent."""

    def __init__(self, port, feel, network, starts, battery=None):
        super().__init__(port, feel, network, battery=battery)
        self.sent, self.quiet, self.hurries = np.array(starts, float), dict.fromkeys(SERVOS, 0.0), False

    def say(self, goal):
        if self.wish is None:
            most = (FASTEST if self.hurries else GENTLY) * TICK
            goal = np.clip(goal, self.sent - most, self.sent + most)
            self.hurries &= not np.allclose(goal, HOME)
        self.sent = np.array(goal)
        super().say(goal)

    def listen(self, heard):
        super().listen(heard)
        for s in SERVOS:
            self.quiet[s] = 0.0 if found(heard, s, 4) is not None else self.quiet[s] + TICK

    def stands(self):
        """It has come to the pose in which it stands."""
        return self.wish is None and self.pose is HOME and np.allclose(self.sent, HOME) and np.abs(self.angles - HOME).max() < math.radians(7)

    def let_go(self):
        self.port.write(packet(EVERYBODY, SYNC_WRITE, [TORQUE, 1] + [x for s in SERVOS for x in (s, 0)]))


def angles_of(servos):
    """Where all joints are, rad, in the order of the network."""
    angles = HOME.copy()
    for s, j in zip(SERVOS, ORDER):
        angles[j] = math.radians((servos.position(s) - MIDDLE) * STEP)
    return angles


class Duck:
    """From the pose in somebody's hands to the last second: what it does when, by the keys and by what goes wrong. `keys.read()` hands back what has been pressed,
    `keys.gone` is set when nobody can press any more."""

    def __init__(self, program, board, keys, clock, talk):
        self.program, self.board, self.keys, self.clock, self.talk = program, board, keys, clock, talk
        self.wants, self.until, self.calm = None, -math.inf, None  # where to, how long yet, and since when it treads on the spot to come to rest
        self.ready = self.leaving = self.lying = self.over = self.limp = self.fault = self.warned = self.asked = False
        self.since = clock.now()  # when its joints began to take hold
        self.early = -math.inf  # when a key was pressed last that did not count, for the duck was in somebody's hands
        self.dead, self.down, self.said = None, None, -math.inf  # since when a limb has no supply; when it lay; last line about how it is
        self.ticks = self.late = 0
        self.worst = 0.0

    # ---- what it can do

    def rest(self, english=None, chinese=None, blind=False):
        """No step more. It treads on the spot for a second, so that both feet come down, and then stands still. `blind`: the network does not know how the body or a joint
        stands. Then it does not tread but goes back into the pose in which it stands, as fast as it walks. Slower than that, or treading blindly, it fell at some
        moments of a step."""
        if self.wants or (blind and self.calm is not None):
            if english:
                self.talk.say(english, chinese)
            self.wants, self.calm, self.program.wish = None, self.clock.now(), (0.0, 0.0, 0.0)
            if blind:
                self.calm, self.program.wish, self.program.hurries = None, None, True

    def leave(self, english, chinese, blind=False):
        """Comes to rest, lies down and lets go, for good."""
        if not self.leaving:
            self.talk.say(english, chinese)
            self.leaving, self.over = True, self.limp or self.board["limp"]  # limp: there is nothing left to lay down
            self.rest(blind=blind)

    def lies_down(self, now):
        program = self.program
        if self.board["limp"]:
            self.over = True
        elif not self.lying:
            if program.wish is None and np.allclose(program.sent, HOME):
                self.lying = True
                program.lie_down()
        elif program.lies() and np.allclose(program.sent, program.pose):
            self.down = self.down or now
            if now - self.down > 0.5:
                program.let_go()
                self.over = True

    # ---- what happens

    def mind(self):
        """Called every 10 ms, in the time in which `Program` waits for answers anyway."""
        now, program, board = self.clock.now(), self.program, self.board
        if program.wish is None:
            board.look()
        pressed = self.keys.read()
        if self.calm is not None and now - self.calm > CALM:
            self.calm, program.wish = None, None
        if self.leaving:
            return self.lies_down(now)
        if self.keys.gone:
            return self.leave("Nobody is at the keys any more. The duck lies down.", "键盘断开了，鸭子趴下。")
        if board["going_off"]:
            return self.leave("The main board switches off in ten seconds. The duck lies down.", "主板十秒以后关机，鸭子趴下。")
        if board["limp"]:
            if not self.limp:
                self.limp, self.ready, self.wants, self.calm, program.wish, program.hurries = True, False, None, None, None, False
                self.talk.say(
                    "Somebody has pressed the button: all joints are limp. Take the duck by its body and press the button once more.",
                    "按了按钮，关节全软了。用手拿住鸭子的身体，再按一下按钮。",
                )
            program.sent = program.angles.copy()  # when it takes hold again it begins where it is
        elif self.limp:
            self.limp, self.since = False, now
            self.talk.say("It takes its pose again.", "它重新摆好姿势。")
        self.fault = self.look_for_faults(now)
        if self.leaving or self.over:
            return
        firm = not self.limp and now - self.since > FIRM and program.stands()
        if not self.ready and firm and not board["sensor_unknown"]:
            self.ready = True
            self.talk.say(
                "It stands. Put it on the floor and take your hands off.\n"
                "  w or arrow up: ahead    a, d or arrows: turn    space: stand    q: lie down and end\n"
                "Hold the key, or press it again and again: three seconds after the last press it stands.",
                "站好了。把它放在地上，松手。\n"
                "  w 或上箭头：向前走    a、d 或左右箭头：转弯    空格：站住    q：趴下，结束\n按住不放，或者一下一下地按：最后一下过三秒，它自己站住。",
            )
        elif not self.ready and not self.asked and firm:
            self.asked = True
            self.talk.say(
                "Put it on the floor, and do not touch it for three seconds: the board measures its sensor. It beeps once, high.",
                "把它放在地上，三秒钟不要碰它：主板在测自己的芯片。测好了会响一声短短的高音。",
            )
        self.obey(pressed, now)
        if board["battery_low"] and not self.warned:
            self.warned = True
            self.talk.say("The battery is low. It walks for about a quarter of an hour yet, then it lies down by itself.", "快没电了。大约还能走一刻钟，然后它自己趴下。")
        if now - self.said > 1:
            self.said = now
            self.talk.status(self)

    def obey(self, pressed, now):
        for key in pressed:
            if key == "end":
                return self.leave("The duck lies down.", "鸭子趴下。")
            if key == "stop":
                self.rest()
            elif not self.ready or self.fault or now - self.early < 1:
                self.early = now  # who holds a key since then has to let go of it first
            else:
                self.wants, self.until, self.calm = {"ahead": (AHEAD, 0.0, 0.0), "left": (0.0, 0.0, TURN), "right": (0.0, 0.0, -TURN)}[key], now + LASTS, None
                self.program.wish = self.wants
        if self.wants and now > self.until:
            self.rest()

    def look_for_faults(self, now):
        """Whether anything is wrong with which it must not walk."""
        program, board, fault = self.program, self.board, False
        if board.silent() > STUMBLE:
            fault = True
            self.rest("The main board is silent. The duck stands.", "主板没有回答，鸭子站住。", blind=True)
            if board.silent() > 3:
                self.leave("The main board stays silent. The duck lies down.", "主板一直没有回答，鸭子趴下。")
        if board["sensor_bad"]:
            fault = True
            self.leave(
                "The sensor of the main board is broken. So it cannot walk and lies down. Test the board with LEVEL, see HANDOVER.",
                "主板的方向芯片坏了，这样不能走，它趴下。用 LEVEL 检查主板，见 HANDOVER。", blind=True,
            )
        if self.limp:
            return fault
        dead = [w for w in ("left_leg_dead", "right_leg_dead", "neck_dead") if board[w]]
        self.dead = (self.dead or now) if dead else None
        if dead:
            fault = True
            self.rest("A leg or the neck has lost its supply. The duck stands.", "有一条腿或者脖子断电了，鸭子站住。", blind=True)
            if now - self.dead > PATIENT:
                which = dead[0].split("_")[0]
                self.leave(
                    f"No supply: {dead[0][:-5].replace('_', ' ')}. The duck lies down. Look at the cables there.",
                    f"没有电：{dict(left='左腿', right='右腿', neck='脖子')[which]}。鸭子趴下。看看那里的线。",
                )
        silent = [s for s in SERVOS if program.quiet[s] > STUMBLE]
        if silent:
            fault, some = True, silent[:3]
            more = (f" and {len(silent) - 3} more", f"，还有 {len(silent) - 3} 个") if len(silent) > 3 else ("", "")
            english, chinese = "servo " + ", ".join(f"{s} {JOINTS[s - 1][0]}" for s in some) + more[0], "、".join(f"{s} 号{JOINTS[s - 1][1]}" for s in some) + more[1]
            look = "Look at its cable.", "看看它的线。"
            if len(silent) == len(SERVOS):
                english, chinese, look = "all servos", "所有舵机", ("Is the main board on?", "主板还开着吗？")
            self.rest(f"No answer from {english}. The duck stands.", f"舵机没有回答：{chinese}。鸭子站住。", blind=True)
            if any(program.quiet[s] > PATIENT for s in silent):
                self.leave(f"Still no answer from {english}. The duck lies down. {look[0]}", f"舵机一直没有回答：{chinese}。鸭子趴下。{look[1]}")
        if (self.wants or self.calm is not None) and board.lean() > FALLEN:
            program.wish, self.wants, self.calm, self.over = None, None, None, True
            program.let_go()
            self.talk.say("It has fallen. All joints are limp. Pick it up and begin again.", "它摔倒了。关节已经放松。把它扶起来，重新开始。")
        return fault

    # ---- the clock

    def run(self):
        due = self.clock.now()
        for ms in self.program.run():
            due += ms / 1000
            self.mind()
            if self.over:
                return
            behind = self.clock.now() - due
            self.ticks += 1
            if behind > LATE:
                self.late, self.worst = self.late + 1, max(self.worst, behind)
                if behind > STUMBLE:
                    self.rest(f"The computer was busy for {behind:.1f} s. The duck stands.", f"电脑卡了 {behind:.1f} 秒，鸭子站住。")
                due = self.clock.now()  # what is lost is lost: it does not hurry after it
            else:
                self.clock.sleep(-behind)


# ---- the person

class Line(Talk):
    """Words for the terminal, which may be gone at any moment."""

    def __init__(self, chinese):
        super().__init__(chinese, self.write)
        self.open = False  # a line about how it is stands there without an end

    def write(self, text, end="\n"):
        try:
            sys.stdout.write(("\n" if self.open and end else "") + text + end)
            sys.stdout.flush()
        except (OSError, ValueError):
            pass
        self.open = not end

    def status(self, duck):
        if duck.ready:
            what = self.pick("stands", "站着") if not duck.wants else self.pick("walks", "在走") if duck.wants[0] else self.pick("turns", "在转")
            most = f"{duck.worst * 1000:.0f}"
            late = self.pick(f", late {duck.late} of {duck.ticks} times, {most} ms at most", f"，迟到 {duck.late} / {duck.ticks} 次，最多 {most} 毫秒")
            late = late if duck.late else ""
            self.write(f"\r{what}, {duck.board['battery']:.1f} V{late}   ", end="")


class Keys:
    """The keys of a terminal, one by one, and all ways in which it can go away."""

    MEAN = {
        "w": "ahead", "\x1b[A": "ahead", "\x1bOA": "ahead", "a": "left", "\x1b[D": "left", "\x1bOD": "left", "d": "right", "\x1b[C": "right", "\x1bOC": "right",
        " ": "stop", "s": "stop", "\x1b[B": "stop", "\x1bOB": "stop", "q": "end", "l": "end", "\x03": "end", "\x04": "end",
    }  # fmt: skip

    def __init__(self, fd=0):
        self.fd, self.gone, self.old = fd, False, None

    def __enter__(self):
        for s in (signal.SIGHUP, signal.SIGTERM, signal.SIGINT, signal.SIGQUIT):
            signal.signal(s, self.leave)
        signal.signal(signal.SIGTSTP, signal.SIG_IGN)  # who stops this program stops the duck in the middle of a step
        signal.signal(signal.SIGPIPE, signal.SIG_IGN)
        if os.isatty(self.fd):
            import termios

            self.old = termios.tcgetattr(self.fd)
            new = termios.tcgetattr(self.fd)
            new[3] &= ~(termios.ICANON | termios.ECHO | termios.ISIG)
            termios.tcsetattr(self.fd, termios.TCSANOW, new)
        return self

    def __exit__(self, *_):
        if self.old:
            import termios

            try:
                termios.tcsetattr(self.fd, termios.TCSANOW, self.old)
            except termios.error:
                pass

    def leave(self, *_):
        self.gone = True

    def read(self):
        if self.gone or not select.select([self.fd], [], [], 0)[0]:
            return []
        try:
            said = os.read(self.fd, 256)
        except OSError:
            said = b""
        if not said:
            self.gone = True
        text, keys = said.decode("ascii", "replace"), []
        while text:
            n = 3 if text[:3] in self.MEAN else 1
            keys.append(self.MEAN.get(text[:n].lower() if n == 1 else text[:n]))
            text = text[n:]
        return [k for k in keys if k]


# ---- whoever takes over

def guard(cable):
    """A second process that sleeps beside the first one. It wakes up when that one ends without a word - killed, or by a fault of its own - and lays the duck
    down."""
    listens, speaks = os.pipe()
    child = os.fork()
    if child:
        os.close(listens)
        os.set_inheritable(speaks, False)
        return speaks, child
    status = 1
    try:
        os.close(speaks)
        os.setsid()  # what the terminal sends to the first one does not reach this one
        for s in (signal.SIGHUP, signal.SIGTERM, signal.SIGINT):
            signal.signal(s, signal.SIG_IGN)
        if os.read(listens, 8) == b"":
            lay_down(cable, cable)
        status = 0
    finally:
        os._exit(status)


def lay_down(cable, clock):
    """Whoever is killed leaves the duck in the middle of a step, and it falls if its goals stay as they are. So, before anything else, back into the pose in which
    it stands, as fast as it walks; from anywhere else, for instance in somebody's hands, gently. Then down. If it was on its way down already, it only goes on."""
    program = Careful(cable, None, None, HOME)
    clock.sleep(0.005)  # answers to the last question of the other one may be on their way
    cable.read()
    cable.write(packet(EVERYBODY, SYNC_READ, [POSITION, 4, *SERVOS]))
    clock.sleep(0.01)
    program.listen(cable.read())  # who does not answer is taken for where it should be
    program.sent = program.angles.copy()
    stands, lies = (np.abs(program.angles - pose).max() for pose in (HOME, LYING))
    program.hurries = bool(stands < min(STRIDE, lies))

    def poses():
        if stands < lies:
            while not np.allclose(program.sent, HOME):
                yield HOME
            for _ in range(35):  # 0.7 s, until nothing sways any more
                yield HOME
            program.lie_down()
            yield from program.goes
        while not np.allclose(program.sent, LYING):
            yield LYING
        for _ in range(15):
            yield LYING

    due = clock.now()
    for pose in poses():
        program.say(pose)
        due = max(due + TICK, clock.now())
        clock.sleep(due - clock.now())
    try:
        Servos(cable).release(ALL)
    except Trouble:
        pass  # somebody was silent, or something is in the way; there is nobody to tell


# ---- the two commands

def all_there(servos, talk, words):
    talk.say(*words)
    missing = []
    for s in ALL:
        try:
            servos.read(s, STATE, 2)
        except Trouble as e:
            missing.append(e)
    if missing:
        raise Trouble(
            "\n".join(e.english for e in missing) + "\nNothing moves until all fourteen answer. `servos.py look` shows them all.",
            "\n".join(e.chinese for e in missing) + "\n十四个都回答以前，什么都不会动。用 servos.py look 看全部。",
        )


def may_move(board, talk):
    board.look()
    if board.said is None:
        raise Trouble(
            "The main board does not say how the duck stands. Is SPI switched on in config.txt? Does the small computer sit right on its socket?",
            "主板没有说鸭子站得怎么样。config.txt 里打开 SPI 了吗？小电脑插好了吗？",
        )
    if board["sensor_bad"]:
        raise Trouble("The sensor of the main board is broken. It must not walk. Test the board with LEVEL, see HANDOVER.", "主板的方向芯片坏了，不能走。用 LEVEL 检查主板，见 HANDOVER。")
    if board["going_off"]:
        raise Trouble("The main board is switching off.", "主板正在关机。")
    if board["limp"]:
        raise Trouble("The joints are limp. Press the button on the back once, then begin again.", "关节是软的。按一下背上的按钮，然后重新开始。")


def tries(servos, talk, board=None):
    """Every joint alone. Returns the numbers that did not do what they should."""
    all_there(servos, talk, ("Are all fourteen there?", "十四个都在吗？"))
    if board:
        may_move(board, talk)
    if look(servos, talk) and not talk.yes("Something is wrong, see above. Go on all the same?", "有不对的地方，见上面。还要继续吗？"):
        return list(ALL)
    talk.say(
        "Set the duck with its belly on something narrow and high, at most 7 cm wide and at least 20 cm high, so that both legs hang free. "
        "Or somebody else holds it by its body.\n"
        "One hand stays at its side, so that it does not tip over. Do not touch the button on its back.\n"
        "Now all joints take hold where they are, with a third of their force. Then one after the other moves a little and comes back.",
        "把鸭子的肚子架在一个又窄又高的东西上，最宽 7 厘米，至少 20 厘米高，两条腿悬空。或者请另一个人拿住它的身体。\n"
        "一只手一直扶着它的侧面，别让它翻倒。不要碰背上的按钮。\n"
        "现在所有关节会在原来的位置上用三分之一的力停住。然后一个一个地动一点，再回来。",
    )
    talk.ask("Enter: go. ", "按回车开始。")
    servos.hold(ALL, TRY)
    wrong = []
    for s, (_, _, low, high, _) in zip(ALL, JOINTS):
        here = servos.goals[s]
        grows = (here - MIDDLE) * STEP < (low + high) / 2  # away from the nearer end
        words = WAYS[s][0 if grows else 1], WAYS[s][2 if grows else 3]
        talk.say(f"{s}, {JOINTS[s - 1][0]}: now {words[0]}, and back.", f"{s} 号，{JOINTS[s - 1][1]}：现在{words[1]}，再回来。")
        while True:
            servos.glide({s: here + (WIDE if grows else -WIDE) / STEP})
            servos.glide({s: here})
            said = talk.ask("Was it so? y: yes, n: no, Enter: once more. ", "是这样吗？y：是，n：不是，回车：再看一次。").lower()
            if said in ("y", "yes", "是"):
                break
            if said in ("n", "no", "否", "不是"):
                wrong.append(s)
                break
    if wrong:
        talk.say(
            f"Not right: {', '.join(map(str, wrong))}. Do not let it walk yet.\n"
            "- Another joint moved: two servos have each other's number. Give them the right ones with `servos.py number`.\n"
            "- The right joint went the other way: its servo sits the wrong way round, or its cable goes to the servo of the other leg.\n"
            "- Nothing moved: the screw in the middle of its disc is loose, or the disc has no teeth: the two discs were exchanged.",
            f"不对的：{'、'.join(map(str, wrong))}。先不要让它走。\n"
            "- 动的是别的关节：两个舵机的编号换了。用 servos.py number 改过来。\n"
            "- 是这个关节，方向反了：舵机装反了，或者它的线插到了另一条腿的舵机上。\n"
            "- 什么都没动：圆盘中间的螺丝松了，或者两个圆盘装反了，这一面装的是不带齿的那个。",
        )
    else:
        talk.say("All fourteen are right. Now all together, slowly, into the pose in which it stands.", "十四个都对。现在一起慢慢摆成站立的姿势。")
        talk.ask("Enter: go. ", "按回车开始。")
        servos.glide({s: MIDDLE + stands / STEP for s, (*_, stands) in zip(ALL, JOINTS)})
        talk.say(
            "So it stands: both feet level and side by side, the head straight. Compare it with the picture duckling.png.",
            "这就是站立的姿势：两只脚一样平、并排，头是正的。和图片 duckling.png 比一比。",
        )
    talk.ask("Hold it, for its joints go limp now. Enter: ", "扶住它，关节要变软了。按回车：")
    servos.release(ALL)
    for s in ALL:
        servos.ask(s, WRITE, (FORCE, 1000 & 255, 1000 >> 8))
    return wrong


def walk(cable, senses, keys, clock, talk, network, watch=True):
    servos, board = Servos(cable), Board(senses, clock)
    all_there(servos, talk, ("Are all fourteen there?", "十四个都在吗？"))
    may_move(board, talk)
    if board["level_unknown"]:
        talk.say(
            "Nobody has pressed LEVEL yet, so it does not know exactly what is level. It walks all the same; better press it, see README.",
            "还没有人按过 LEVEL，它不太清楚什么是水平。也能走；最好按一次，见说明。",
        )
    talk.say("Hold the duck by its body, with its feet just above the floor. Fingers out of hips, knees and feet.", "用手拿住鸭子的身体，脚离地一点点。手指不要放在髋、膝、脚的缝里。")
    talk.ask("Enter: it slowly takes its pose. ", "按回车，它慢慢摆好姿势。")
    for s in ALL:
        servos.ask(s, WRITE, (FORCE, 1000 & 255, 1000 >> 8))  # `try` and `trim` leave less, and it walks with all of it
    program = Careful(cable, board.feel, network, angles_of(servos), lambda: board["battery"])
    duck = Duck(program, board, keys, clock, talk)
    speaks, child = guard(cable) if watch else (None, None)
    gc.disable()  # it would clean up in the middle of a step
    try:
        with keys:
            duck.run()
            if speaks:
                os.write(speaks, b"good")
                os.close(speaks)
                os.waitpid(child, 0)
    finally:
        gc.enable()
    try:
        servos.release(ALL)
        talk.say("The end. The joints are limp.", "结束。关节是软的。")
    except Trouble as e:
        talk.say("The end. " + e.english, "结束。" + e.chinese)
    return duck


def main(arguments=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("what", choices=["try", "walk"])
    p.add_argument("--port", default="/dev/serial0")
    p.add_argument("--zh", action="store_true")
    a = p.parse_args(arguments)
    talk = Line(a.zh)
    try:
        cable, senses = Cable(a.port), main_board()
        if a.what == "try":
            return 1 if tries(Servos(cable), talk, Board(senses, cable)) else 0
        beside = [os.path.join(d, "BEST_WALK_ONNX.onnx") for d in (HERE, os.path.join(HERE, "../walk"))]
        network = Network(next(filter(os.path.exists, beside), beside[0]))
        walk(cable, senses, Keys(), cable, talk, network)
    except Trouble as e:
        talk.say(e.english, e.chinese)
        return 1
    except OSError as e:
        talk.say(f"The serial port is gone: {e}. If the duck stands, it lies down now.", f"串口断开了：{e}。如果鸭子站着，它现在会趴下。")
        return 1
    except KeyboardInterrupt:
        talk.say("\nStopped. The joints stay as they are: hold the duck and press the button on its back.", "\n停止了。关节还在用力：拿住鸭子，按背上的按钮。")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
