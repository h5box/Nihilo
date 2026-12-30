"""A scenario of the source over the wire, with somebody who looks on, and what becomes of both when something is saved."""

import contextlib
import csv
import json
import math
import pathlib
import subprocess
import sys

from guest import Guest, save

at, program = sys.argv[1:3]
brain, other = Guest(at), Guest(at)
steps = brain.hello["clock"] == "steps"
other.ask(do="listen")
pressed = "tip/touch.pressed"


def did(name, value, who):
    """Somebody has turned this."""
    while True:
        said = other.wait("did")
        if (said["who"], said.get("set", {}).get(name)) == (who, value):
            return said


def said_by(answer):
    return bytes.fromhex(answer.get("heard", {}).get("hub/term", ""))


assert {s["name"]: s["seconds"] for s in brain.hello["scenarios"]} == {"touched": 1, "falls": 3}
assert brain.hello["plays"] is None and brain.hello["world"] == {"set": {}, "load": {}, "block": {}, "push": {}}
assert brain.refused(do="play", scenario="dances")[0] == "T013"

if steps:
    # What the machine says is what it says in `nihilo sim`.
    sim = subprocess.run([program, "sim", "touched", "--json"], capture_output=True, text=True, check=True).stdout
    found = []

    def walk(x):
        for key, y in x.items() if isinstance(x, dict) else enumerate(x) if isinstance(x, list) else ():
            found.extend([y["term"]] if key == "consoles" and "term" in y else [y["hub/term"]] if key == "consoles" and "hub/term" in y else [])
            walk(y)

    walk(json.loads(sim))
    assert len(set(found)) == 1 and "tip 7 touched" in found[0], found
    brain.ask(do="step", seconds=0.3)
    brain.ask(do="play", scenario="touched")
    assert other.wait("back")["plays"] == {"scenario": "touched", "until": 1}
    first = brain.ask(do="step", seconds=0.25)
    late = Guest(at)
    assert late.hello["plays"]["scenario"] == "touched" and late.hello["world"]["set"] == {pressed: 1}, late.hello["world"]
    kept = brain.ask(do="keep")["kept"]
    then = brain.ask(do="step", seconds=0.75)
    assert (said_by(first) + said_by(then)).decode() == found[0], (first, then, found)
    did(pressed, 1, None)
    did(pressed, 0, None)
    assert other.wait("played")["scenario"] == "touched"
    # Back in the middle of it, it goes on from there.
    brain.ask(do="back", to=kept)
    assert other.wait("back")["world"]["set"] == {pressed: 1}
    assert brain.ask(do="step", seconds=0.75)["heard"] == then["heard"]
    did(pressed, 0, None)

    # One in which bodies begin elsewhere and fall. `nihilo sim` writes down where they were.
    subprocess.run([program, "sim", "falls"], capture_output=True, check=True)
    with open("build/sim/falls/motion.csv", newline="") as file:
        falls = [(float(row["time"]), float(row["pivot.angle"])) for row in csv.DictReader(file)]
    began = brain.ask(do="play", scenario="falls")
    assert began["seconds"] == 0
    assert abs(math.degrees(brain.ask(do="step", seconds=0.001)["joints"]["pivot"]["angle"]) - 10) < 0.1
    for until in (0.3, 0.45, 0.6, 2):
        there = brain.ask(do="step", seconds=until - brain.ask(do="step", seconds=0)["seconds"])["joints"]["pivot"]["angle"]
        time, angle = min(falls, key=lambda row: abs(row[0] - until))
        assert abs(time - until) < 1e-6 and abs(there - angle) < 1e-4, (until, there, time, angle)
    assert brain.refused(do="rate", rate=2)[0] == "T016"
else:
    # Time goes slower, stands still, and is not lost.
    for wrong in (-1, 101):
        assert brain.refused(do="rate", rate=wrong)[0] == "T016"
    brain.ask(do="rate", rate=0.25)
    assert other.wait("rate")["rate"] == 0.25
    other.wait("pace")
    slow = other.wait("pace")["pace"]
    assert abs(slow - 0.25) < 0.02, slow
    stood = brain.ask(do="rate", rate=0)["seconds"]
    assert Guest(at).hello["rate"] == 0
    # What is pressed meanwhile is pressed.
    now = other.ask(do="step", seconds=0, set={pressed: 1})["seconds"]
    did(pressed, 1, 2)
    other.told.clear()
    with contextlib.suppress(TimeoutError):
        while True:
            assert other.take(1.5) is None
    # Whoever has set the rate has been silent since.
    assert {said["told"] for said in other.told} <= {"commands"}, other.told
    assert now == stood == other.ask(do="step", seconds=0, set={pressed: 0})["seconds"]
    brain.ask(do="rate", rate=1)
    brain.ask(do="play", scenario="touched")
    assert other.wait("played")["seconds"] < 1.01

# Something is saved after it: the new one plays it from the start. Not before it, for what has been compiled once is there in a moment.
brain.ask(do="play", scenario="touched")
brain.ask(do="step", seconds=0.6)
other.told.clear()
text = pathlib.Path("tip/fw/main.c")
save(text, text.read_text().replace("touched", "poked"))
new = other.wait("new", 120)
assert b"tip 7 poked" in said_by(new) and new["seconds"] <= new["was"] and new["left_out"] == [], new
assert new["world"]["set"] == {pressed: 0}, new["world"]

# In the source is a word for its joint now. That is another promise and the same machine.
can = ["play"] if steps else ["play", "rate"]
assert brain.hello["can"] == can and brain.refused(do="go", to={"pivot": 0.5})[0] == "T013"
text = pathlib.Path("hw/main.nhl")
save(text, text.read_text().replace("    limits {", '    commands hub/term "to {pivot}\\n"\n\n    limits {'))
assert other.wait("same", 120)["hello"]["can"] == [*can, "go"]
assert "seconds" in brain.ask(do="go", to={"pivot": 0.5})
print("played, halted, and played by the new one")
