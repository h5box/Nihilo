"""Looks on while examples/brain/look/look.py turns its camera, and moves the cup out of its sight."""

import math
import subprocess
import sys
from pathlib import Path

from guest import Guest, save

seen = Guest(sys.argv[1])
seen.ask(do="rows", of=["angle pan"], every=0.05)


def comes_to(x, y, turns=60):
    """The camera stands on the axis: it looks at the cup when it is turned as far as that lies aside."""
    wanted = math.degrees(math.atan2(y, x))
    for _ in range(20 * turns):
        begun = len(seen.rows)
        while len(seen.rows) == begun:
            assert seen.take(60) is None
        last = [math.degrees(v[0]) for _, _, v in seen.rows[-20:]]
        if len(last) == 20 and all(abs(a - wanted) < 1 for a in last):
            return last[-1]
    raise AssertionError((wanted, last))


brain = subprocess.Popen([sys.executable, "look.py"], stdout=subprocess.PIPE, text=True)
try:
    there = comes_to(400, 186)
    main = Path("hw/main.nhl")
    text = main.read_text()
    assert text.count("at 400mm 186mm 60mm") == 1
    save(main, text.replace("at 400mm 186mm 60mm", "at 420mm -100mm 60mm"))
    after = comes_to(420, -100)
finally:
    brain.kill()
said = brain.communicate()[0]
assert "there it is" in said and "nothing there" in said, said
print(f"{there:.2f} degrees, and {after:.2f} where the cup went")
