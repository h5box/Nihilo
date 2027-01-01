"""A board on a port beside the simulated one: board.py WIRE NIHILO BOARD, in the directory of the device. The port is a pseudo terminal behind which
`nihilo sim --live` plays the board, in the directory BOARD.
"""

import math
import pathlib
import subprocess
import sys

from guest import Guest, save

_, wire, nihilo, there = sys.argv


def plugged():
    return subprocess.Popen([nihilo, "sim", "alone", "--live=600"], cwd=there, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


g = Guest(wire)
g.ask(do="listen")


def until(is_, right=None):
    """The next word that it is so."""
    while True:
        while g.told:
            t = g.told.pop(0)
            if t["told"] == "real" and t["is"] == is_ and right in (None, t["right"]):
                return t
        g.take(60)


def rows(number, count):
    g.rows.clear()
    while sum(r[0] == number for r in g.rows) < count:
        g.take(60)
    return [r[2] for r in g.rows if r[0] == number]


# It is not there yet, and that is no reason not to begin.
first = g.hello["real"]
assert first["is"] == "closed" and first["error"][0]["code"] == "T020" and "again each second" in first["error"][0]["help"], first
board = plugged()
here = until("here")
assert here["right"] is True and here["error"] is None, here
assert here["channels"] == [{"name": "volts VSENSE", "unit": "V"}, {"name": "volts V3V3", "unit": "V"}, {"name": "lit", "unit": ""}, {"name": "left", "unit": "rad/s"}, {"name": "right", "unit": "rad/s"}], here

# The supply of the simulated one stands at another voltage than that of the board on the table.
assert "error" not in g.ask(do="step", seconds=0.1, set={"main.volts": 3.3})
got = g.ask(do="rows", of=["volts VSENSE", "real volts VSENSE", "real volts V3V3", "volts V3V3"], every=0.02)
assert got["columns"] == ["volts VSENSE", "real volts VSENSE", "real volts V3V3", "volts V3V3"], got
simulated, real, supply, simulated_supply = rows(got["rows"], 20)[-1]
# Both play the same device. Its reference is good to 2 %.
assert abs(real - simulated) < 0.03 * simulated and abs(supply - simulated_supply) < 0.03 * supply, g.rows[-1]
assert g.refused(do="rows", of=["real volts NOBODY"], every=0.02) == ("T016", "the board does not say `volts NOBODY`")

now = g.ask(do="now")["real"]
assert now["age"] < 1 and all(abs(a - b) < 0.03 * b for a, b in zip(now["values"][:2], now["simulated"])), now
# What only its program knows the simulation has nothing for.
assert now["simulated"][2] is None and now["values"][2] == 0, now

board.kill()
board.wait()
gone = until("closed")
assert gone["error"][0]["code"] == "T020" and gone["values"] is None, gone
last = rows(got["rows"], 20)[-1]
assert math.isnan(last[1]) and math.isnan(last[2]) and last[0] > 1, "the simulated one goes on, and nothing old is shown"

board = plugged()
again = until("here")
assert again["right"] is True, again
assert abs(rows(got["rows"], 20)[-1][2] - 3.3) < 0.1
# Something else is saved, and the board has the program of before.
main = pathlib.Path("main.c")
save(main, main.read_text().replace("next += 10", "next += 20"))
other = until("here", right=False)
assert "another program" in other["text"], other
assert not math.isnan(rows(got["rows"], 5)[-1][2]), "it is looked at all the same"
said = subprocess.run([nihilo, "dev"], stdout=subprocess.PIPE, check=True).stdout.decode()
assert "it runs another program than this source makes; its numbers are shown all the same: volts VSENSE 1.6" in said, said
board.kill()
board.wait()
