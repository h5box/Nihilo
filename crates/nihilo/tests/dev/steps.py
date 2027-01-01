"""By steps: the wire against `nihilo step`, with others who look on, and one who commands at a time."""

import json
import subprocess
import sys

from guest import Guest, described

at, program = sys.argv[1:3]
brain, other = Guest(at), Guest(at)
assert brain.hello["clock"] == "steps" and brain.hello["commands"] is None and brain.hello["seconds"] == 0
assert (brain.hello["you"], other.hello["you"]) == (1, 2), (brain.hello["you"], other.hello["you"])

step = subprocess.Popen([program, "step"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
hello = json.loads(step.stdout.readline())
own = ("cameras", "real", "ports", "clock", "world", "plays", "rate", "can", "you", "commands", "seconds", "round", "stale", "old", "check", "page")
assert hello == {k: v for k, v in brain.hello.items() if k not in own}, "the first line"


def both(**request):
    step.stdin.write(json.dumps(request) + "\n")
    step.stdin.flush()
    there, here = json.loads(step.stdout.readline()), brain.ask(**request)
    assert here == there, f"{request}\nwire: {here}\nstep: {there}"
    return here


described(brain)

# Somebody looks on, at times of their own.
columns = other.ask(do="rows", of=["volts tip/V3V3", "volts hub/VBUS", "angle pivot", "speed pivot", "torque pivot", "base", "height", "tilt"], every=0.007)
names = ["volts tip/V3V3", "volts hub/VBUS", "angle pivot", "speed pivot", "torque pivot"]
assert columns["columns"][:5] == names and len(columns["columns"]) == 14 and columns["rows"] == 1, columns
other.ask(do="listen")

both(do="step", seconds=0.2, volts=["hub/VBUS"])
assert other.wait("commands")["who"] == 1
kept = both(do="keep")["kept"]
heard = both(do="step", seconds=0.1, set={"tip/touch.pressed": 1}, volts=["tip/V3V3", "hub/VBUS"])
assert b"touched" in bytes.fromhex(heard["heard"]["hub/term"]), heard
both(do="step", seconds=0.2, set={"tip/touch.pressed": 0})
both(do="touch", place={"pivot": 0.17})
for _ in range(5):
    last = both(do="step", seconds=0.021, volts=["tip/V3V3"])
both(do="counts")
both(do="back", to=kept)
assert other.wait("back")["seconds"] == 0.2
both(do="step", seconds=0.013)
both(do="step", seconds=0)
for wrong in [{"do": "step", "seconds": -1}, {"do": "step", "seconds": 0.1, "volts": ["nothing"]}, {"do": "back", "to": 7}]:
    assert "error" in both(**wrong)

# Every 7 ms and nowhere else, the same numbers as those of the steps, until the last moment, 0.213 s, and none twice.
other.ask(do="step", seconds=0)
times = [t for _, t, _ in other.rows]
first = times[: next(i for i, (a, b) in enumerate(zip(times, times[1:])) if b < a) + 1]
assert all(abs(t / 0.007 - round(t / 0.007)) < 1e-6 for t in times), times
assert [round(t / 0.007) for t in times] == [*range(1, len(first) + 1), 29, 30], times
assert len(first) == int((last["seconds"] + 1e-9) / 0.007), (len(first), last)
end = other.rows[len(first) - 1]
assert abs(end[1] - 0.602) < 1e-9 and abs(last["seconds"] - 0.605) < 1e-9
assert abs(end[2][0] - last["volts"]["tip/V3V3"]) < 0.05 and abs(end[2][2] - last["joints"]["pivot"]["angle"]) < 0.02, (end, last)

# One commands, and the world does what it wants.
assert brain.hello["cameras"] == {} and brain.refused(do="sees", of=["eye"]) == ("T016", "nothing is drawn here")
# Who says which protocol it speaks is told when that is another one, and nothing of the request is done.
assert brain.hello["protocol"] == 1 and "error" not in brain.ask(do="give", protocol=1) and "error" not in brain.ask(do="take", protocol=1)
assert brain.refused(do="take", protocol=2) == ("T016", "this `nihilo dev` speaks protocol 1 of the wire, not 2")
code, text = other.refused(do="step", seconds=0.1)
assert code == "T016" and "guest 1" in text, text
assert other.refused(do="step", seconds=0, send={"hub/term": "00"})[0] == "T016"
assert other.refused(do="back", to=0)[0] == "T016"
before = brain.ask(do="step", seconds=0)["seconds"]
assert other.ask(do="step", seconds=0, set={"tip/touch.pressed": 1})["seconds"] == before
pressed = brain.ask(do="step", seconds=0.1)
assert b"touched" in bytes.fromhex(pressed["heard"]["hub/term"]), pressed
assert b"touched" in bytes.fromhex(other.ask(do="step", seconds=0)["heard"]["hub/term"])
assert other.ask(do="take")["commands"] == 2
assert other.wait("commands")["before"] == 1
assert brain.refused(do="step", seconds=0.1)[0] == "T016"
other.wire.close()
while "error" in brain.ask(do="keep"):
    pass
# Requests that come together are done one after the other.
now = brain.ask(do="step", seconds=0)["seconds"]
numbers = [brain.send(do="step", seconds=0.01) for _ in range(20)]
ends = [brain.answer(n)["seconds"] for n in numbers]
assert all(abs(e - now - 0.01 * (i + 1)) < 1e-9 for i, e in enumerate(ends)), ends

step.stdin.close()
assert step.wait() == 0
print(f"{len(times)} rows, {len(ends)} requests at once")
