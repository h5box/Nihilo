"""A board with an STM32F103 on a serial cable, from the reset on: boots.py NIHILO BOARD LINK. Behind LINK is a port at which first the boot loader of the chip answers, played after AN3155 Rev 22 alone:
what ST has written is neither read nor run. It lets go of a program only if that is, byte by byte, what `nihilo firmware` makes of the source in BOARD; then `nihilo sim --live` plays the board from
there on, at the same port. What it has seen goes to BOARD/booted."""

import os
import select
import signal
import subprocess
import sys
import termios
import time
import tty
from pathlib import Path

_, nihilo, there, link = sys.argv
RAM, SIZE, OWN = 0x2000_0000, 20 << 10, 0x200
ACK, NACK = b"\x79", b"\x1f"
# Get, Get ID, Read, Go, Write
KNOWN = {0x00, 0x02, 0x11, 0x21, 0x31}

subprocess.run([nihilo, "firmware"], cwd=there, check=True, stdout=subprocess.DEVNULL)
(image,) = Path(there, "build/firmware").glob("*.bin")
image = image.read_bytes()

mine, other = os.openpty()
tty.setraw(other)
os.symlink(os.ttyname(other), link + ".new")
os.replace(link + ".new", link)


def line():
    """Rate and parity at which the other end speaks now, by parity.c: the chip hears nothing that comes in another way."""
    return Path(there, "parity").read_text().splitlines()[-1]


def takes(count):
    got = b""
    while len(got) < count:
        got += os.read(mine, count - len(got))
    return got


def says(what):
    os.write(mine, what)


def checked(count):
    """So many bytes and the exclusive or of them all."""
    got = takes(count)
    total = 0
    for byte in got + takes(1):
        total ^= byte
    return got if total == 0 else None


# Nobody has pressed the reset yet: two knocks are for nobody.
takes(2)
assert takes(1) == b"\x7f"
assert line() == "57600 even", "AN3155, 1: even parity"
says(ACK)
ram, used = bytearray(b"\xa5" * SIZE), []
while True:
    code, inverse = takes(2)
    if code ^ inverse != 0xFF or code not in KNOWN:
        says(NACK)
        continue
    used.append(code)
    says(ACK)
    if code == 0x00:
        says(bytes([11, 0x22, 0x00, 0x01, 0x02, 0x11, 0x21, 0x31, 0x43, 0x63, 0x73, 0x82, 0x92]) + ACK)
        continue
    if code == 0x02:
        says(bytes([1, 0x04, 0x10]) + ACK)
        continue
    at = checked(4)
    at = int.from_bytes(at, "big") - RAM if at else -1
    if not OWN <= at < SIZE:
        says(NACK)
        continue
    says(ACK)
    if code == 0x21:
        break
    if code == 0x11:
        count, inverse = takes(2)
        assert count ^ inverse == 0xFF
        says(ACK + ram[at : at + count + 1])
    else:
        # The sum goes over the count as well.
        count = takes(1)[0]
        got = takes(count + 2)
        total = count
        for byte in got:
            total ^= byte
        assert total == 0 and (count + 1) % 4 == 0 and at + count < SIZE
        ram[at : at + count + 1] = got[:-1]
        says(ACK)

here = ram[OWN : OWN + len(image)]
assert at == OWN and here == image, "what has come is not the program of this source"
assert ram[:OWN] == b"\xa5" * OWN and set(ram[OWN + len(image) + 3 :]) == {0xA5}, "something else has been written"
Path(there, "booted").write_text(" ".join(f"{c:02x}" for c in dict.fromkeys(used)))

board = subprocess.Popen([nihilo, "sim", "alone", "--live=600"], cwd=there, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def over(*_):
    board.kill()
    sys.exit(0)


signal.signal(signal.SIGTERM, over)
port = f"{there}/build/live/pc"
while not os.path.exists(port):
    assert board.poll() is None
    time.sleep(0.02)
chip = os.open(port, os.O_RDWR | os.O_NOCTTY)
tty.setraw(chip, termios.TCSANOW)
while True:
    ready, _, _ = select.select([chip, mine], [], [])
    for end, goes in ((chip, mine), (mine, chip)):
        if end in ready:
            try:
                what = os.read(end, 4096)
            except OSError:
                over()
            if end == mine:
                assert line() == "115200 none", "the program speaks without parity"
            os.write(goes, what)
