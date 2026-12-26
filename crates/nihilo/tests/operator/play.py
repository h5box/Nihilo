"""Plays the operator of test/test.py, the board, its serial line and the
programming tool, all of them from a file.

    python3 play.py FOLDER          every board of FOLDER/boards.json, and what can
                                    go wrong at a test station

FOLDER holds plan.json, as the package has it, and boards.json: a list of
{"name", "step": number of the step it fails or null, "readings": [..]} with one
reading for each step that is reached:

    {"number": 3.3}   what a meter shows, in ohms, farads, volts or amperes
    {"line": "T=25"}  what the board sends, or null for nothing
    {"done": true}    whether it goes well: supply, firmware
    {"seen": true}    whether everything looks as the script asks
"""

import csv
import hashlib
import json
import math
import os
import re
import select
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

try:
    import pty
    import termios
    import tty
except ImportError:
    print("there are no pseudo terminals here: nobody plays the operator")
    sys.exit(0)

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "operator", "test.py")
PATIENCE = 20

TOOL = """
import sys, os
here = os.path.dirname(os.path.abspath(__file__))
data = open(sys.argv[2], "rb").read()
fine = open(os.path.join(here, "chip")).read()
if sys.argv[1] != "write" or fine != "ready":
    print("connecting to the chip")
    print("Error: no chip answers")
    sys.exit(1)
with open(os.path.join(here, "half"), "wb") as f:
    f.write(data)
os.replace(os.path.join(here, "half"), os.path.join(here, "written"))
print("done")
"""

METERS = """
import json, os
here = os.path.dirname(os.path.abspath(__file__))

def answer(*call):
    with open(os.path.join(here, "calls"), "a") as f:
        f.write(json.dumps(call) + "\\n")
    with open(os.path.join(here, "answers")) as f:
        now, *later = json.load(f)
    with open(os.path.join(here, "answers"), "w") as f:
        json.dump(later, f)
    if now == "unplugged":
        raise OSError("no cable")
    return now

def ohms(contact, ground): return answer("ohms", contact, ground)
def farads(contact, ground): return answer("farads", contact, ground)
def volts(contact, ground): return answer("volts", contact, ground)
def drop(plus, minus): return answer("drop", plus, minus)
def amps(): return answer("amps")
def power_on(contact, volts, limit): return answer("power_on", contact, volts, limit)
def power_off(): answer("power_off")
"""


STEP = re.compile(r"(?:Step |第 )(\d+)(?: of |/)\d+")
NEXT_BOARD = re.compile(r"Its number|板子编号")


class Station:
    """A folder as the package makes it, a jig with a board in it, and a terminal
    with an operator in front of it."""

    def __init__(self, source, *options, tool=True, lang="en", change=None, meters=None):
        self.top = tempfile.mkdtemp(prefix="operator-")
        self.test = os.path.join(self.top, "test")
        os.makedirs(self.test)
        os.makedirs(os.path.join(self.top, "firmware"))
        shutil.copy(SCRIPT, self.test)
        with open(os.path.join(source, "plan.json"), encoding="utf-8") as f:
            self.plan = json.load(f)
        if change is not None:
            change(self.plan)
        self.steps = self.plan["steps"]
        self.image = b"firmware of %s" % self.plan["device"].encode()
        for s in self.steps:
            if s["action"]["do"] == "flash":
                s["action"]["sha256"] = hashlib.sha256(self.image).hexdigest()
                with open(os.path.join(self.top, s["action"]["image"]), "wb") as f:
                    f.write(self.image)
        with open(os.path.join(self.test, "plan.json"), "w", encoding="utf-8") as f:
            json.dump(self.plan, f)
        self.tool = os.path.join(self.top, "tool.py")
        with open(self.tool, "w") as f:
            f.write(TOOL)
        self.port = os.path.join(self.top, "port")
        self.serial = self.end = None
        # A port that the board has over USB comes with its firmware.
        self.own = self.plan.get("usb") is not None
        if not self.own:
            self.plug()
        self.options = ["--port", self.port, "--lang", lang, *options]
        if tool:
            self.options += ["--flash", '"%s" "%s" write {image}' % (sys.executable, self.tool)]
        if meters is not None:
            with open(os.path.join(self.test, "meters.py"), "w") as f:
                f.write(meters)
            with open(os.path.join(self.test, "station.json"), "w") as f:
                json.dump({"instruments": "meters.py"}, f)
        self.process = None
        # What the operator measures beside the jig; without it a test answers by itself.
        self.around = ["%g" % (a["usual"] * a["scale"]) for a in self.plan.get("around", [])]
        self.start()

    def meters_say(self, *answers):
        """What the instruments answer from now on, one after the other."""
        with open(os.path.join(self.test, "answers"), "w") as f:
            json.dump(answers, f)

    def meters_heard(self):
        """What the instruments were asked since the last time."""
        path = os.path.join(self.test, "calls")
        if not os.path.exists(path):
            return []
        with open(path) as f:
            calls = [json.loads(l) for l in f]
        os.remove(path)
        return calls

    def plug(self):
        """A new serial cable under the old name."""
        if self.serial is not None:
            os.close(self.serial)
        self.serial, end = pty.openpty()
        tty.setraw(end)
        name = os.ttyname(end)
        if os.path.lexists(self.port):
            os.remove(self.port)
        os.symlink(name, self.port)
        # The other end stays open until the script has it.
        self.end = end

    def unplug(self):
        os.close(self.serial)
        if self.end is not None:
            os.close(self.end)
        self.serial = self.end = None

    def appear(self):
        """The port of the board itself. Nobody else holds it open, which shows when the script does."""
        self.plug()
        os.close(self.end)
        self.end = None

    def vanish(self):
        if self.serial is not None:
            self.unplug()
        if os.path.lexists(self.port):
            os.remove(self.port)

    def is_open(self):
        """Whether somebody holds the port of the board."""
        ask = select.poll()
        ask.register(self.serial, 0)
        return not ask.poll(0)

    def start(self):
        self.keys, end = pty.openpty()
        size = termios.tcgetattr(end)
        size[3] &= ~termios.ECHO
        termios.tcsetattr(end, termios.TCSANOW, size)
        command = [sys.executable, os.path.join(self.test, "test.py"), *self.options]
        environment = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", TERM="dumb")
        self.process = subprocess.Popen(command, stdin=end, stdout=end, stderr=end, env=environment, start_new_session=True)
        os.close(end)
        self.screen = ""
        self.seen = 0
        # Where the present board starts on the screen.
        self.from_here = 0

    def kill(self):
        self.process.kill()
        self.process.wait()
        os.close(self.keys)

    def close(self):
        if self.process.poll() is None:
            self.kill()
        shutil.rmtree(self.top)

    def read(self, board=None):
        """The same as `until_it_waits`, past the questions about the air."""
        text = self.until_it_waits(board)
        for a, answer in zip(self.plan.get("around", []), self.around or []):
            if a["ask"]["what" if "en" in self.options else "what_zh"] in text.splitlines()[-1]:
                self.type(answer)
                text += self.until_it_waits(board)
        return text

    def until_it_waits(self, board=None):
        """What the script writes until it waits for an answer or ends. Meanwhile
        `board` hears and speaks."""
        end = time.time() + PATIENCE
        quiet = 0
        while time.time() < end:
            if board is not None:
                board.live()
            hears = board is not None and self.serial is not None and (not self.own or self.is_open())
            wires = [self.keys] + ([self.serial] if hears else [])
            ready, _, _ = select.select(wires, [], [], 0.02)
            if self.serial in ready:
                board.hear(os.read(self.serial, 4096).decode("latin-1"))
            if self.keys not in ready:
                quiet += 1
                asks = re.search(r"[:：?？.。)）] ?\Z", self.screen[self.seen:])
                if quiet > 5 and asks:
                    break
                continue
            quiet = 0
            try:
                data = os.read(self.keys, 65536)
            except OSError:
                data = b""
            if not data:
                self.process.wait()
                break
            self.screen += data.decode("utf-8", "replace").replace("\r\n", "\n")
        else:
            raise AssertionError("nothing happens after:\n" + self.screen[-2000:])
        new = self.screen[self.seen:]
        self.seen = len(self.screen)
        return new

    def step(self):
        """Number of the step on the screen, from 0."""
        found = STEP.findall(self.screen[self.from_here:])
        return int(found[-1]) - 1 if found else None

    def type(self, text):
        os.write(self.keys, text.encode() + b"\n")

    def rows(self):
        found = [f for f in sorted(os.listdir(self.test)) if f.startswith("results-")]
        if not found:
            return []
        with open(os.path.join(self.test, found[-1]), newline="", encoding="utf-8-sig") as f:
            return list(csv.reader(f))


def as_a_meter_shows(kind, value):
    """What somebody types who reads the meter."""
    if kind in ("measure_ohms", "measure_plugs") and value >= 5e6:
        return "OL"
    if kind in ("measure_ohms", "measure_plugs"):
        for scale, letter in ((1e6, "M"), (1e3, "k"), (1, "")):
            if value >= scale or scale == 1:
                return "%.4g%s" % (value / scale, letter)
    scale = {"measure_farads": 1e6, "measure_volts": 1, "measure_drop": 1, "measure_supply_amps": 1e3}[kind]
    # A supply shows no current backwards.
    signed = kind in ("measure_volts", "measure_drop")
    return "%.4g" % (value * scale) if (abs(value) if signed else value) * scale >= 1e-4 else "0"


def slcan(text):
    """A frame with 11 bits of name as an adapter with the commands of slcan writes it."""
    name, data = text.split("#", 1)
    kind = "t"
    if data.startswith("#"):
        kind, data = {"0": "d", "1": "b"}[data[1]], data[2:]
    assert len(name) == 3 and len(data) <= 16, text
    return "%s%s%d%s" % (kind, name, len(data) // 2, data)


class Board:
    """Answers for one board, and speaks for it on the serial line."""

    def __init__(self, station, data):
        self.station = station
        self.data = data
        self.steps = station.steps
        self.asked = {}
        self.sent = -1
        # The CAN adapter in front of the board: what it has been told and when, and the piece of a command.
        self.can = (station.plan.get("serial") or {}).get("can")
        self.told, self.piece = [], ""
        # The step that made the board speak last: the firmware, a line, an act.
        self.woken = None
        # Since when the script has the port of the board open, which may be a moment before it listens.
        self.heard_since = None
        if station.own:
            station.vanish()
        self.written = os.path.join(station.top, "written")
        flash = [r for s, r in zip(self.steps, data["readings"]) if s["action"]["do"] == "flash"]
        with open(os.path.join(station.top, "chip"), "w") as f:
            f.write("ready" if not flash or flash[0]["done"] else "dead")

    def live(self):
        """The firmware starts as soon as it has been written, and says the line
        that belongs to the step on the screen."""
        if os.path.exists(self.written):
            with open(self.written, "rb") as f:
                assert f.read() == self.station.image, "another file was written into the chip"
            os.remove(self.written)
            self.woken = next(i for i, s in enumerate(self.steps) if s["action"]["do"] == "flash")
            # The simulation says whether the computer finds a port: without one nothing can be sent or waited for.
            talk = [r for s, r in zip(self.steps, self.data["readings"]) if s["action"]["do"] in ("send", "expect")]
            if self.station.own and not any(r.get("done") is False for r in talk):
                self.station.appear()
        if self.station.own and self.woken is not None:
            if self.station.serial is None or not self.station.is_open():
                self.heard_since = None
                return
            self.heard_since = self.heard_since or time.time()
            if time.time() < self.heard_since + 0.2:
                return
        step = self.station.step()
        if self.woken is None or step is None or step <= self.sent or self.steps[step]["action"]["do"] != "expect":
            return
        between = [s["action"]["do"] for s in self.steps[self.woken + 1: step]]
        if step > self.woken and "send" not in between and "operator" not in between:
            self.sent = step
            line = self.data["readings"][step].get("line")
            if line:
                os.write(self.station.serial, slcan(line).encode() + b"\r" if self.can else line.encode() + b"\r\n")

    def hear(self, text):
        if self.can:
            self.adapt(text)
            return
        for i, s in enumerate(self.steps):
            if s["action"]["do"] == "send" and s["action"]["text"] in text:
                self.woken = i

    def adapt(self, text):
        """The adapter tells its version, and is open before it is given a frame."""
        *commands, self.piece = (self.piece + text).split("\r")
        for command in commands:
            self.told.append((time.time(), command))
            if command == "V":
                os.write(self.station.serial, b"1013\r")
        names = [c for _, c in self.told]
        for i, a in enumerate(s["action"] for s in self.steps):
            if a["do"] != "send":
                continue
            beat = [(0, a["text"]), *a.get("then", [])]
            frames = [slcan(t) for _, t in beat]
            if names[-len(frames):] != frames or i <= (self.woken or 0):
                continue
            # The one that closed it for the board before may be read only now.
            last = max((n for n, name in enumerate(names) if name == "C"), default=0)
            assert names[last:last + 6] == ["C", "V", "S8", "Y5", "A0", "O"], names
            times = [t for t, _ in self.told[-len(frames):]]
            late = [t - times[0] - at for t, (at, _) in zip(times, beat)]
            assert all(abs(l) < 0.045 for l in late), "the commands come out of their beat: %s" % late
            self.woken = i

    def answer(self, step):
        """What the operator types at the question of this step."""
        kind, r = self.steps[step]["action"]["do"], self.data["readings"][step]
        again = self.asked.get(step, 0)
        self.asked[step] = again + 1
        if kind.startswith("measure_"):
            return "" if again else as_a_meter_shows(kind, r["number"])
        if kind == "power":
            return "y" if r["done"] else "n"
        if kind == "flash":
            return "n"
        if kind == "operator":
            self.woken = step
            return "y" if r["seen"] else "n"
        raise AssertionError("no question belongs to `%s`" % kind)


def follow(station, data, serial, until=None, meddle=None):
    """Takes one board from its number to the verdict, or to step `until`. Returns
    what the script wrote. `meddle` may answer in place of the operator. Without a
    number the first question is on the screen already."""
    board = Board(station, data)
    text = ""
    if serial is not None:
        station.from_here = len(station.screen)
        station.type(serial)
    while True:
        if serial is not None or text:
            text += station.read(board)
        else:
            text = station.screen[station.from_here:]
        if NEXT_BOARD.search(text) or station.process.poll() is not None:
            return text
        step = station.step() or 0
        if until is not None and step >= until:
            return text
        answer = meddle(step, text) if meddle is not None else None
        station.type(board.answer(step) if answer is None else answer)


def check(condition, what, text=""):
    if not condition:
        raise AssertionError(what + ("\n--- the screen:\n" + text[-3000:] if text else ""))


def verdict(text, data, serial, station):
    """The script says about the board what the simulation says."""
    good = data["step"] is None
    check(("is good" if good else "is bad") in text, "%s: no verdict or a wrong one" % data["name"], text)
    if not good:
        check("Step %d," % (data["step"] + 1) in text, "%s: it fails at another step" % data["name"], text)
    row = station.rows()[-1]
    check(row[0] == serial and row[2] == ("PASS" if good else "FAIL"), "%s: the list says %s" % (data["name"], row[:4]))
    readings = [c for c in row[6 + len(station.plan.get("around", [])):] if c != ""]
    talk = sum(1 for s in station.steps[: len(data["readings"])] if s["action"]["do"] == "send")
    waits = [r for s, r in zip(station.steps, data["readings"]) if s["action"]["do"] == "expect"]
    silent = sum(1 for r in waits if not r.get("line"))
    check(len(readings) == len(data["readings"]) - talk - silent, "%s: readings are missing in the list: %s" % (data["name"], row))


# ---------------------------------------------------------------- the tests


def every_board(folder, boards):
    """Good ones pass, bad ones fail at the step the simulation names."""
    station = Station(folder)
    intro = station.read()
    check("Production test of" in intro and "P1" in intro, "no introduction", intro)
    for i, data in enumerate(boards):
        text = follow(station, data, "A%d" % i)
        verdict(text, data, "A%d" % i, station)
    station.type("q")
    end = station.read()
    good = sum(1 for b in boards if b["step"] is None)
    check("%d good, %d bad" % (good, len(boards) - good) in end, "the sum is wrong", end)
    if station.plan["unfelt"]:
        check("Plug a real cable into each of them on every finished device" in end, "nobody hears of the cable", end)
    check(station.process.returncode == 0, "it ends with %s" % station.process.returncode)
    check(len(station.rows()) == len(boards) + 1, "not one line for each board")
    station.close()


def limits(folder, boards):
    """A little below the lower limit and a little above the upper one is bad."""
    station = Station(folder)
    station.read()
    good = boards[0]["readings"]
    count = 0
    for i, s in enumerate(station.steps):
        low, high = s["action"].get("min"), s["action"].get("max")
        beyond = [] if high is None or high >= 1e9 else [high + abs(high) * 0.05]
        beyond += [low * 0.95] if low is not None and low > 0 else []
        for value in beyond:
            count += 1
            data = {"name": "%s reads %g" % (s["name"], value), "step": i, "readings": good[:i] + [{"number": value}]}
            verdict(follow(station, data, "L%d" % count), data, "L%d" % count, station)
    check(count > 1, "no step has limits")
    station.close()


def said(folder, boards):
    """A forbidden text is bad even if the right one follows. What has been said once
    does not count for a later step."""
    good = boards[0]["readings"]
    lines = [i for i, r in enumerate(good) if r.get("line")]
    if not lines:
        return
    last = lines[-1]

    def twice(plan):
        plan["steps"][last]["action"]["never"] = ["ERR"]
        plan["steps"].insert(last + 1, dict(plan["steps"][last]))

    station = Station(folder, change=twice)
    station.read()
    both = {"name": "says ERR, too", "step": last, "readings": good[:last] + [{"line": "ERR\r\n" + good[last]["line"]}]}
    verdict(follow(station, both, "S1"), both, "S1", station)
    once = {"name": "says it only once", "step": last + 1, "readings": good[: last + 1] + [{"line": None}]}
    verdict(follow(station, once, "S2"), once, "S2", station)
    fine = {"name": "says it twice", "step": None, "readings": good[: last + 1] + good[last:]}
    verdict(follow(station, fine, "S3"), fine, "S3", station)
    station.close()


def beside_the_jig(folder, boards):
    """A sensor is held against a thermometer, if there is one."""
    good = boards[0]["readings"]
    with open(os.path.join(folder, "plan.json"), encoding="utf-8") as f:
        plan = json.load(f)
    if not plan.get("compared"):
        return
    c = plan["compared"][0]
    step, k = c["step"], next(i for i, slope in enumerate(c["slopes"]) if slope)
    a = plan["around"][k]
    line = good[step]["line"]

    def says(value):
        """The first number of the line is the one that is compared."""
        check(c["number"] == 0, "the test does not know this plan")
        return {"line": re.sub(r"-?[0-9]+([.][0-9]+)?", "%d" % value, line, count=1)}

    def board(value, step=None):
        rest = [says(value) if i == c["step"] else r for i, r in enumerate(good)]
        return {"name": "says %g" % value, "step": step, "readings": rest if step is None else rest[: step + 1]}

    usual = a["usual"] * a["scale"]
    what = a["ask"]["what"]
    for lang, words in (("en", ("not a number", "holds for")), ("zh", ("看不懂", "只适用于"))):
        station = Station(folder, lang=lang)
        station.around = None
        intro = station.read()
        check(a["ask"]["what" if lang == "en" else "what_zh"] in intro.splitlines()[-1], "nobody is asked", intro)
        for trash, answer in (("warm", words[0]), ("-300", words[1]), ("999 %s" % a["symbol"], words[1])):
            station.type(trash)
            text = station.read()
            check(answer in text and not NEXT_BOARD.search(text), "it takes `%s`" % trash, text)
        station.type("%g%s" % (usual, a["symbol"]))
        check(NEXT_BOARD.search(station.read()), "it does not take the right one", station.screen)
        station.close()

    station = Station(folder)
    station.around = None
    station.read()
    station.type("%g" % usual)
    station.read()
    at = station.plan["around"].index(a) + 5
    verdict(follow(station, board(usual), "R1"), board(usual), "R1", station)
    check(station.rows()[0][at] == a["name"] + " around", "the list does not name it: %s" % station.rows()[0])
    check(station.rows()[-1][at].startswith("%g" % usual), "the list does not tell it: %s" % station.rows()[-1])
    asked = []

    def answer(text):
        def meddle(now, screen):
            if now != step or what not in screen.splitlines()[-1]:
                return None
            asked.append(screen)
            return text
        return meddle

    # Far off, and the room is as it was.
    for serial, far in (("R2", 5), ("R3", -5)):
        text = follow(station, board(usual + far, step), serial, meddle=answer(""))
        verdict(text, board(usual + far, step), serial, station)
        check("beside the jig good is" in text, "it does not say why", text)
    # Not the board has changed but the weather.
    text = follow(station, board(usual + 5), "R4", meddle=answer("%g" % (usual + 5)))
    verdict(text, board(usual + 5), "R4", station)
    check(len(asked) == 3, "it asks %d times" % len(asked))
    verdict(follow(station, board(usual + 5), "R5"), board(usual + 5), "R5", station)
    check(station.rows()[-1][at].startswith("%g" % (usual + 5)), "the list has the old one: %s" % station.rows()[-1])
    station.close()

    # Nobody has a thermometer.
    station = Station(folder)
    station.around = None
    station.read()
    station.type("")
    text = station.read()
    check("Not compared" in text, "it does not say what that means", text)
    verdict(follow(station, board(usual + 5), "N1"), board(usual + 5), "N1", station)
    check(station.rows()[-1][at] == "not compared", "the list hides it: %s" % station.rows()[-1])
    station.close()


def after_the_act(folder, boards):
    """What the board has said before somebody did something is no answer to that."""
    good = boards[0]["readings"]
    # Before it says 25, it says 99.
    steps = [i for i, r in enumerate(good) if re.search("=[0-9]+", r.get("line") or "")]
    if not steps:
        return
    last = steps[-1]
    line = good[last]["line"]
    early = {"line": line + "\r\n" + re.sub("=[0-9]+", "=99", line)}
    press = {"do": "operator", "prompt": "Press the button.", "acts": [[0.0, {"do": "pulse"}]], "sees": [], "seconds": 1.5}
    for act, reading in ((press, {"seen": True}), ({"do": "send", "text": "how warm"}, {"done": True})):

        def twice(plan):
            plan["steps"][last + 1: last + 1] = [{"name": "act", "action": act}, dict(plan["steps"][last])]

        station = Station(folder, change=twice)
        station.read()
        data = {"name": act["do"], "step": None, "readings": good[:last] + [early, reading, {"line": line}] + good[last + 1:]}
        verdict(follow(station, data, "T1"), data, "T1", station)
        station.close()


def one_way(folder, boards):
    """Nobody is asked to connect a line that no contact reaches."""
    if not any(r.get("line") for r in boards[0]["readings"]):
        return

    def deaf(plan):
        plan["serial"]["rx"] = None

    for change, wanted in ((None, "its TX to P"), (deaf, "Its TX stays free")):
        station = Station(folder, change=change)
        intro = station.read()
        check(wanted in intro, "wrong wires", intro)
        station.close()


def with_live_steps(plan):
    """The plan with two more steps after the supply: a current that may be nothing, and
    the voltage."""
    powered = next(i for i, s in enumerate(plan["steps"]) if s["action"]["do"] == "power")
    supply = plan["steps"][powered]["action"]
    current = {"do": "measure_supply_amps", "min": 0.0, "max": 0.02}
    volts = {"do": "measure_volts", "net": supply["net"], "min": 0.9 * supply["volts"], "max": 1.1 * supply["volts"]}
    steps = [{"name": "supply current", "action": current}, {"name": "supply voltage", "action": volts}]
    plan["steps"][powered + 1: powered + 1] = steps


def calls(station, good):
    """For each step that an instrument can do: its number, what the instrument is asked,
    and what it answers on a good board."""
    contact = {}
    for p in station.plan["probes"] + station.plan.get("in_plugs", []):
        contact.setdefault(p["net"], p["name"])
    ground = contact[station.plan["ground"]]
    names = {"measure_ohms": "ohms", "measure_farads": "farads", "measure_volts": "volts"}
    found = []
    for i, (s, r) in enumerate(zip(station.steps, good)):
        a = s["action"]
        if a["do"] in names:
            found.append((i, [names[a["do"]], contact[a.get("from", a.get("net"))], contact[a.get("to", station.plan["ground"])]], r["number"]))
        elif a["do"] == "measure_plugs":
            found.append((i, ["ohms", a["at"], a.get("against") or ground], r["number"]))
        elif a["do"] == "measure_drop":
            found.append((i, ["drop", ground, contact[a["net"]]], r["number"]))
        elif a["do"] == "measure_supply_amps":
            found.append((i, ["amps"], r["number"]))
        elif a["do"] == "power":
            found.append((i, ["power_on", contact[a["net"]], a["volts"], a["limit_amps"]], r["done"]))
    return found


def instruments(folder, boards):
    """Meters and a supply on a cable: nobody is asked for what they tell. Whoever has to
    step in for them hears of it, above all if the supply is still on."""
    station = Station(folder, change=with_live_steps, meters=METERS)
    station.read()
    powered = next(i for i, s in enumerate(station.steps) if s["action"]["do"] == "power")
    good = boards[0]["readings"]
    # One meter is a little off.
    live = [{"number": -2e-7}, {"number": station.steps[powered]["action"]["volts"]}]
    good = good[: powered + 1] + live + good[powered + 1:]
    plan = calls(station, good)
    ask, tell = [c[1] for c in plan], [c[2] for c in plan]
    check({c[0] for c in ask} >= {"ohms", "farads", "power_on", "amps", "volts"}, "not every instrument is asked: %s" % ask)
    before = sum(1 for c in plan if c[0] < powered)
    by_hand = "Switch the supply off"

    def play(serial, step, readings, answers, wanted, hands=()):
        """One board. The instruments hear `wanted`; only the steps `hands` ask somebody."""
        asked = []

        def meddle(step, text):
            if step in [c[0] for c in plan]:
                asked.append(step)

        data = {"name": serial, "step": step, "readings": readings}
        station.meters_say(*answers)
        text = follow(station, data, serial, meddle=meddle)
        verdict(text, data, serial, station)
        check(asked == list(hands), "%s: somebody is asked at steps %s" % (serial, asked), text)
        heard = station.meters_heard()
        check(heard == wanted, "%s: the instruments hear %s and not %s" % (serial, heard, wanted), text)
        return text

    text = play("good", None, good, tell + [None], ask + [["power_off"]])
    check(by_hand not in text, "the supply is off already", text)
    # A contact that touches at the second try.
    play("late", None, good, [math.inf] + tell + [None], ask[:1] + ask + [["power_off"]])
    # It is bad at the second try, too, and never gets any power.
    play("bad", plan[0][0], good[: plan[0][0]] + [{"number": 1.0}], [1.0, 1.0], ask[:1] * 2)
    # The supply gives up and is switched off at once.
    dead = good[:powered] + [{"done": False}]
    text = play("short", powered, dead, tell[:before] + [False, None], ask[: before + 1] + [["power_off"]])
    check(by_hand not in text, "the supply is off already", text)
    # It does not answer when it has to go off.
    text = play("stuck", None, good, tell + ["unplugged"], ask + [["power_off"]])
    check(by_hand in text, "nobody learns that the supply is still on", text)
    # Every kind of trouble, one after the other; somebody reads the meters instead.
    trouble = ["unplugged", "ERROR 7", math.nan, None]
    answers = [trouble[i % len(trouble)] for i in range(len(plan))] + ["unplugged"]
    text = play("torn", None, good, answers, ask + [["power_off"]], [c[0] for c in plan])
    check(text.count("does not answer") == len(plan) + 1, "it hides that an instrument does not answer", text)
    check(by_hand in text, "nobody learns that the supply is still on", text)
    # Who switches it on by hand is told to switch it off, whatever the instruments say.
    answers = tell[:before] + ["unplugged"] + tell[before + 1:] + [None]
    text = play("half", None, good, answers, ask + [["power_off"]], [powered])
    check(by_hand in text, "nobody learns that the supply is still on", text)

    def enough(step, text):
        return "stop" if step > powered else None

    station.meters_say(*tell, None)
    text = follow(station, {"name": "stopped", "step": None, "readings": good}, "stopped", meddle=enough)
    check("was not finished" in text and by_hand not in text, "it does not stop as it should", text)
    check(station.meters_heard()[-1] == ["power_off"], "the supply stays on", text)

    station.kill()
    plain = station.options
    for file, fine in ((METERS, True), ("def ohms(contact, ground:\n", False), ("def ohm(): pass\n", False), (None, False)):
        path = os.path.join(station.test, "meters.py")
        os.remove(path)
        if file is not None:
            with open(path, "w") as f:
                f.write(file)
        for options in [["--check"]] + ([] if fine else [[]]):
            station.options = plain + options
            station.start()
            text = station.read()
            check(station.process.poll() == (0 if fine else 1), "it ends with %s" % station.process.poll(), text)
            check(("power_off" if fine else "meters.py") in text and "Traceback" not in text, "it does not say what is wrong", text)
            os.close(station.keys)
    station.close()


def words(folder, boards):
    """An instrument that answers in words, and one that answers nonsense."""

    def only_ohms(plan):
        step = next(s for s in plan["steps"] if s["action"]["do"] == "measure_ohms")
        step["action"].update({"min": 1000.0, "max": None})
        plan["steps"] = [step]

    for answer, result in (("OL", "is good"), ("4.7k", "is good"), ("0.5", "is bad"), ("ERROR 7", None)):
        station = Station(folder, change=only_ohms)
        station.kill()
        with open(os.path.join(station.test, "bench.py"), "w") as f:
            f.write("def ohms(contact, ground):\n    return %r\n" % answer)
        with open(os.path.join(station.test, "station.json"), "w") as f:
            json.dump({"instruments": "bench.py"}, f)
        station.start()
        station.read()
        station.type("W1")
        text = station.read()
        if result is None:
            check(answer in text and "in ohms?" in text, "nobody is asked instead", text)
            station.type("5k")
            text, result = station.read(), "is good"
        check(result in text, "%s is read as something else" % answer, text)
        station.close()


def climbing(folder, boards):
    """A meter whose number climbs is read when the plan says so, by an instrument and by hand."""

    def climbs(plan):
        step = next(s for s in plan["steps"] if s["action"]["do"] == "measure_ohms")
        step["action"].update({"min": 1000.0, "max": None, "after_seconds": 1.5})
        plan["steps"] = [step]

    station = Station(folder, change=climbs)
    station.kill()
    with open(os.path.join(station.test, "bench.py"), "w") as f:
        f.write("import time\nfirst = []\ndef ohms(contact, ground):\n    first.append(time.monotonic())\n")
        f.write("    return 5000 if first[-1] - first[0] > 1 else 300\n")
    with open(os.path.join(station.test, "station.json"), "w") as f:
        json.dump({"instruments": "bench.py"}, f)
    station.start()
    station.read()
    station.type("W1")
    text = station.read()
    check("is good" in text, "it is read too soon", text)
    station.close()

    station = Station(folder, change=climbs)
    station.read()
    station.type("W1")
    text = station.read()
    check("for 1.5 s at least" in text, "nobody is told to wait", text)
    station.close()


def in_chinese(folder, boards):
    """A good and a bad board without a word of English, but for what the board says."""
    station = Station(folder, lang="zh")
    intro = station.read()
    check("出厂测试" in intro and "Production" not in intro, "not in Chinese", intro)
    text = follow(station, boards[0], "1")
    check("合格" in text and "不合格" not in text, "no verdict", text)
    text += follow(station, boards[1], "2")
    check("不合格" in text, "no verdict", text)
    english = [l for l in text.splitlines() if re.search(r"[A-Za-z]{3,} [a-z]+ [a-z]+", l)]
    check(not english, "English lines: %s" % english)
    station.close()


def nonsense(folder, boards):
    """Whatever is typed, the same question comes again, and the board still passes."""
    station = Station(folder)
    station.read()
    trash = ["", "abc", "-5", "4..7", "?", "é\x7f", "9" * 60, "1e999", "y y"]
    left = {}

    def meddle(step, text):
        rest = left.setdefault(step, list(trash))
        while rest:
            word = rest.pop()
            kind = station.steps[step]["action"]["do"]
            if kind.startswith("measure") and word in ("9" * 60, "1e999"):
                continue
            return word
        return None

    station.type("not a number of a board!")
    text = station.read()
    check("only" in text, "it takes any number", text)
    text = follow(station, boards[0], "B-1", meddle=meddle)
    check("is good" in text, "nonsense spoils a good board", text)
    os.write(station.keys, b"\xff\xfe\x80\n")
    text = station.read()
    check(station.process.poll() is None, "bytes that are no text end it", text)
    station.close()


def cable(folder, boards):
    """The serial cable comes off while the script listens."""
    if not station_listens(folder):
        return
    station = Station(folder)
    station.read()
    flash = next(i for i, s in enumerate(station.steps) if s["action"]["do"] == "flash")
    # Up to the last question before the firmware.
    text = follow(station, boards[0], "C1", until=flash - 1)
    station.unplug()
    station.type(Board(station, boards[0]).answer(flash - 1))
    text = station.read()
    check("cable came off" in text, "it does not notice that the cable is off", text)
    station.plug()
    text = follow(station, boards[0], "")
    check("is good" in text, "the board does not pass after the cable is back", text)
    check([r[2] for r in station.rows()[1:]] == ["PASS"], "the list: %s" % station.rows())
    station.close()


def station_listens(folder):
    with open(os.path.join(folder, "plan.json"), encoding="utf-8") as f:
        return json.load(f).get("serial") is not None


def tool(folder, boards):
    """The programming tool is not there; the operator names another one."""
    station = Station(folder, "--flash", "no-such-tool {image}", tool=False)
    if not any(s["action"]["do"] == "flash" for s in station.steps):
        station.close()
        return
    station.read()
    asked = []

    def meddle(step, text):
        if station.steps[step]["action"]["do"] != "flash":
            return None
        asked.append(text)
        return '"%s" "%s" write {image}' % (sys.executable, station.tool)

    text = follow(station, boards[0], "D1", meddle=meddle)
    check("cannot find the programming tool: `no-such-tool`" in text, "it does not say what is missing", text)
    check("is good" in text and len(asked) == 1, "the other tool does not work", text)
    # It remembers.
    station.kill()
    station.options = station.options[:4]
    station.start()
    station.read()
    text = follow(station, boards[0], "D2")
    check("is good" in text, "the command is forgotten", text)
    station.close()


def restart(folder, boards):
    """Somebody pulls the plug of the computer in the middle of a board."""
    station = Station(folder)
    station.read()
    follow(station, boards[0], "E7", until=len(station.steps) // 2)
    station.kill()
    station.start()
    text = station.read()
    check("E7 was not finished" in text, "the board is forgotten", text)
    text = follow(station, boards[0], None)
    check("E7 is good" in text, "the board does not pass", text)
    check([r[0] for r in station.rows()[1:]] == ["E7"], "the list: %s" % station.rows())
    station.close()


def image(folder, boards):
    """Another file than the one the plan was made with, and none at all."""
    station = Station(folder)
    files = [s["action"]["image"] for s in station.steps if s["action"]["do"] == "flash"]
    if files:
        path = os.path.join(station.top, files[0])
        station.kill()
        with open(path, "ab") as f:
            f.write(b"!")
        refuses(station, "is not the firmware")
        os.remove(path)
        refuses(station, "is missing")
    station.close()


def refuses(station, why):
    station.start()
    text = station.read()
    check(why in text and station.process.returncode == 1, "it goes on although the firmware %s" % why, text)
    os.close(station.keys)


def once_more(folder, boards):
    """A board with a number that has been there is asked about, and the next
    number is offered."""
    station = Station(folder)
    station.read()
    follow(station, boards[0], "X009")
    check("Enter for X010" in station.screen, "it does not count on", station.screen)
    station.type("X009")
    text = station.read()
    check("tested before: PASS" in text, "it does not know the board", text)
    station.type("n")
    station.read()
    station.close()


def any_number(plan):
    """Every number that the board says is right."""
    for s in plan["steps"]:
        for wanted in s["action"].get("numbers", []):
            wanted.update({"min": None, "max": None})


def practice(folder, boards, change=None):
    """What the screen shows in practice leads to the right verdict, and nothing of
    it gets into the list of real boards."""
    station = Station(folder, "--practise", "11", change=change)
    station.read()
    known = {}
    for serial in range(1, 9):
        station.type("")
        text = ""
        while True:
            text += station.read()
            if NEXT_BOARD.search(text):
                break
            last = [l for l in text.splitlines() if ">>" in l][-1]
            shown = re.search(r"shows (.*)$", last)
            if "open" in last:
                answer = "OL"
            elif "stays there" in last or "as asked" in last:
                answer = "y"
            elif "drops" in last or "not so" in last:
                answer = "n"
            elif "The same" in last:
                answer = ""
            else:
                answer = shown.group(1)
            station.type(answer)
        check("Your verdict is right" in text, "practice leads to a wrong verdict", text)
        known["bad" if "This was a bad board" in text else "good"] = True
    check(len(known) == 2, "practice shows only %s boards" % list(known))
    check(all("practice" in f for f in os.listdir(station.test) if f.startswith("results-")), "practice is in the list")
    station.close()


def practice_with_any_number(folder, boards):
    practice(folder, boards, any_number)


def main():
    folder = sys.argv[1]
    with open(os.path.join(folder, "boards.json"), encoding="utf-8") as f:
        boards = json.load(f)
    good = [b for b in boards if b["step"] is None]
    check(good, "there is no good board")
    tests = [
        every_board, limits, said, beside_the_jig, after_the_act, one_way, instruments, words, climbing, in_chinese, nonsense, cable, tool, image,
        restart, once_more, practice, practice_with_any_number,
    ]
    wanted = sys.argv[2:]
    boards = good + [b for b in boards if b["step"] is not None]

    def play(test):
        start = time.time()
        test(folder, boards)
        return "%-24s %5.1f s" % (test.__name__, time.time() - start)

    # Each has a station of its own, and all of them mostly wait.
    with ThreadPoolExecutor(4) as crew:
        for line in crew.map(play, [t for t in tests if not wanted or t.__name__ in wanted]):
            print(line, flush=True)


if __name__ == "__main__":
    main()
