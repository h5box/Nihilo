"""A board in the simulated network beside the simulated one: radio.py WIRE NIHILO ADDRESS, in the directory of the device."""

import re
import socket
import subprocess
import sys

from guest import Guest

_, wire, nihilo, address = sys.argv
g = Guest(wire)
g.ask(do="listen")
g.ask(do="play", scenario="alone")


def real(like):
    """The next word that it is so."""
    while True:
        while g.told:
            t = g.told.pop(0)
            if t["told"] == "real" and all(t[k] == v for k, v in like.items()):
                return t
        g.take(120)


here = g.hello["real"] if g.hello["real"]["is"] == "here" else real({"is": "here"})
assert here["right"] and here["far"] and here["look_only"] and not here["held"], here
assert [c["name"] for c in here["channels"]] == ["volts VSENSE", "volts V3V3", "callers"], here
got = g.ask(do="rows", of=["real volts VSENSE", "volts VSENSE"], every=0.05)
while True:
    g.take(60)
    if g.rows and abs(g.rows[-1][2][0] - 1.2) < 0.02:
        break
g.ask(do="stop", rows=got["rows"])

# Nobody moves it, and it is said why.
code, why = g.refused(do="order", send="31")
assert code == "T019" and "through a network" in why, why

# Another computer comes while this one looks: it is turned away, and changes nothing.
host, port = address.strip().removeprefix("socket://").rsplit(":", 1)
with socket.create_connection((host, int(port)), 10) as other:
    other.settimeout(10)
    assert other.recv(1) == b""
said = subprocess.run([nihilo, "dev"], stdout=subprocess.PIPE, check=True).stdout.decode()
assert "it runs the program of this source" in said, said
assert abs(float(re.search(r"volts VSENSE ([0-9.]+) V", said)[1]) - 1.2) < 0.005, said

# It goes on for a while, longer than a board waits for a computer that says nothing.
seconds = g.ask(do="now")["real"]["seconds"]
while (now := g.ask(do="now")["real"])["seconds"] < seconds + 5:
    assert now["is"] == "here", now
assert now["values"][2] == 1, "it has always been the same caller"
