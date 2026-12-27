#!/usr/bin/env python3
"""Numbers and middles for the fourteen servos of the duck.

    python servos.py number 7     the only servo on the cable becomes number 7, its disc is put right, and it turns to where the pictures of the steps show it
    python servos.py middle 7     the same without the number: its disc was taken off, or somebody has turned it
    python servos.py look         all fourteen: who is there, how each stands, volts, warmth, faults
    python servos.py trim         the finished duck on one foot, then on the other: puts the legs right
    --zh: speaks Chinese          --port NAME: the serial port, if the program does not find it by itself

`number` and `middle` need the USB adapter and one servo alone on it. `look` does with the adapter or, on the Raspberry Pi in the duck, with the main board. `trim`
needs the main board, for it asks its sensor. Python 3.9 and pyserial, nothing else; `trim` also duck_senses.py. README.md says what to do with it.

The registers are those of registry/servo/sts3215/sts.h, after the memory table of the maker (docs.waveshare.com, ST Servo Memory Map). Every write is read back. A
joint never gets more than a part of its force, and its goal is never far from where it is, so it cannot turn fast whatever its own registers of speed say."""
import argparse, importlib, math, os, sys, time

SPEEDS = (1000000, 500000, 250000, 128000, 115200, 76800, 57600, 38400)  # baud, for 0 to 7 in register 6
PING, READ, WRITE, SYNC_WRITE, EVERYBODY = 1, 2, 3, 0x83, 254
ID, SPEED, ANSWERS, LOWEST, HIGHEST, MOST_VOLTS, PHASE, OFFSET, MODE = 5, 6, 8, 9, 11, 14, 18, 31, 33  # kept without supply if LOCK is 0 while they are written
TORQUE, GOAL, FORCE, LOCK, POSITION, STATE = 40, 42, 48, 55, 56, 56
TURN, MIDDLE = 4096, 2048  # steps of the encoder; where a joint stands at 0 of the public robot
STEP = 360 / TURN  # degrees

SLOW = 30  # degrees a second, the fastest that this program turns a joint
SOFT = 250  # of 1000 of its force, while hands are at the disc: 0.7 Nm at most
FIRM = 500  # while the duck stands on one leg
TICK = 0.02  # s between two goals
BLOCKED = 20  # degrees behind its goal: something is in the way

# Number 1 to 14: English, Chinese, how far it turns in the shells, and where it is when the duck stands. Degrees; TURNS and HOME of ../walk/program.py.
JOINTS = (
    ("left hip yaw", "左髋转向", -12.5, 15.1, 0.1),
    ("left hip roll", "左髋侧摆", -13.2, 21.7, 3.0),
    ("left hip pitch", "左髋前后", -70, -2, -36.1),
    ("left knee", "左膝", 43.5, 92.4, 78.4),
    ("left ankle", "左踝", -76.9, -9.8, -44.9),
    ("right hip yaw", "右髋转向", -15.1, 12.5, -0.2),
    ("right hip roll", "右髋侧摆", -21.8, 13.2, -3.7),
    ("right hip pitch", "右髋前后", 2, 70, 36.4),
    ("right knee", "右膝", 43.5, 92.5, 79.0),
    ("right ankle", "右踝", -76.9, -9.8, -45.6),
    ("neck pitch", "脖子前后", -18.7, 16.9, 0),
    ("head pitch", "点头", -23.7, 21.2, 0),
    ("head yaw", "转头", -110, 110, 0),
    ("head roll", "歪头", -14.3, 14.3, 0),
)
ALL = range(1, 15)
# Where the pictures of `nihilo solids` show a joint, `stands_deg` in ../walk/links.json; the others are at 0. The holes of a disc come again after every quarter
# turn: a knee whose servo waits at its
# middle while the picture shows it bent by 78 degrees would be screwed on at the nearest place that fits, 12 degrees the other way, a quarter turn wrong.
DRAWN = {3: -36.1, 4: 78.4, 5: -42.3, 8: 36.1, 9: 78.4, 10: -42.3}  # degrees
LEGS = {"left": range(1, 6), "right": range(6, 11)}
FAULTS = ((1, "wrong voltage", "电压不对"), (2, "its encoder is broken", "编码器坏了"), (4, "too hot", "太热"), (8, "too much current", "电流太大"), (32, "overloaded", "过载"))


def phase_for_the_duck(phase):
    """Register 18 as the duck needs it. Bit 2: speeds count single steps a second and not fifties, for the network hears them. Bit 3: a goal without a speed is gone
    to as fast as it can, not at all. Bits 0, 4 and 7 would turn it round or let it count beyond one turn. The others belong to its motor. The maker does not publish
    which are set in a new one."""
    return (phase | 0b1100) & ~0b10010001


class Trouble(Exception):
    """What a person has to know, in both languages."""

    def __init__(self, english, chinese):
        super().__init__(english)
        self.english, self.chinese = english, chinese


class Talk:
    """Speaks and listens in one of two languages."""

    def __init__(self, chinese=False, tell=print, hear=input):
        self.chinese, self.tell, self.hear = chinese, tell, hear

    def pick(self, english, chinese):
        return chinese if self.chinese else english

    def say(self, english="", chinese=""):
        self.tell(self.pick(english, chinese))

    def ask(self, english, chinese):
        try:
            return self.hear(self.pick(english, chinese)).strip()
        except EOFError:
            raise Trouble("Nobody is at the keyboard any more. Nothing more is done.", "键盘断开了，停止。") from None

    def yes(self, english, chinese):
        while True:
            said = self.ask(english + " [y/n] ", chinese + " [y/n] ").lower()
            if said in ("y", "yes", "是", "n", "no", "否"):
                return said in ("y", "yes", "是")

    def joint(self, servo):
        return self.pick(*JOINTS[servo - 1][:2])


def needs(module, name):
    """A module that Python does not bring by itself."""
    try:
        return importlib.import_module(module)
    except ImportError:
        raise Trouble(
            f"Python has no {name} here. On your computer: pip install {name}. On the Raspberry Pi: sudo apt install python3-{module.split('.')[0]}",
            f"这里的 Python 没有 {name}。在你的电脑上：pip install {name}。在树莓派上：sudo apt install python3-{module.split('.')[0]}",
        ) from None


def main_board():
    """The `Senses` of duck_senses.py, which lies beside this file or in the repository where it belongs."""
    here = os.path.dirname(os.path.abspath(__file__))
    sys.path[:0] = [here, os.path.join(here, "../../../examples/duck/board/pi")]
    needs("spidev", "spidev")
    try:
        return needs("duck_senses", "duck_senses").Senses()
    except OSError as e:
        raise Trouble(
            f"The main board cannot be asked: {e}. SPI is off: do the lines for config.txt in README.md once more, then: sudo reboot",
            f"没法问主板：{e}。SPI 没有打开：把说明里 config.txt 的几行再做一遍，然后 sudo reboot",
        ) from None


class Cable:
    """A real serial port with a real clock. The tests bring others."""

    def __init__(self, name):
        serial = needs("serial", "pyserial")
        try:
            self.port = serial.Serial(name, SPEEDS[0], timeout=0, write_timeout=1, exclusive=True)  # two programs on one wire would make the duck fall
        except (OSError, ValueError) as e:
            raise Trouble(
                f"The port {name} does not open: {e}\nIs another program using it? "
                "On Linux you have to belong to the group dialout: sudo usermod -aG dialout $USER, then log in again.",
                f"串口 {name} 打不开：{e}\n是不是别的程序正在用它？Linux 上要先加入 dialout 组：sudo usermod -aG dialout $USER，然后重新登录。",
            ) from None

    def speed(self, baud):
        self.port.baudrate = baud

    def write(self, data):
        self.port.write(data)

    def read(self):
        return self.port.read(4096)

    now = staticmethod(time.monotonic)

    @staticmethod
    def sleep(seconds):
        time.sleep(max(0.0, seconds))  # who is a little late has nothing to wait for


def packet(servo, code, data=()):
    body = bytes([servo, len(data) + 2, code, *data])
    return b"\xff\xff" + body + bytes([~sum(body) & 255])


def answers(heard):
    """(all whole answers in it as (servo, faults, data), whether there was anything else)."""
    found, rest = [], False
    while heard:
        n = heard[3] + 4 if len(heard) > 3 else 0
        if heard[:2] == b"\xff\xff" and 6 <= n <= len(heard) and heard[2] < EVERYBODY and ~sum(heard[2:n - 1]) & 255 == heard[n - 1]:
            found.append((heard[2], heard[4], heard[5:n - 1]))
            heard = heard[n:]
        else:
            rest, heard = True, heard[1:]
    return found, rest


def near(steps):
    """The same place within a turn, between -2048 and 2047 steps."""
    return (steps + MIDDLE) % TURN - MIDDLE


def two(value, sign):
    """A register of two bytes whose bit `sign` is the sign."""
    value = abs(value) | (1 << sign if value < 0 else 0)
    return bytes([value & 255, value >> 8])


def signed(data, sign):
    value = data[0] | data[1] << 8
    size = value & (1 << sign) - 1
    return -size if value >> sign & 1 else size


class Servos:
    """Questions and answers on one cable, whether an adapter is at its other end or the main board of the duck."""

    WAIT = 0.02  # s for an answer, beside its bytes: a servo waits 0.5 ms, some USB adapters collect for 16

    def __init__(self, cable):
        self.cable, self.baud, self.noise, self.faults, self.goals = cable, SPEEDS[0], False, 0, {}

    def speed(self, baud):
        self.baud = baud
        self.cable.speed(baud)
        self.cable.sleep(0.01)
        self.cable.read()

    def listen(self, question, wait, enough=lambda found: False):
        """What is heard after a question. An adapter that hears itself brings the question back first."""
        self.cable.read()
        self.cable.write(question)
        heard, until = b"", self.cable.now() + wait + len(question) * 10 / self.baud
        while True:
            self.cable.sleep(0.001)
            heard += self.cable.read()
            own = heard.startswith(question)
            found, rest = answers(heard[len(question):] if own else heard)
            if enough(found) or self.cable.now() > until:
                return found, rest and heard != question[:len(heard)]

    def ask(self, servo, code, data=(), n=0):
        """The `n` bytes that this servo answers, or None. `noise`: something else was heard as well."""
        fits = lambda a: a[0] == servo and len(a[2]) == n  # noqa: E731
        found, self.noise = self.listen(packet(servo, code, data), self.WAIT + (6 + n) * 10 / self.baud, lambda found: any(map(fits, found)))
        said = next(filter(fits, found), None)
        if said is None:
            self.noise |= bool(found)
            return None
        self.faults = said[1]
        return said[2]

    def read(self, servo, at, n=1):
        for _ in range(4):
            said = self.ask(servo, READ, (at, n), n)
            if said is not None:
                return said
        who = f"{servo} ({JOINTS[servo - 1][0]})" if servo in ALL else str(servo)
        wer = f"{servo}（{JOINTS[servo - 1][1]}）" if servo in ALL else str(servo)
        if self.noise:
            raise Trouble(f"Servo {who} cannot be understood. Do two servos have this number? Or is a plug loose?", f"听不清舵机 {wer} 的回答。是不是有两个舵机用同一个编号？还是插头松了？")
        raise Trouble(f"Servo {who} does not answer. Look at its cable, and whether it has its supply.", f"舵机 {wer} 没有回答。看看它的线，再看看它有没有电。")

    def write(self, servo, at, data):
        """Writes bytes and reads them back."""
        data = bytes(data)
        for _ in range(4):
            self.ask(servo, WRITE, (at, *data))
            if at < TORQUE:
                self.cable.sleep(0.02)  # what it keeps takes it a moment
            got = self.read(servo, at, len(data))
            if got == data:
                return
        raise Trouble(
            f"Servo {servo} does not take what is written into it: register {at} holds {list(got)} and not {list(data)}. Begin again; if it stays so, the servo is broken.",
            f"舵机 {servo} 写不进去：寄存器 {at} 里是 {list(got)}，不是 {list(data)}。再来一次；如果还是这样，舵机坏了。",
        )

    def write_kept(self, servo, at, data):
        """So that it lasts without a supply."""
        self.write(servo, LOCK, (0,))
        self.write(servo, at, data)
        self.write(servo, LOCK, (1,))

    def position(self, servo):
        return signed(self.read(servo, POSITION, 2), 15)

    def settled(self, servo):
        """Where it stands when it has come to rest."""
        before = self.position(servo)
        for _ in range(25):
            self.cable.sleep(0.04)
            now = self.position(servo)
            if abs(now - before) <= 1:
                break
            before = now
        return now

    # ---- to move, slowly

    def aim(self, goals):
        """Sends goals to several at once; nobody answers."""
        self.goals.update(goals)
        steps = {s: min(TURN - 1, max(0, round(g))) for s, g in goals.items()}
        self.cable.write(packet(EVERYBODY, SYNC_WRITE, [GOAL, 2] + [x for s, g in steps.items() for x in (s, g & 255, g >> 8)]))

    def hold(self, servos, force):
        """They stay where they are, with a part of their force. Behind the main board that takes some seconds: it lets joints that were limp take hold slowly, and
        until then it keeps to itself what would move them."""
        self.goals.update({s: self.position(s) for s in servos})
        until = self.cable.now() + 15
        for s in servos:
            self.ask(s, WRITE, (FORCE, force & 255, force >> 8))
        while waits := [s for s in servos if self.read(s, FORCE, 2) != bytes([force & 255, force >> 8]) or not self.read(s, TORQUE)[0]]:
            if self.cable.now() > until:
                raise Trouble(
                    f"The joint {JOINTS[waits[0] - 1][0]} takes no hold. Is the duck limp? Then press the button on its back once.",
                    f"关节“{JOINTS[waits[0] - 1][1]}”没有用力。鸭子是不是软的？按一下背上的按钮。",
                )
            self.aim({s: self.goals[s] for s in servos})
            for s in waits:
                self.ask(s, WRITE, (TORQUE, 1))
            self.cable.sleep(TICK)

    def release(self, servos):
        """All of them go limp. The main board lets joints that were limp take hold softly, and holds a limb like that as long as one of its joints is far from its
        goal, for something may be in its way. Until then it keeps back even the word to let go. So whoever still holds is told that he is where he shall be."""
        until = self.cable.now() + 3
        while True:
            self.cable.write(packet(EVERYBODY, SYNC_WRITE, [TORQUE, 1] + [x for s in servos for x in (s, 0)]))
            self.cable.sleep(TICK)
            said = {s: self.ask(s, READ, (TORQUE, 1), 1) for s in servos}
            holds = [s for s in servos if said[s] not in (None, b"\x00")]
            if not holds:
                break
            if self.cable.now() > until:
                names = ", ".join(str(s) for s in holds), "、".join(str(s) for s in holds)
                raise Trouble(
                    f"Servo {names[0]} still holds. Press the button on the back of the duck once: then all joints are limp.",
                    f"舵机 {names[1]} 还在用力。按一下鸭子背上的按钮，关节就全软了。",
                )
            self.aim({s: self.position(s) for s in holds})
            self.cable.sleep(0.15)
        for s in servos:
            if said[s] is None:
                self.read(s, TORQUE)  # says who is silent

    def glide(self, goals, speed=SLOW):
        """Takes them to their goals, all in the same time, beginning and ending gently; none turns faster than `speed` in its fastest moment."""
        begins = {s: self.goals[s] for s in goals}
        ticks = math.ceil(max(abs(goals[s] - b) for s, b in begins.items()) * STEP * math.pi / 2 / speed / TICK)
        due = self.cable.now()
        for i in range(1, ticks + 1):
            share = (1 - math.cos(math.pi * i / ticks)) / 2
            self.aim({s: b + (goals[s] - b) * share for s, b in begins.items()})
            s = list(goals)[i % len(goals)]
            if abs(near(self.position(s) - round(self.goals[s]))) * STEP > BLOCKED:
                self.release(goals)
                raise Trouble(
                    f"Something blocks the joint {JOINTS[s - 1][0] if s in ALL else s}. It has let go. Take away what is in its way and begin again.",
                    f"关节“{JOINTS[s - 1][1] if s in ALL else s}”被挡住了，已经放松。把挡住它的东西拿开，再来一次。",
                )
            due = max(due + TICK, self.cable.now())
            self.cable.sleep(due - self.cable.now())
        self.aim(goals)

    def place(self, servo, to):
        """Brings one servo to within a fifth of a degree. By itself it stops short of its goal by what rubs in its gears, up to half a degree, so the goal goes a
        little further."""
        self.glide({servo: to})
        for _ in range(12):
            off = to - self.settled(servo)
            if abs(off) <= 2:
                break
            self.glide({servo: self.goals[servo] + max(-12, min(12, off))})

    # ---- the middle

    def offset(self, servo):
        return signed(self.read(servo, OFFSET, 2), 11)

    def offset_sign(self, servo):
        """1 if a larger offset makes the position larger, -1 if smaller. The maker's table does not say which. The model of this servo here, rustypot and LeRobot
        say smaller; an old script of the public robot reckons with larger and calls it `not understood yet`. So each servo is asked: with the lock closed the offset
        changes, and is forgotten without a supply."""
        old = self.offset(servo)
        new = old - 512 if old > 0 else old + 512
        self.write(servo, LOCK, (1,))
        before = self.position(servo)
        self.write(servo, OFFSET, two(new, 11))
        moved = near(self.position(servo) - before) * (1 if new > old else -1)
        self.write(servo, OFFSET, two(old, 11))
        after = near(self.position(servo) - before)
        if abs(abs(moved) - 512) > 30 or abs(after) > 30:
            raise Trouble(
                f"Servo {servo} counts its middle in a way that this program does not know (512 steps became {moved}). Nothing was changed.",
                f"舵机 {servo} 记中点的办法，这个程序不认识（512 步变成了 {moved} 步）。什么都没有改。",
            )
        return 1 if moved > 0 else -1

    def shift(self, servo, by):
        """From now on its position reads `by` steps more than before, for good. The joint has to be limp: whoever holds a goal would jump to it."""
        self.release([servo])
        old, sign = self.offset(servo), self.offset_sign(servo)
        new = max(1 - MIDDLE, min(MIDDLE - 1, near(old + sign * round(by))))
        before = self.settled(servo)
        self.write_kept(servo, OFFSET, two(new, 11))
        off = near(self.position(servo) - before - round(by))
        if abs(off) > 4:
            self.write_kept(servo, OFFSET, two(old, 11))
            raise Trouble(
                f"Servo {servo} stands {abs(off) * STEP:.1f} degrees off after its middle was written. The old middle is back. Did somebody turn it? Then once more.",
                f"写完中点以后，舵机 {servo} 差了 {abs(off) * STEP:.1f} 度。已经改回原来的中点。是不是有人动了它？再来一次。",
            )

    # ---- who is there

    def shout(self):
        """Asks everybody at this speed. (numbers that answered, whether something else was heard). Where servos stand in line for this the maker does not say; the
        wait is long enough for one whose turn comes after 253 others."""
        found, rest = self.listen(packet(EVERYBODY, PING), 254 * (508e-6 + 60 / self.baud) + 0.03)
        return [a[0] for a in found], rest


def alone(servos, talk):
    """(number, baud) of the one servo on the cable."""
    talk.say("I am looking for the servo ...", "正在找舵机……")
    there, noise = [], False
    for baud in SPEEDS:
        servos.speed(baud)
        found, rest = servos.shout()
        if rest:  # several at once: ask one number after the other
            found = [n for n in range(EVERYBODY) if servos.ask(n, READ, (ID, 1), 1) is not None or servos.noise]
        for n in dict.fromkeys(found):
            there.append((n, baud))
            # Two with the same number say the same of their number, but hardly ever of where they stand.
            unclear = sum(servos.ask(n, READ, (STATE, 15), 15) is None or servos.noise for _ in range(6))
            noise |= unclear > 1 or found.count(n) > 1
    if not there:
        raise Trouble(
            "No servo answers.\n"
            "- Is the 12 V supply plugged into the adapter? The lamp PWR on it has to burn.\n"
            "- Do its two yellow jumpers stand at B?\n- Are both ends of the servo's cable pushed in?",
            "没有舵机回答。\n- 调试板插上 12 伏电源了吗？板上的 PWR 灯要亮。\n- 两个黄色跳线帽是不是在 B 那一边？\n- 舵机线两头都插紧了吗？",
        )
    if len(there) > 1 or noise:
        numbers = ", ".join(str(n) for n, _ in there)
        raise Trouble(
            f"There is more than one servo on the cable (I hear number {numbers}). Leave only one plugged in. If there is only one: a plug is loose.",
            f"线上不止一个舵机（听到的编号：{numbers}）。只留一个，别的都拔掉。如果真的只有一个：插头松了。",
        )
    servos.speed(there[0][1])
    return there[0]


def healthy(servos, servo):
    """Volts and warmth; no word if it is fit for what comes."""
    state = servos.read(servo, STATE, 15)
    volts, most = state[6] / 10, servos.read(servo, MOST_VOLTS)[0] / 10
    if most < 11:
        raise Trouble(
            f"This is the wrong kind of servo: it bears {most:.0f} V, and the duck gives 12. "
            "Pull its plug out now. The right one is called STS3215-C018 or ST3215, 30 kg cm.",
            f"舵机型号不对：它最多只能接 {most:.0f} 伏，鸭子是 12 伏的。现在就拔掉它。对的型号是 STS3215-C018，也叫 ST3215，30 公斤·厘米。",
        )
    if not 9 <= volts <= 13:
        raise Trouble(f"The servo gets {volts:.1f} V. It has to be 9 to 12.6 V. Look at the supply.", f"舵机只得到 {volts:.1f} 伏。应该是 9 到 12.6 伏。看看电源。")
    return volts, state[7]


def straighten(servos, talk, servo):
    """The disc goes on, a person sees that it stands straight, and there is the middle."""
    talk.say(
        "Now the shaft turns slowly to its middle and stays there. Keep fingers and cables away from it.",
        "现在轴会慢慢转到中点，然后停在那里不动。手和线都离开它。",
    )
    talk.ask("Enter: go. ", "按回车开始。")
    servos.hold([servo], SOFT)
    servos.place(servo, MIDDLE)
    talk.say(
        "It stands in its middle and holds.\n"
        "Push the disc whose hole has teeth onto the toothed shaft, so that its four holes look as straight as they can: "
        "like a +, one hole to each of the four short lines on the case.\n"
        "Hold the disc with your fingers while you tighten the screw in its middle: the gears should not bear that. It need not stand exactly right yet.",
        "它停在中点，不会动了。\n"
        "把孔里带齿的那个圆盘压到带齿的轴上，让四个孔尽量摆正：像一个“+”，每个孔对着外壳上四条短线里的一条。\n"
        "拧紧中间的螺丝时，用手捏住圆盘，不要让齿轮受力。现在差一点没关系。",
    )
    talk.ask("Enter: it is screwed on. ", "拧好了，按回车。")
    talk.say(
        "Now exactly. Turn two long M3 screws a little way into two holes that face each other, and lay a ruler against both. It has to run along the case, not askew.\n"
        "Type by how many degrees the disc has to turn the way a clock's hands go, such as 2, or -0.5 for the other way. Only Enter: it is straight.",
        "现在调准。在相对的两个孔里各拧进一颗长一点的 M3 螺丝，不用拧到底，把尺子靠在两颗螺丝上。尺子要和外壳平行，不能歪。\n"
        "输入圆盘要顺时针转多少度，比如 2；要逆时针转就输入 -0.5。已经正了，直接按回车。",
    )
    wanted = MIDDLE
    while said := talk.ask("Degrees: ", "度数："):
        try:
            by = float(said.replace(",", ".").replace("，", "."))
        except ValueError:
            by = math.nan
        if not abs(by) <= 45:
            talk.say("A number between -45 and 45, please.", "请输入 -45 到 45 之间的数。")
            continue
        wanted += by / STEP
        servos.place(servo, wanted)
        talk.say(
            f"It stands {near(servos.settled(servo) - MIDDLE) * STEP:+.1f} degrees from where the disc went on.",
            f"现在离开始的位置 {near(servos.settled(servo) - MIDDLE) * STEP:+.1f} 度。",
        )
    at = servos.settled(servo)
    servos.shift(servo, MIDDLE - at)
    servos.hold([servo], SOFT)
    servos.place(servo, MIDDLE)
    left = (servos.settled(servo) - MIDDLE) * STEP
    talk.say(
        f"That is its middle now, and it stays so without a supply. (It reads {left:+.1f} degrees.)\n"
        f"Write the number {servo} on the case, on the side of this disc.\n"
        "Put the disc without teeth on the other side. It turns freely, so nothing has to be put right there.",
        f"现在这里就是它的中点，断电也不会忘。（读数 {left:+.1f} 度。）\n"
        f"在外壳上，这个圆盘的这一面，写上编号 {servo}。\n"
        "把不带齿的圆盘装到另一面。它自己能转，不用对准。",
    )
    if servo in DRAWN:
        by = DRAWN[servo]
        talk.say(
            f"Now the shaft turns on by {abs(by):.0f} degrees, {'like the hands of a clock' if by > 0 else 'against the hands of a clock'}: "
            "so the pictures of the steps show this joint. Keep your fingers away.",
            f"现在轴再{'顺时针' if by > 0 else '逆时针'}转 {abs(by):.0f} 度，和组装图片里这个关节的样子一样。手指离开。",
        )
        talk.ask("Enter: go. ", "按回车开始。")
        servos.place(servo, MIDDLE + by / STEP)
    talk.ask("Enter: the servo lets go. ", "按回车，舵机放松。")
    servos.release([servo])
    talk.say(
        "Do not turn this disc by hand any more until its part is screwed on: now the part fits as it is drawn.",
        "从现在起，不要用手转这个圆盘，等零件拧上去以后再说：现在零件正好能像图片那样装上。",
    )


def number(servos, talk, new):
    old, baud = alone(servos, talk)
    volts, warm = healthy(servos, old)
    other = ("", "") if baud == SPEEDS[0] else (f", speaking at {baud} baud, which I shall change", f"，它说话的速度是 {baud}，我会改过来")
    talk.say(f"I have found one servo: number {old}, {volts:.1f} V, {warm} °C{other[0]}.", f"找到一个舵机：编号 {old}，{volts:.1f} 伏，温度 {warm} °C{other[1]}。")
    if not talk.yes(f"It becomes number {new}: {JOINTS[new - 1][0]}. Shall I write that?", f"它要变成 {new} 号：{JOINTS[new - 1][1]}。写进去吗？"):
        talk.say("Nothing was changed.", "什么都没有改。")
        return
    servos.write(old, LOCK, (0,))
    for _ in range(4):  # whether it acknowledges with the old number or with the new one, only the new one counts
        if old != new:
            servos.ask(old, WRITE, (ID, new))
            servos.cable.sleep(0.02)
        if servos.ask(new, READ, (ID, 1), 1) == bytes([new]):
            break
    if baud != SPEEDS[0]:
        servos.ask(new, WRITE, (SPEED, 0))
        servos.cable.sleep(0.02)
        servos.speed(SPEEDS[0])
    phase = servos.read(new, PHASE)[0]
    for at, data in ((ID, (new,)), (SPEED, (0,)), (ANSWERS, (1,)), (PHASE, (phase_for_the_duck(phase),)), (MODE, (0,)), (LOWEST, (0, 0)), (HIGHEST, (255, 15))):
        if servos.read(new, at, len(data)) != bytes(data):  # a servo that has served elsewhere may be set to other things
            servos.write(new, at, data)
            if at == PHASE:
                talk.say(f"(Its register 18 was {phase} and is {data[0]} now: how it counts its speed.)", f"（它的 18 号寄存器原来是 {phase}，现在改成 {data[0]}：速度的单位。）")
    servos.write(new, LOCK, (1,))
    talk.say(f"It is number {new} now. It keeps that without a supply.", f"它现在是 {new} 号，断电也不会忘。")
    straighten(servos, talk, new)
    talk.say(
        f"Number {new} is done. Pull its plug." + (f" Then the next servo: number {new + 1}." if new < 14 else ""),
        f"{new} 号做好了，拔掉它的插头。" + (f"然后接下一个舵机：{new + 1} 号。" if new < 14 else ""),
    )


def middle(servos, talk, servo):
    there, baud = alone(servos, talk)
    healthy(servos, there)
    if there != servo or baud != SPEEDS[0]:
        raise Trouble(
            f"The servo on the cable is number {there} at {baud} baud, not {servo}. For another number: servos.py number {servo}",
            f"线上的舵机是 {there} 号，波特率 {baud}，不是 {servo} 号。要改编号：servos.py number {servo}",
        )
    straighten(servos, talk, servo)


def look(servos, talk):
    """A line for each servo. How many things are wrong."""
    wrong = 0
    talk.say(" no.   degrees  volts  °C  joint", "编号    角度   电压  温度  关节")
    for s, (_, _, low, high, _) in zip(ALL, JOINTS):
        try:
            state, phase = servos.read(s, STATE, 15), servos.read(s, PHASE)[0]
        except Trouble as e:
            wrong += 1
            talk.say(f" {s:2}   " + e.english, f" {s:2}   " + e.chinese)
            continue
        angle, remarks = (signed(state, 15) - MIDDLE) * STEP, [talk.pick(*words) for bit, *words in FAULTS if servos.faults & bit]
        if not low - 3 <= angle <= high + 3:
            remarks.append(talk.pick(f"in its shells it can only stand between {low:.0f} and {high:.0f}", f"装好外壳以后只能在 {low:.0f} 到 {high:.0f} 度之间"))
        if phase != phase_for_the_duck(phase):
            remarks.append(
                talk.pick(
                    f"it counts its speed in another way (register 18 is {phase}): servos.py number {s} puts that right",
                    f"它的速度单位不对（18 号寄存器是 {phase}）：用 servos.py number {s} 改过来",
                )
            )
        wrong += bool(remarks)
        talk.tell(f" {s:2}  {angle:+8.1f}  {state[6] / 10:5.1f}  {state[7]:2}  {talk.joint(s)}" + "".join("  ! " + r for r in remarks))
    talk.say("All fourteen are there, and nothing is wrong." if not wrong else f"Something is wrong with {wrong} of them.", "十四个都在，没有问题。" if not wrong else f"有 {wrong} 个不对。")
    return wrong


# ---- the legs, by the floor

def lean(side, angles, up):
    """By how many degrees the toes of this foot stand too high for the trunk: `up` is the way up in the axes of the trunk (ahead, left, up) while the sole lies
    flat, `angles` what the five servos of the leg say. The axes of the joints are those of ../frame/frame.json."""
    yaw, roll, pitch, knee, ankle = (math.radians(a) for a in angles)
    fold = (pitch if side == "left" else -pitch) + knee + ankle  # by so much the servos have turned the toes up
    x, z = -math.sin(fold), math.cos(fold)
    x, z = math.cos(yaw) * x - math.sin(yaw) * math.sin(roll) * z, math.cos(roll) * z
    return math.degrees(math.atan2(x, z) - math.atan2(up[0], up[2]))


def one_foot(servos, talk, senses, side):
    """`lean` while the duck stands on this foot, from two seconds in which nobody moves it."""
    words = ("left", "right", "左", "右") if side == "left" else ("right", "left", "右", "左")
    while True:
        talk.ask(
            f"Put only the {words[0]} foot on the book; the {words[1]} one hangs beside it. "
            "Press the body down softly, not on its button, until the whole sole lies flat. Hold still. Enter: ",
            f"只把{words[2]}脚放在书上，{words[3]}脚悬在书旁边。轻轻往下按身体（不要碰背上的按钮），让整个脚底贴平。拿稳，按回车：",
        )
        servos.cable.sleep(0.5)  # hands and joints come to rest
        seen = []
        for _ in range(20):
            answer = senses.read()
            angles = [(servos.position(s) - MIDDLE) * STEP for s in LEGS[side]]
            seen.append(lean(side, angles, answer["up"]))
            servos.cable.sleep(0.08)
        if answer["sensor_bad"] or answer["limp"]:
            raise Trouble("The sensor of the main board is broken, or the joints are limp (button on the back).", "主板的方向芯片坏了，或者关节是软的（按过背上的按钮）。")
        if max(seen) - min(seen) < 1:
            return sum(seen) / len(seen)
        talk.say("It moved. Once more.", "动了。再来一次。")


def trim(servos, talk, senses):
    """What makes the duck fall is a sole that does not lie as steep to the trunk as the servos say: hip pitch, knee and ankle of a leg together. A level floor and
    the sensor of the main board show just that, one leg after the other. Which of the three joints it comes from they do not show, so each takes a third."""
    if not senses.read()["level_unknown"]:
        talk.say(
            "LEVEL has been pressed before. By as much as the duck leaned at that moment it will go on leaning: "
            "this program cannot see it. In the simulator it walked all the same.",
            "LEVEL 以前按过了。那一刻鸭子歪多少，以后就一直歪多少，这个程序看不出来。在电脑里试过：这样也能走。",
        )
    talk.say(
        "Lay a thick, flat book on the table where a spirit level, or the one in a telephone, shows level. Hold the duck by its body, in the air.\n"
        "Now it slowly takes the pose in which it stands. Keep fingers out of hips, knees and feet.",
        "在桌上放一本又厚又平的书，用水平尺或者手机里的水平仪看一下，要是平的。用手拿住鸭子的身体，悬空。\n现在它会慢慢摆出站立的姿势。手指不要放在髋、膝、脚的缝里。",
    )
    talk.ask("Enter: go. ", "按回车开始。")
    pose = {s: MIDDLE + stands / STEP for s, (*_, stands) in zip(ALL, JOINTS)}
    servos.hold(ALL, FIRM)
    servos.glide(pose)

    def both():
        """Each foot at least twice, until two times in a row say the same."""
        seen = {side: [] for side in LEGS}
        while True:
            for side in LEGS:
                seen[side].append(one_foot(servos, talk, senses, side))
            if len(seen["left"]) == 1:
                talk.say("The same once more, to be sure.", "同样再做一遍，确认一下。")
            elif all(abs(x[-1] - x[-2]) < 1.2 for x in seen.values()):
                found = [sum(x[-2:]) / 2 for x in seen.values()]
                talk.say(f"Toes too high, in degrees: left foot {found[0]:+.1f}, right foot {found[1]:+.1f}.", f"脚尖偏高（度）：左脚 {found[0]:+.1f}，右脚 {found[1]:+.1f}。")
                return found
            else:
                talk.say("The last two times differ by more than a degree. Once more: the whole sole flat, on the same spot.", "最近两次差了一度多。再来：整个脚底贴平，放在同一个地方。")

    found = both()
    if max(map(abs, found)) < 1:
        talk.say("Less than one degree: nothing has to be changed.", "都不到一度，不用改。")
    elif max(map(abs, found)) > 12:
        raise Trouble(
            "That is too much for a trim. A part sits wrongly on its disc: compare the legs with the pictures. Nothing was changed.",
            "差得太多，不是微调能解决的。有一个零件在圆盘上装错了：和图片比一比两条腿。什么都没有改。",
        )
    elif talk.yes("Shall I put that right?", "要改正吗？"):
        talk.ask("Hold the duck by its body, in the air: its joints go limp for a moment. Enter: ", "用手拿住鸭子的身体，悬空：关节会软一下。按回车：")
        servos.release(ALL)
        for side, high in zip(LEGS, found):
            for s in LEGS[side][2:]:
                servos.shift(s, (-1 if s == 8 else 1) * high / 3 / STEP)  # the right hip counts the other way round
        servos.hold(ALL, FIRM)
        servos.glide(pose)
        talk.say("Once more, to see whether it is right now.", "再量一次，看看改对了没有。")
        if max(map(abs, both())) > 1.5:
            raise Trouble("It is not right yet. Please begin once more, with a flat book on a level table.", "还没有调好。请从头再来一次，书要平，桌子要平。")
    talk.ask("Lay the duck down or hold it: its joints go limp. Enter: ", "把鸭子放倒，或者拿住：关节要变软了。按回车：")
    servos.release(ALL)
    for s in ALL:
        servos.ask(s, WRITE, (FORCE, 1000 & 255, 1000 >> 8))  # duck.py wants all of it
    talk.say("Done. Next: LEVEL, see README.", "做好了。下一步：按 LEVEL，见说明。")


def find_port():
    """The serial port: of the main board on the Raspberry Pi, else that of the one USB adapter."""
    usb = sorted(p.device for p in needs("serial.tools.list_ports", "pyserial").comports() if p.vid is not None)
    if len(usb) == 1:
        return usb[0]
    if not usb and os.path.exists("/dev/serial0"):
        return "/dev/serial0"
    if usb:
        raise Trouble(f"There are several ports: {', '.join(usb)}. Say which: --port {usb[0]}", f"有好几个串口：{', '.join(usb)}。请指定一个：--port {usb[0]}")
    raise Trouble("I find no USB adapter. Is its cable plugged in, and is it one that carries data, not only power?", "找不到 USB 调试板。USB 线插好了吗？要能传数据的线，不是只能充电的。")


def main(arguments=None, cable=None, senses=None, talk=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("what", choices=["number", "middle", "look", "trim"])
    p.add_argument("servo", nargs="?", type=int, choices=ALL, metavar="1..14")
    p.add_argument("--port")
    p.add_argument("--zh", action="store_true")
    a = p.parse_args(arguments)
    if (a.what in ("number", "middle")) != (a.servo is not None):
        p.error("number and middle want one number from 1 to 14, look and trim none")
    talk = talk or Talk(a.zh)
    try:
        if a.what == "trim" and senses is None:
            senses = main_board()
        servos = Servos(cable or Cable(a.port or find_port()))
        try:
            if a.what == "look":
                return 1 if look(servos, talk) else 0
            if a.what == "trim":
                trim(servos, talk, senses)
            else:
                (number if a.what == "number" else middle)(servos, talk, a.servo)
        except KeyboardInterrupt:
            talk.say("\nStopped. The joints stay as they are until their supply is gone.", "\n停止了。断电以前，关节保持现在的样子。")
            return 1
    except Trouble as e:
        talk.say(e.english, e.chinese)
        return 1
    except OSError as e:
        talk.say(f"The cable is gone: {e}", f"线断开了：{e}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
