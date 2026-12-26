#!/usr/bin/env python3
"""Writes out/sentinel.json: the first message to the simulator, as nihilo has sent it (work/light.in), but with the plug
out, and what the page has to know about the device by name."""
import base64, json, pathlib, struct
W = pathlib.Path(__file__).resolve().parent.parent
talk = (W / 'work' / 'light.in').read_bytes()
size, kind = struct.unpack_from('<IB', talk)
assert kind == 0
start = bytearray(talk[5:4 + size])
params, knobs = 42, 14  # of nh_board in the board.c of this device
first = 1 + 4 + 4 + 1 + 1 + 4 + 4 + 8 + 8 * params
for knob in (0, 13):  # cell.volts and usb.volts
    struct.pack_into('<d', start, first + 8 * knob, 0.0)
json.dump({
    'start': base64.b64encode(start).decode(),
    'knobs': {
        'temperature': [['env', 0]],
        'humidity': [['env', 1, 0.01]],
        'button': [['sw', 0]],
        'plug': [['cell', 0, 3.3], ['usb', 0, 5.0]],
    },
    'display': 'oled', 'lamp': 'dled', 'sound': ['mcu', 'PD2'], 'terminal': 'term',
    'wakes': 0.155,
}, open(W / 'out' / 'sentinel.json', 'w'))
