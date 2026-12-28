"""Who may order the board, and that it stops: hand.py WIRE NIHILO BOARD, as board.py. This one plays the page as well, which a program that means no harm does not do."""

import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

from guest import Guest

_, wire, nihilo, there = sys.argv
board = subprocess.Popen([nihilo, "sim", "alone", "--live=600"], cwd=there, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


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


def hears(until, seconds=10):
    """What the board has to say, until `until` holds. When that was."""
    global said, held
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
    return time.monotonic()


def orders_it(text):
    got = brain.ask(do="order", send=text.encode().hex())
    assert "error" not in got, got
    hears(lambda: got["order"] in orders)
    return orders[got["order"]]


def lit():
    """What the board itself says of its lamp."""
    global said
    said = ""
    assert orders_it("?")["taken"]
    hears(lambda: "\n" in said)
    return {"lit\n": True, "dark\n": False}[said]


class Pressed(threading.Thread):
    """The finger on the button: a sign ten times a second, as the page sends them."""

    presses = 0

    def __init__(self, stays=True):
        super().__init__(daemon=True)
        Pressed.presses += 1
        self.press, self.stays = Pressed.presses, True
        self.start()

    def run(self):
        while self.stays:
            page.ask(do="hold", hand=word, press=self.press)
            time.sleep(0.1)

    def stops(self):
        self.stays = False
        self.join()


# With the board there, a program alone gets nowhere.
while not (now := other.ask(do="now")["real"])["right"]:
    time.sleep(0.2)
code, why = brain.refused(do="order", send="31")
assert code == "T019" and "nobody holds the button" in why, why
assert brain.refused(do="hold", hand="0" * 32, press=1)[0] == "T016"
assert now["held"] is False

# While somebody holds it the one who commands may, and only that one.
finger = Pressed()
hears(lambda: held)
assert orders_it("1")["taken"] and lit()
assert "commands" in other.refused(do="order", send="30")[1]
assert other.refused(do="hold", hand=word, press=9)[1] == "somebody holds the button on another page"
time.sleep(0.6)
assert lit(), "as long as it is held"

# Let go, in the words of the page.
finger.stops()
page.ask(do="let_go")
hears(lambda: not held, 1)
assert "nobody holds the button" in brain.refused(do="order", send="31")[1]
finger = Pressed()
hears(lambda: held)
assert not lit(), "the board has stopped by itself, and what was ordered before is not done again"

# The page hangs: no word any more, and nobody has said that the finger is gone.
assert orders_it("1")["taken"] and lit()
finger.stops()
since = time.monotonic()
waited = hears(lambda: not held, 2) - since
assert waited < 0.5, waited

# Whoever commands says nothing for more than a second: the button alone is not enough, and has to be pressed once more.
finger = Pressed()
hears(lambda: held)
assert orders_it("1")["taken"]
hears(lambda: not held, 3)
late = brain.ask(do="order", send="31")
hears(lambda: late["order"] in orders)
assert not orders[late["order"]]["taken"] and orders[late["order"]]["error"][0]["code"] == "T019", orders
finger.stops()
page.ask(do="let_go")
finger = Pressed()
brain.ask(do="take")
hears(lambda: held)
assert not lit()

# The board starts anew while the button is held.
assert orders_it("1")["taken"] and lit()
board.kill()
board.wait()
board = subprocess.Popen([nihilo, "sim", "alone", "--live=600"], cwd=there, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
while not other.ask(do="now")["real"]["right"]:
    time.sleep(0.2)
time.sleep(0.5)
brain.ask(do="take")
assert other.ask(do="now")["real"]["held"] is False, "the old press counts no more"
finger.stops()
board.kill()
board.wait()
