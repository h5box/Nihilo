"""Cameras by the clock: who is slow misses pictures and nothing else, and a camera that is taken out of the source is told of."""

import sys
import time
from pathlib import Path

from guest import Guest, save

brain, idle = Guest(sys.argv[1]), Guest(sys.argv[1])
brain.ask(do="listen")
number = brain.ask(do="sees", of=["aside"], mode=1, one_in=50)["rows"]
idle.ask(do="sees", of=["aside"], mode=1, one_in=50)
while len(brain.seen) < 12:
    assert brain.take(60) is None
at = [p[2] for p in brain.seen]
assert all(p[0] == number and len(p[-1]) == 3 * 1280 * 720 for p in brain.seen)
# The first one at once, and then at multiples of half a second, unless the machine was not that far.
assert all(abs(t / 0.5 - round(t / 0.5)) < 2e-3 for t in at[1:]) and all(b > a for a, b in zip(at, at[1:])), at

# One who fetches nothing holds nobody up, and hears what is not a picture all the same.
until = idle.ask(do="step", seconds=0)["seconds"]
assert until >= at[-1] - 1, (until, at)

main = Path("hw/main.nhl")
save(main, "".join(line for line in main.read_text().splitlines(True) if "aside: Eye" not in line))
ended = brain.wait("ended", 60)
assert ended["rows"] == number and "`aside`" in ended["why"], ended
new = brain.wait("new", 60)
assert set(new["hello"]["cameras"]) == {"aboard"}, new["hello"]["cameras"]
print(f"{len(brain.seen)} pictures until {at[-1]:.1f} s")
