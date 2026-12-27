"""What a device shows: a lamp by its current, a sounder by its tone, a display by its picture."""

import struct
import sys

from guest import Guest, described

brain = Guest(sys.argv[1])
said = brain.ask(do="rows", of=["light dled", "current rled", "sound buzzer.bz", "volts V3V3", "current host"], every=0.02)
assert len(said.get("columns", [])) == 5, said
shows = brain.ask(do="shows", of=["oled"], every=0.05)["rows"]
assert brain.refused(do="shows", of=["dled"], every=0.05)[0] == "T013"
assert brain.refused(do="shows", of=["oled"], every=0.01)[0] == "T016"
assert brain.refused(do="rows", of=["light rled"], every=0.05)[0] == brain.refused(do="rows", of=["sound oled"], every=0.05)[0] == "T013"

described(brain)


def rows(since, until):
    return [v for _, t, v in brain.rows if since < t <= until]


brain.ask(do="step", seconds=1.2)
brain.ask(do="step", seconds=1, send={"term": "beep\n".encode().hex()})
quiet, loud = [v[2] for v in rows(0.6, 1.2)], [v[2] for v in rows(1.4, 1.7)]
# The scenario `beep` of the device wants 2.6 to 2.8 kHz; the timer of its chip makes 2700 Hz from 48 MHz, as near as whole numbers go.
assert set(quiet) == {0.0}, quiet
assert all(abs(hertz - 2700) < 15 for hertz in loud[5:]), loud
# Its lamp blinks: what flows through it flows through its resistor, and is off for a while. A supply gives, and is asked for more than the lamp takes.
light = [v[0] for v in rows(0.1, 2.2)]
assert all(abs(v[0] - v[1]) < 2e-6 for v in rows(0.1, 2.2)), light
assert max(light) > 0.5e-3 and min(light) < 1e-6 and all(v[4] > v[0] for v in rows(0.1, 2.2)), (light, [v[4] for v in rows(0.1, 2.2)])

# Pictures come when something else is shown, and only then.
seen = brain.pictures
assert 2 <= len(seen) < 40 and all(which == shows and i == 0 for which, i, *_ in seen), len(seen)
assert all(a[-1] != b[-1] for a, b in zip(seen, seen[1:])), "twice the same"
_, _, seconds, channels, width, height, pixels = seen[-1]
assert (channels, width, height) == (1, 128, 64) and 100 < sum(p > 0 for p in pixels) < 8000, (channels, width, height)
print(f"{loud[-1]:.0f} Hz, {1e3 * max(light):.2f} mA, {len(seen)} pictures")
