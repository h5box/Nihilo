"""What the README of a board with one light has people do once it is there: shines.py WIRE. The page is open, somebody holds its button and types `1`, lets go, presses anew, and types `1` and `0`."""

import sys
import threading
import time
import urllib.request

from guest import Guest

_, wire = sys.argv
at = wire.replace("ws:", "http:").removesuffix("wire") + "hand"
word = urllib.request.urlopen(urllib.request.Request(at, headers={"Sec-Fetch-Site": "same-origin"})).read().decode()
page, brain = Guest(wire), Guest(wire)


def real():
    return brain.ask(do="now")["real"]


def until(what, seconds=20):
    end = time.monotonic() + seconds
    while not what(now := real()):
        assert time.monotonic() < end, now
        time.sleep(0.02)
    return now


def lit(wanted):
    return lambda now: now["values"][[c["name"] for c in now["channels"]].index("lit")] == wanted


class Finger(threading.Thread):
    def __init__(self, press):
        super().__init__(daemon=True)
        self.press, self.stays = press, True
        self.start()

    def run(self):
        begins = True
        while self.stays:
            page.ask(do="hold", hand=word, press=self.press, begins=begins)
            begins = False
            time.sleep(0.1)

    def goes(self):
        self.stays = False
        self.join()
        page.ask(do="let_go")


now = until(lambda now: now["right"] and now["values"], 60)
assert lit(0)(now)
press = 0


def held(*deeds):
    """A sign that a crowded computer has brought too late stops the board, as it should: then it is pressed once more."""
    global press
    for _ in range(20):
        press += 1
        finger = Finger(press)
        try:
            until(lambda now: now["held"])
            for text, wanted in deeds:
                brain.ask(do="order", send=text.encode().hex())
                until(lit(wanted), 3)
            return finger
        except AssertionError:
            if real()["held"]:
                raise
            finger.goes()
            until(lambda now: not now["held"])
    raise AssertionError("this computer has no time at all")


held(("1", 1)).goes()
until(lit(0))
held(("1", 1), ("0", 0), ("1", 1)).goes()
until(lit(0))
# It says a row every 50 ms: some more, to be held against the simulation.
time.sleep(1)
