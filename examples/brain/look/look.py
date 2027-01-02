"""Turns the camera towards whatever stands on the table: `nihilo dev` runs in this directory, and this beside it."""

import json
import math
import struct

from websockets.sync.client import connect


def goal(angle):
    """For a bus servo of Feetech with the number 1, from register 40 on: motor on, acceleration, and where to in 4096 steps a turn."""
    body = struct.pack("<BBBBBBH", 1, 7, 3, 40, 1, 50, round(2048 + angle / math.tau * 4096))
    packet = b"\xff\xff" + body + bytes([~sum(body) & 255])
    # `hub` of the bench reads digits from its terminal and puts them on the wire of the servo, and a step wants the bytes of a terminal as digits, too.
    return packet.hex().encode().hex()


# A picture has megabytes, more than `websockets` takes without being told.
with connect(open("build/dev/wire").read(), max_size=None) as wire:
    focus = json.loads(wire.recv())["cameras"]["eye"]["modes"][1]["focus"]
    wire.send(json.dumps({"do": "sees", "of": ["eye"], "mode": 1, "one_in": 40}))
    wire.recv()
    angle, picture = 0.0, None
    while True:
        wire.send(json.dumps({"do": "step", "seconds": 0.4, "set": {"bench/source.volts": 12}, "send": {"bench/hub": goal(angle)}}))
        while isinstance(said := wire.recv(), bytes):
            picture = said
        if "error" in json.loads(said):
            raise SystemExit(said)
        if not picture:
            continue
        width, height = struct.unpack_from("<HH", picture, 16)
        # One row of pixels, a little above the middle; the first of three bytes is red. Behind the table it is bright: how bright hangs on the exposure.
        row = picture[20 + 3 * width * (height // 2 - 20) :][: 3 * width : 3]
        dark = [x for x, red in enumerate(row) if red < 0.75 * max(row)]
        if dark:
            # What is right of the middle is to the right, and that is less. Half of the way: the picture may be from before the last turn.
            angle -= math.atan((sum(dark) / len(dark) - width / 2) / focus) / 2
        else:
            # Back towards the middle, from where one sees the whole table.
            angle /= 2
        print(f"{'there it is' if dark else 'nothing there'}, camera to {math.degrees(angle):.1f} degrees", flush=True)
