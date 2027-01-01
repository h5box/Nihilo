"""Cameras by the clock: who is slow misses pictures and nothing else, and a camera that is taken out of the source is told of."""

import sys
import time
from pathlib import Path

from guest import Guest, save

# One that thinks for long: it reads nothing, and neither does its library, which would hang up by itself if its pings were not answered.
brain, idle = Guest(sys.argv[1]), Guest(sys.argv[1], max_queue=1, ping_interval=None)
brain.ask(do="listen")
number = brain.ask(do="sees", of=["aside"], mode=1, one_in=50)["rows"]
idle.ask(do="sees", of=["aside"], mode=1, one_in=50)
idle.ask(do="rows", of=["angle pivot"], every=0.01)
thinks = time.monotonic() + 20
while len(brain.seen) < 12 or time.monotonic() < thinks:
    assert brain.take(60) is None
at = [p[2] for p in brain.seen]
assert all(p[0] == number and len(p[-1]) == 3 * 1280 * 720 for p in brain.seen)
# The first one at once, and then at multiples of half a second, unless the machine was not that far.
assert all(abs(t / 0.5 - round(t / 0.5)) < 2e-3 for t in at[1:]) and all(b > a for a, b in zip(at, at[1:])), at

# While pictures are drawn the machine goes on and answers: a program at its serial port waits 50 ms and no longer.
quick = Guest(sys.argv[1])
quick.ask(do="sees", of=["aside"])
between, last = [0], 0
while len(between) < 12:
    quick.ask(do="step", seconds=0)
    between[-1] += 1
    if len(quick.seen) > last:
        last = len(quick.seen)
        between.append(0)
print(f"answers between two pictures of 1920 x 1080: {between[1:-1]}")
assert sorted(between[1:-1])[2] >= 5, between

# Who saves a program of theirs beside the machine goes on seeing it: the same machine runs, and only its page is drawn anew.
quick.ask(do="listen")
save(Path("brain.py"), "print('hello')\n")
quick.wait("same", 60)
before = len(quick.seen)
quick.wait("page", 120)
print(f"{len(quick.seen) - before} pictures while the page is drawn anew")
assert len(quick.seen) - before >= 3
quick.ask(do="stop", rows=quick.seen[-1][0])

# One who fetches nothing holds nobody up, and hears what is not a picture all the same.
until = idle.ask(do="step", seconds=0)["seconds"]
assert until >= at[-1] - 1, (until, at)
# It has missed some, and sees the next ones again.
missed = [p[2] for p in idle.seen]
assert len(missed) < len(at) / 2, (missed, at)
while not idle.seen or idle.seen[-1][2] < until:
    assert idle.take(60) is None

main = Path("hw/main.nhl")
save(main, "".join(line for line in main.read_text().splitlines(True) if "aside: Eye" not in line))
ended = brain.wait("ended", 60)
assert ended["rows"] == number and "`aside`" in ended["why"], ended
new = brain.wait("new", 60)
assert set(new["hello"]["cameras"]) == {"aboard"}, new["hello"]["cameras"]
print(f"{len(brain.seen)} pictures until {at[-1]:.1f} s")
