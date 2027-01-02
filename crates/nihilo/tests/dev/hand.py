"""Who may order the board, and that it stops: hand.py WIRE NIHILO BOARD, as board.py, with relay.py between BOARD/build/live/term and BOARD/late. This one plays the page as well, which a program that means no harm does not do."""

import atexit
import os
import signal
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

from guest import Guest

_, wire, nihilo, there = sys.argv
relay = subprocess.Popen([sys.executable, os.path.join(os.path.dirname(__file__), "relay.py"), f"{there}/build/live/term", f"{there}/late"])
board = subprocess.Popen([nihilo, "sim", "alone", "--live=600"], cwd=there, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
atexit.register(lambda: (relay.kill(), board.kill()))


def hand(**head):
    at = wire.replace("ws:", "http:").removesuffix("wire") + "hand"
    try:
        return urllib.request.urlopen(urllib.request.Request(at, headers=head)).read().decode()
    except urllib.error.HTTPError as e:
        return e.code


assert hand() == 403 and hand(**{"Sec-Fetch-Site": "cross-site"}) == 403
word = hand(**{"Sec-Fetch-Site": "same-origin"})
assert len(word) == 32 and word not in wire

page, brain, other = Guest(wire), Guest(wire), Guest(wire)
brain.ask(do="listen")
said, orders, held = "", {}, False
# Whether the board has said that it stopped by itself, and how often it has.
stopped, stops = False, 0


def hears(until, seconds=10):
    """What the board has to say, until `until` holds. When that was."""
    global said, held, stops, stopped
    end = time.monotonic() + seconds
    while not until():
        if time.monotonic() > end:
            raise AssertionError(f"it does not come: {said!r}, {orders}, held {held}")
        try:
            brain.take(0.05)
        except TimeoutError:
            pass
        while brain.told:
            t = brain.told.pop(0)
            if t["told"] == "real-heard":
                said += bytes.fromhex(t["heard"]).decode()
            elif t["told"] == "real-order":
                orders[t["order"]] = t
            elif t["told"] == "real":
                held = t["held"]
                stops += t["stopped"] and not stopped
                stopped = t["stopped"]
    return time.monotonic()


def record():
    with open("build/dev/real/1.jsonl") as lines:
        return lines.readlines()


def rows_of_a_start(lines):
    """So many rows stand behind the line in which a board says who it is."""
    here = next((i for i, line in enumerate(lines) if '"here"' in line), len(lines))
    return sum('"row"' in line for line in lines[here:])


def listens(seconds):
    end = time.monotonic() + seconds
    hears(lambda: time.monotonic() > end)


def orders_it(text):
    got = brain.ask(do="order", send=text.encode().hex())
    assert "error" not in got, got
    hears(lambda: got["order"] in orders)
    return orders[got["order"]]


def takes(text):
    got = orders_it(text)
    assert got["taken"] is True, got


def lit():
    """What the board itself says of its lamp."""
    global said
    said = ""
    takes("?")
    hears(lambda: "\n" in said)
    return {"lit\n": True, "dark\n": False}[said]


class Pressed(threading.Thread):
    """The finger on the button: a sign ten times a second, as the page sends them."""

    presses = 0

    def __init__(self):
        super().__init__(daemon=True)
        Pressed.presses += 1
        self.press, self.stays, self.longest = Pressed.presses, True, 0
        self.start()

    def run(self):
        before, begins = time.monotonic(), True
        while self.stays:
            since = time.monotonic()
            page.ask(do="hold", hand=word, press=self.press, begins=begins)
            begins = False
            # No longer than this it can have been for who takes the signs.
            self.longest, before = max(self.longest, time.monotonic() - before), since
            time.sleep(0.1)

    def stops(self):
        self.stays = False
        self.join()


def released(finger):
    """In the words of the page."""
    finger.stops()
    page.ask(do="let_go")
    hears(lambda: not held)


def pressed(deeds=lambda: None):
    """The button is pressed, and then the deeds are done while it is held. A crowded computer lets a sign come too late: only if it has been told that nobody
    holds the button any more, and the board itself has said that it stopped or the signs of this program were more than the 0.25 s apart that `nihilo dev` waits, are they done once more under another
    press. Whatever else goes wrong is wrong."""
    for _ in range(20):
        before, finger = stops, Pressed()
        try:
            hears(lambda: held)
            deeds()
            return finger
        except AssertionError:
            listens(0.3)
            if held or (stops == before and finger.longest <= 0.25):
                print(f"{stops - before} stops, a sign took {finger.longest:.2f} s, and the record ends so:", *[line for line in record() if '"row"' not in line][-60:], sep="\n")
                raise
            print(f"once more: the board has stopped {stops - before} times, a sign took {finger.longest:.2f} s")
            released(finger)
            brain.ask(do="take")
    raise AssertionError("this computer has no time at all")


def shines():
    takes("1")
    assert lit()


def wheels():
    """What the board itself says that it has been told."""
    return other.ask(do="now")["real"]["values"][3:5]


def drives(**numbers):
    got = brain.ask(do="order", numbers=numbers)
    assert "error" not in got, got
    hears(lambda: got["order"] in orders and wheels() == list(numbers.values()))
    assert orders[got["order"]]["taken"] is True, orders


def is_dark():
    assert not lit()


# With the board there, a program alone gets nowhere.
while not (now := other.ask(do="now")["real"])["right"]:
    time.sleep(0.2)
code, why = brain.refused(do="order", send="31")
assert code == "T019" and "nobody holds the button" in why, why
assert brain.refused(do="hold", hand="0" * 32, press=1)[0] == "T016"
assert now["held"] is False
wheel = {"unit": "rad/s", "least": -5, "most": 5}
assert now["hears"] is True and now["takes"] == [{"name": "left", **wheel}, {"name": "right", **wheel}], now

# While somebody holds it the one who commands may, and only that one.
def commands():
    shines()
    assert "commands" in other.refused(do="order", send="30")[1]
    assert other.refused(do="hold", hand=word, press=9)[1] == "somebody holds the button on another page"
    time.sleep(0.6)
    assert lit(), "as long as it is held"
    # By their names, and both or none.
    drives(left=1.5, right=-1.25)
    for wrong, why in [({"left": 0, "right": 5.01}, "-5 to 5 rad/s for `right`"), ({"middle": 1}, "no number `middle`"), ({}, "has no number")]:
        got = brain.ask(do="order", numbers=wrong)
        hears(lambda: got["order"] in orders)
        said = orders[got["order"]]
        assert said["taken"] is False and said["error"][0]["code"] == "T019" and why in said["error"][0]["message"], (wrong, said)
    assert brain.refused(do="order", numbers={"left": 0}, send="30")[0] == "T016"
    assert wheels() == [1.5, -1.25]


finger = pressed(commands)

# Let go.
finger.stops()
page.ask(do="let_go")
hears(lambda: not held, 1)
assert "nobody holds the button" in brain.refused(do="order", send="31")[1]


# The board has stopped by itself, and what was ordered before is not done again.
def anew():
    is_dark()
    shines()


# The connection of the page breaks while somebody presses, and it comes back at once and goes on as if nothing had been. Nobody knows whether the finger is still there: that is no press.
finger = pressed(anew)
finger.stops()
page.wire.close()
page = Guest(wire)
for _ in range(8):
    code, why = page.refused(do="hold", hand=word, press=finger.press)
    assert code == "T019" and "has not been pressed" in why, why
    listens(0.1)
assert not held and not other.ask(do="now")["real"]["held"]
# That the lamp is dark the next press sees first.
brain.ask(do="take")

# The page hangs: no word any more, and nobody has said that the finger is gone.
finger = pressed(anew)
finger.stops()
since = time.monotonic()
waited = hears(lambda: not held, 2) - since
assert waited < 0.5, waited
# It goes on, and the finger has never moved: that it has to, somebody has to be told.
for _ in range(3):
    code, why = page.refused(do="hold", hand=word, press=finger.press)
    assert code == "T019" and "counts as let go" in why, why
    listens(0.1)
assert not held

# Whoever commands says nothing for more than a second: the button alone is not enough, and has to be pressed once more.
finger = pressed(anew)
hears(lambda: not held, 3)
late = brain.ask(do="order", send="31")
hears(lambda: late["order"] in orders)
assert not orders[late["order"]]["taken"] and orders[late["order"]]["error"][0]["code"] == "T019", orders
released(finger)
brain.ask(do="take")

# Nothing gets to the board for a while, though the finger stays where it is, and then all of it at once: the machine has stopped by itself, says so, and does not go on before the button is pressed
# once more. The lamp is dark, for the record does not know when the signs got there.
def darkens():
    anew()
    takes("0")
    is_dark()


def stands_still():
    darkens()
    before = stops
    relay.send_signal(signal.SIGUSR1)
    try:
        # An order, too, stands still. The simulated board may be several times slower than the clock before it has waited long enough.
        number = brain.ask(do="order", send="31")["order"]
        while stops == before and held:
            brain.ask(do="take")
            listens(0.1)
    finally:
        relay.send_signal(signal.SIGUSR2)
    assert stops > before
    # The board says that it has not taken it, if it says so within the second in which that is waited for. Nobody mixes up the two.
    hears(lambda: number in orders)
    got = orders[number]
    why = {False: "has not taken this order", None: "nobody knows"}[got["taken"]]
    assert got["error"][0]["code"] == "T019" and why in got["error"][0]["message"], got


finger = pressed(stands_still)
hears(lambda: not held)
assert stopped
for _ in range(5):
    # Whoever says nothing for a second commands no more.
    brain.ask(do="take")
    listens(0.1)
assert stopped and not held
refusal = orders_it("1")["error"][0]
assert refusal["code"] == "T019" and "stopped by itself" in refusal["message"] and "press it once more" in refusal["help"], refusal
assert other.ask(do="now")["real"]["stopped"] is True
released(finger)
finger = pressed(anew)
assert not stopped

# The board starts anew while the button is held.
board.kill()
board.wait()
before_that = len(record())
board = subprocess.Popen([nihilo, "sim", "alone", "--live=600"], cwd=there, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
while not other.ask(do="now")["real"]["right"]:
    time.sleep(0.2)
# `nihilo compare` finds a second start only if this one has said something, and half a second of a crowded computer may be too short for that.
end = time.monotonic() + 60
while rows_of_a_start(record()[before_that:]) < 50:
    assert time.monotonic() < end, "the record has nothing of the second start"
    time.sleep(0.05)
brain.ask(do="take")
assert other.ask(do="now")["real"]["held"] is False, "the old press counts no more"
finger.stops()
board.kill()
board.wait()
