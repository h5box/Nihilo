"""The two control lines of the board's own USB port, the way Windows really sends them."""
import time

import serial
from serial.tools import list_ports


# An ESP32-C3 on its own USB, and the serial port of an ST-LINK, such as the one on a NUCLEO board
BOARDS = {(0x303A, 0x1001)} | {(0x0483, pid) for pid in (0x374B, 0x374E, 0x374F, 0x3753, 0x3754)}


def port():
    found = [p.device for p in list_ports.comports() if (p.vid, p.pid) in BOARDS]
    if len(found) != 1:
        raise SystemExit(f"one ESP32-C3 on its own USB or one ST-LINK is expected, found {found}")
    return found[0]


def opened(name=None):
    s = serial.Serial()
    s.port, s.baudrate, s.timeout = name or port(), 115200, 0
    # With none at all the first write fails on Windows while the port is quiet.
    s.write_timeout = 2
    s.dtr = s.rts = False
    s.open()
    return s


def lines(s, dtr, rts):
    # The driver of Windows sends the state of both only when DTR is set.
    s.rts = rts
    s.dtr = dtr


def restart(s, seconds=0.1):
    lines(s, False, True)
    time.sleep(seconds)
    lines(s, False, False)


def hear(s, seconds):
    began = time.perf_counter()
    pieces = []
    while (now := time.perf_counter() - began) < seconds:
        data = s.read(65536)
        if data:
            pieces.append((round(now, 4), data))
        time.sleep(0.0005)
    return pieces
