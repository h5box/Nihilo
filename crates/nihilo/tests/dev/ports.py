"""A program that knows of serial ports only, beside guests of the wire: ports.py WIRE. The device is that of registry/firmware/live/test, which answers a frame."""

import binascii
import json
import os
import pathlib
import re
import select
import subprocess
import sys
import time

from guest import Guest, save

_, wire, nihilo = sys.argv
g = Guest(wire)
at = pathlib.Path("build/live/term").absolute()
assert g.hello["ports"] == {"term": str(at)}, g.hello["ports"]
g.ask(do="listen")
port = os.open(at, os.O_RDWR | os.O_NOCTTY)


def heard(seconds):
    """What comes in that time, or until there is some."""
    end, said = time.monotonic() + seconds, b""
    while not said and (left := end - time.monotonic()) > 0:
        if select.select([port], [], [], left)[0]:
            said = os.read(port, 65536)
    return said


def asks(before=b""):
    """Who is there? Without zeros one piece is enough. The board has to say who it is: that frame begins with its length and H, its version, that it has said so before and takes words, and that it says five numbers and takes two.
    The zero in front of it ends the frame `before` it, and may have come with that one."""
    question = b"?" + binascii.crc_hqx(b"?", 0xFFFF).to_bytes(2, "little")
    assert 0 not in question
    os.write(port, b"\0" + bytes([len(question) + 1]) + question + b"\0")
    said, end = before[-1:], time.monotonic() + 1
    while time.monotonic() < end:
        said += heard(0.1)
    assert re.search(rb"\0.H\x02\x04\x05\x02", said, re.DOTALL), (len(said), said[:80], g.told)


# It says its numbers to whoever listens, and hears once its firmware runs.
while g.ask(do="step", seconds=0.1)["seconds"] < 0.5:
    pass
before = heard(5)
assert before
asks(before)
assert g.wait("commands")["who"] == 0
# After a second of silence it commands no more, and from the next byte on it does again.
assert g.wait("commands")["who"] is None
os.write(port, b"\0")
assert g.wait("commands")["who"] == 0
assert "a program at a port commands" in g.refused(do="step", seconds=0, send={"term": "00"})[1]

# While somebody else commands it gets nowhere, and that is said once.
g.ask(do="take")
end = time.monotonic() + 1.5
while time.monotonic() < end:
    os.write(port, b"\0")
    g.ask(do="step", seconds=0.02, send={"term": "00"})
told = [t for t in g.told if t["told"] == "ports"]
assert len(told) == 1 and told[0]["refused"] == ["term"] and told[0]["who"] == g.hello["you"], told
g.told.clear()
g.ask(do="give")
asks()

# A source that is saved leaves the cable plugged in.
source = pathlib.Path("main.nhl")
save(source, source.read_text().replace("rbot: Res(10k)", "rbot: Res(12k)"))
g.wait("new", 300)
asks()
assert at.exists()
assert not [t for t in g.told if t["told"] == "ports"], g.told

# Whoever types it a second time hears that it is so.
now = json.loads(subprocess.run([nihilo, "--json", "dev", "--ports", "--lan"], capture_output=True, text=True).stdout)
assert now["not_heeded"] == ["--lan"] and now["how"]["ports"], now
print("a port as good as the wire")
