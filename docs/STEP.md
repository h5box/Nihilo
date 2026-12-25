# A program that moves the simulation

`nihilo step` builds the device or the machine of the directory and then waits for a program: a policy that is trained, a controller, a
script that pulls a cable at the worst moment. It reads one JSON object from each line of its standard input and answers each with one line on
its standard output. What it is doing meanwhile stands on standard error. It ends when its input ends.

Simulated time stands still between two requests, so the same requests give the same answers, however long the program thinks.

## The first line

It comes by itself, once the simulator is built, which takes seconds to minutes, and has the names of everything:

| | |
|---|---|
| `protocol`, `name` | 1, and the name of the project |
| `terminals` | parts that send and receive text or bytes |
| `stimuli` | everything the world can do, as `part.stimulus`, each with its `value` at the start, its `range` and what it is `about`: buttons, supplies, temperatures, and in a machine every wire of every cable, `lead.wire0`, 1 while it is whole |
| `nets` | what can be measured |
| `values` | the numbers of all parts, as `part.element.param` |
| `joints`, `links` | only of a machine: of each joint its `range` in rad or m, `max_torque`, whether it `slides` and whether it is `driven` |

If nothing can be built the first line is `{"error": [..]}` with what `nihilo check` says, and the program ends with a code that is not 0.

## Requests

| Request | What it does |
|---|---|
| `{"do":"step","seconds":0.02,"send":{"hub/term":"ff01"},"set":{"tip/touch.pressed":1},"volts":["hub/V5"]}` | bytes in hexadecimal go into terminals and stimuli change now, then time goes on. All but `seconds` may be left out |
| `{"do":"touch","place":{"pivot":0.2},"load":{"pivot":-0.1},"block":{"pivot":true},"push":{"arm":{"newtons":[1,0,0],"at_mm":[0,0,180]}}}` | what the world does to the bodies of a machine from now on: puts joints somewhere at rest, twists them, holds them or lets go, pushes links. It lasts until something else is said about the same; time stands still |
| `{"do":"keep"}`, `{"do":"back","to":0}` | a snapshot, answered with its number as `kept`, and the way back to it: how an episode starts without starting the firmware. At most 1000 |
| `{"do":"vary","values":{"tip/mcu.c_vdd.c.farads":1.1e-7}}` | another value of a part than the source has |
| `{"do":"counts"}` | `amps` and `peak_amps` of the supply, and `amps`, `peak_amps` and `watts` of each of its `parts`, since the last time |

Units are SI: seconds, volts, rad or m, N m or N. `place`, `load`, `push` and `block` are for machines alone.

## Answers

Every answer has `seconds`, the simulated time since the start. That of `step` has

- `heard`: what came out of each terminal meanwhile, in hexadecimal. A terminal that was silent is not in it;
- `volts`: of the nets that were asked for, at the end of the step;
- `log`: what parts have to say, such as "servo 4 reports a wrong voltage", if they said something;
- `joints`, of a machine, as in the answer of `touch`: `angle`, `speed` and `torque` of the gear of each. That is the truth, at most half a millisecond old,
  for rewards and comparisons. What the machine itself knows of its joints comes over its wires.

What cannot be done is answered with `{"error": [..]}`: a list of `code`, `message` and `help` as everywhere (T013). Nothing has changed then, and the
next request is welcome.

`expect`, `never` and what a device promises are for `nihilo sim`: here the program outside judges.

## A whole program

It presses the button at the tip of `examples/lever`, reads what the hub says, cuts a wire of the cable, presses again, and lets the lever fall.
Start it in that directory.

```python
import json
import subprocess

nihilo = subprocess.Popen(["nihilo", "step"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)


def answer():
    said = json.loads(nihilo.stdout.readline())
    if "error" in said:
        raise SystemExit(said["error"][0]["message"])
    return said


def ask(**request):
    nihilo.stdin.write(json.dumps(request) + "\n")
    nihilo.stdin.flush()
    return answer()


def press():
    down = ask(do="step", seconds=0.1, set={"tip/touch.pressed": 1})
    up = ask(do="step", seconds=0.2, set={"tip/touch.pressed": 0}, volts=["tip/V3V3"])
    heard = bytes.fromhex("".join(a["heard"].get("hub/term", "") for a in (down, up)))
    return heard.decode().split("\n"), up["volts"]["tip/V3V3"]


names = answer()
print(names["terminals"], list(names["joints"]))
ask(do="step", seconds=0.2)  # the firmware starts
ready = ask(do="keep")["kept"]
print("whole:", *press())
ask(do="back", to=ready)
ask(do="step", seconds=0.1, set={"lead.wire0": 0})
print("cut:", *press())
ask(do="back", to=ready)
ask(do="touch", place={"pivot": 0.17})
for _ in range(4):
    pivot = ask(do="step", seconds=0.25)["joints"]["pivot"]
    print(f"{pivot['angle']:.3f} rad, {pivot['speed']:.2f} rad/s")
nihilo.stdin.close()
nihilo.wait()
```

`python/nihilo_gym` in the repository of Nihilo makes an environment of Gymnasium of a machine this way: a task says what an action is on the wire and
what is seen of the answer; values drawn from the seed of `reset` are there.
