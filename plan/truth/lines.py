"""The two control lines of the board's own USB port, the way Windows really sends them."""
import time

import serial
from serial.tools import list_ports


def port():
    found = [p.device for p in list_ports.comports() if (p.vid, p.pid) == (0x303A, 0x1001)]
    if len(found) != 1:
        raise SystemExit(f"one ESP32-C3 on its own USB is expected, found {found}")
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
