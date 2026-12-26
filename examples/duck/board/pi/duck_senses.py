#!/usr/bin/env python3
"""What the belly board tells the Raspberry Pi beside the serial port of the servos.

    python3 duck_senses.py              prints it ten times a second
    from duck_senses import Senses      program = Program(port, Senses().feel, network): `feel` is what program.py asks for

Needs SPI switched on (`sudo raspi-config`, Interface Options, SPI), python3-spidev and python3-numpy. It touches neither the serial
port nor anything of the program that walks. Tried in simulation against the board's own firmware, never yet on a real Pi.
"""
import struct
import time

HERTZ = 125_000  # the board answers by its program; faster than 150 kHz it cannot


def crc(data):
    c = 0
    for b in data:
        c ^= b << 8
        for _ in range(8):
            c = (c << 1 ^ 0x1021 if c & 0x8000 else c << 1) & 0xFFFF
    return c


def understand(frame):
    """24 bytes -> dict, or None if they are damaged."""
    frame = bytes(frame)
    if len(frame) != 24 or frame[:2] != b"\xd5\x0c" or crc(frame[:22]) != struct.unpack("<H", frame[22:])[0]:
        return None
    v = struct.unpack("<3h3h2h4B", frame[2:22])
    state = v[9]
    return {
        "up": [x / 16384 for x in v[0:3]],  # where up is, in the axes of the duck: x ahead, y left, z up
        "turning": [x / 10 for x in v[3:6]],  # degrees a second about these axes
        "roll": v[6] / 100,  # degrees, positive when the left side rises
        "pitch": v[7] / 100,  # degrees, positive when the nose sinks
        "battery": 5 + v[8] * 0.04,  # volts
        "limp": bool(state & 4),
        "battery_low": bool(state & 8),
        "going_off": bool(state & 16),
        "left_leg_dead": bool(state & 32),
        "right_leg_dead": bool(state & 64),
        "neck_dead": bool(state & 128),
        "count": v[10],  # one more for each measurement, 250 a second, begins anew at 256
    }


class Senses:
    def __init__(self):
        import spidev

        self.spi = spidev.SpiDev()
        self.spi.open(0, 0)
        self.spi.mode = 0
        self.spi.max_speed_hz = HERTZ

    def read(self):
        for _ in range(3):
            answer = understand(self.spi.xfer2([0] * 24))
            if answer:
                return answer
        raise OSError("the belly board does not answer: is SPI switched on, does the Pi sit right on its socket?")

    def feel(self):
        """How fast the body turns, in rad/s about x ahead, y left, z up, and which way is up, along the same axes. Takes 2 ms."""
        import numpy as np

        answer = self.read()
        return np.radians(answer["turning"]), np.array(answer["up"])


if __name__ == "__main__":
    senses = Senses()
    while True:
        s = senses.read()
        print(f"roll {s['roll']:+6.1f}  pitch {s['pitch']:+6.1f}  turning " + " ".join(f"{t:+7.1f}" for t in s["turning"]) + f"  {s['battery']:.1f} V"
              + ("  LIMP" if s["limp"] else "") + ("  BATTERY LOW" if s["battery_low"] else ""))
        time.sleep(0.1)
