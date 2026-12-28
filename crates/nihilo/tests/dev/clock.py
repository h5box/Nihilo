"""By the clock: nobody waits, who is silent commands no more, and the stop gets through."""

import sys
import time

from guest import Guest

at = sys.argv[1]
brain, looks = Guest(at), Guest(at)
assert brain.hello["clock"] == "wall"
looks.ask(do="listen")
brain.ask(do="listen")

# It keeps up, whoever is there or not, and goes on without anybody.
paces = [looks.wait("pace") for _ in range(3)]
assert all(0.9 < p["pace"] < 1.1 for p in paces[1:]), paces

# Fifty answers a second, though the brain thinks for 10 ms before each.
brain.ask(do="step", seconds=0)
began, simulated = time.monotonic(), []
for _ in range(50):
    time.sleep(0.01)
    simulated.append(brain.ask(do="step", seconds=0.02)["seconds"])
spent = time.monotonic() - began
gaps = [b - a for a, b in zip(simulated, simulated[1:])]
assert 0.95 < spent < 1.3 and max(gaps) < 0.08, (spent, gaps)
# Who is late is answered at once.
time.sleep(0.3)
began = time.monotonic()
assert brain.ask(do="step", seconds=0.02)["seconds"] - simulated[-1] > 0.25
assert time.monotonic() - began < 0.1

# What the terminals say is told to who listens, and is in the next answer of who asks.
brain.told.clear()
looks.told.clear()
brain.ask(do="step", seconds=0, set={"tip/touch.pressed": 1})
said = brain.ask(do="step", seconds=0.3)
assert b"touched" in bytes.fromhex(said["heard"]["hub/term"]), said
text = b""
while b"touched" not in text:
    text += bytes.fromhex(looks.wait("heard")["heard"].get("hub/term", ""))

# A long step does not hold up what the same guest says next.
long = brain.send(do="step", seconds=30)
time.sleep(0.1)
began = time.monotonic()
stop = brain.send(do="step", seconds=0, set={"tip/touch.pressed": 0})
brain.answer(long)
brain.answer(stop)
assert time.monotonic() - began < 0.2

# One commands, everybody may press the button, and silence ends it.
looks.told.clear()
assert brain.ask(do="take")["commands"] == brain.hello["you"]
began = time.monotonic()
assert looks.wait("commands")["who"] == brain.hello["you"]
assert looks.refused(do="step", seconds=0.02, send={"hub/term": "00"})[0] == "T016"
looks.ask(do="step", seconds=0, set={"tip/touch.pressed": 1})
over = looks.wait("commands")
assert over["who"] is None and over["before"] == brain.hello["you"], over
assert 0.95 < time.monotonic() - began < 1.5, time.monotonic() - began
assert "error" not in looks.ask(do="step", seconds=0.02, send={"hub/term": "00"})
assert looks.wait("commands")["who"] == looks.hello["you"]
# Who goes commands no more, at once.
looks.ask(do="take")
brain.told.clear()
looks.wire.close()
began = time.monotonic()
while brain.wait("commands")["who"] is not None:
    pass
assert time.monotonic() - began < 0.5

# Rows by the clock, 200 a second, and no faster.
assert brain.refused(do="rows", of=["volts hub/VBUS"], every=0.004)[0] == "T016"
assert brain.refused(do="rows", of=[], every=0.01)[0] == "T016"
for unknown in ["angle knee", "position pivot", "volts nothing", "temperature hub/mcu", "current hub/VBUS", "dance", ""]:
    assert brain.refused(do="rows", of=[unknown], every=0.01)[0] == "T013", unknown
assert brain.refused(do="stop", rows=1)[0] == "T016"
assert brain.refused(do="dance")[0] == "T016"
rows = brain.ask(do="rows", of=["volts hub/VBUS", "angle pivot"], every=0.005)["rows"]
brain.ask(do="step", seconds=0)
brain.ask(do="step", seconds=1)
brain.ask(do="stop", rows=rows)
count = len(brain.rows)
assert 195 <= count <= 210, count
brain.ask(do="step", seconds=0.1)
assert len(brain.rows) == count
assert all(abs(v[0] - 5) < 0.3 for _, _, v in brain.rows), brain.rows[0]
print(f"pace {paces[-1]['pace']:.3f}, 50 steps of 20 ms in {spent:.3f} s, {count} rows in a second")
