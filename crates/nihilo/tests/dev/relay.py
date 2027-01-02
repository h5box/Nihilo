"""A cable that can be late: relay.py PORT LINK. Behind LINK is a port that is there as long as PORT is, and hands on what either has to say. SIGUSR1: what is said to PORT stands still from now on;
SIGUSR2: all of it comes at once, and goes on. It says so when it has heard of either."""

import os
import select
import signal
import sys
import termios
import time
import tty

_, port, link = sys.argv
late = False


def is_late(sign, _):
    global late
    late = sign == signal.SIGUSR1
    os.write(1, b"late\n" if late else b"on time\n")


signal.signal(signal.SIGUSR1, is_late)
signal.signal(signal.SIGUSR2, is_late)


def raw(end):
    # Without throwing away what has come already.
    tty.setraw(end, termios.TCSANOW)
    how = termios.tcgetattr(end)
    how[4] = how[5] = termios.B115200
    termios.tcsetattr(end, termios.TCSANOW, how)


def hands_on(board, mine):
    waits = b""
    while True:
        ready, _, _ = select.select([board, mine], [], [], 0.01)
        if board in ready:
            said = os.read(board, 4096)
            if not said:
                return
            os.write(mine, said)
        if mine in ready:
            waits += os.read(mine, 4096)
        if waits and not late:
            os.write(board, waits)
            waits = b""


while True:
    try:
        board = os.open(port, os.O_RDWR | os.O_NOCTTY)
    except OSError:
        time.sleep(0.05)
        continue
    # Kept open here as well, or nobody could read before somebody else has it open.
    mine, other = os.openpty()
    try:
        raw(board)
        raw(other)
        os.symlink(os.ttyname(other), link + ".new")
        os.replace(link + ".new", link)
        hands_on(board, mine)
    except OSError:
        pass
    if os.path.islink(link):
        os.unlink(link)
    for end in (board, mine, other):
        os.close(end)
