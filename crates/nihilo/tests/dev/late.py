"""Two cameras at one place, of which one needs 35 ms to whoever looks: the same pictures, later. Each would have a noise of its own."""

import sys

from guest import Guest

brain = Guest(sys.argv[1])
cameras = brain.hello["cameras"]
assert {name: c["late"] for name, c in cameras.items()} == {"aside": 0.035, "twin": 0, "aboard": 0}, cameras

brain.ask(do="play", scenario="falls")
# 10 pictures a second of each.
rows = {brain.ask(do="sees", of=[name], mode=1, one_in=10, noise=False)["rows"]: name for name in ("aside", "twin")}


def seen(seconds):
    """What has come by the end of a step: of which camera, and when it was taken."""
    before = len(brain.seen)
    brain.ask(do="step", seconds=seconds)
    return [(rows[p[0]], round(p[2], 6)) for p in brain.seen[before:]]


came = [seen(s) for s in (0.03, 0.01, 0.055, 0.01, 0.02, 0.01, 0.065, 0.2)]
assert came == [
    [("twin", 0.0)],
    [("aside", 0.0)],
    [],
    [("twin", 0.1)],
    [],
    [("aside", 0.1)],
    [("twin", 0.2)],
    [("aside", 0.2), ("twin", 0.3), ("aside", 0.3), ("twin", 0.4)],
], came
pictures = {(rows[p[0]], round(p[2], 6)): p[3:] for p in brain.seen}
taken = (0.0, 0.1, 0.2, 0.3)
assert all(pictures["aside", t] == pictures["twin", t] for t in taken)
assert len({pictures["aside", t][-1] for t in taken}) == 4, "nothing has moved"

# What is on its way when somebody looks no more, or when time begins anew, never comes.
brain.ask(do="stop", rows=next(n for n, name in rows.items() if name == "twin"))
brain.ask(do="play", scenario="falls")
assert seen(0.03) == [] and seen(0.01) == [("aside", 0.0)]
brain.ask(do="stop", rows=next(n for n, name in rows.items() if name == "aside"))
assert seen(0.2) == []
print("ok")
