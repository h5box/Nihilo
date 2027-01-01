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
| `things`, `scenarios` | all of this in one list, with what a person wants to know about each: see "What there is" |

If nothing can be built the first line is `{"error": [..]}` with what `nihilo check` says, and the program ends with a code that is not 0.

## Requests

| Request | What it does |
|---|---|
| `{"do":"step","seconds":0.02,"send":{"hub/term":"ff01"},"set":{"tip/touch.pressed":1},"volts":["hub/V5"]}` | bytes in hexadecimal go into terminals and stimuli change now, then time goes on. All but `seconds` may be left out |
| `{"do":"touch","place":{"pivot":0.2},"load":{"pivot":-0.1},"block":{"pivot":true},"push":{"arm":{"newtons":[1,0,0],"at_mm":[0,0,180]}}}` | what the world does to the bodies of a machine from now on: puts joints somewhere at rest, twists them, holds them or lets go, pushes links. It lasts until something else is said about the same; time stands still |
| `{"do":"touch","place":{"cup":{"at":[0.1,0.05,0.2],"turn":[1,0,0,0]}},"push":{"cup":{"newtons":[1,0,0],"at_mm":[0,0,95]}}}` | the same with something `loose` in the `scene`: where its origin is in the world, m, at rest, and its turn as a quaternion w, x, y, z, upright if it is left out. Nobody asks whether there is room for it |
| `{"do":"go","to":{"shoulder":1.4,"elbow":0.35}}` | orders the joints of a machine to these places, in the words that `commands` of the source has for it: the board gets that line, as from `send`, and needs time for the way. Every joint has to be named. It is a `step` of 0 s, and answered like one |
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
  for rewards and comparisons. What the machine itself knows of its joints comes over its wires;
- `base`, of a machine that nothing holds, and `things`, by the name of each that is loose in the scene: `at` in m and `turn`, a quaternion w, x, y, z;
- `touching`, of a machine with a `pad` or something loose: a list of `{"of":["finger","cup"],"newtons":3.1}`, two that touch and how hard they press on each other, across the face and all their points together. Links of the machine stand first, `ground` last.

What cannot be done is answered with `{"error": [..]}`: a list of `code`, `message` and `help` as everywhere (T013). Nothing has changed then, and the
next request is welcome.

`expect`, `never` and what a device promises are for `nihilo sim`: here the program outside judges.

## What there is

`things` has one entry for whatever somebody can touch, see or measure. The panel of a page is made of this list and of nothing else.

### One thing

| | |
|---|---|
| `id` | unique in the list and the same tomorrow: the name in the source, `hub/key.pressed`, `hub/term`, `shoulder`. A link, a stop and a unit have their word in front, `link upper`, `stop estop`, `unit hub`, for a joint may have the same name; a request has the name alone. A curve is called as in `expect`: `volts hub/V5`, `angle shoulder` |
| `kind` | one word of the table below. Whoever does not know it shows the thing by `unit` and `range`, and does not fail |
| `unit` | of `value`, `range` and what `set` takes. What the world can do has the unit of its package, so it may be `deg`, `mm` or `ohm`; joints and curves are SI: `V`, `A`, `W`, `m`, `rad`, `m/s`, `rad/s`, `N`, `Nm`, and `degC`. Left out for a bare number. A page that shows degrees or rpm instead turns them itself |
| `share` | true: a bare number of which 0.05 means 5 % |
| `range` | `[low, high]` of what can be set, or of where a joint can be |
| `value` | at the start |
| `limits` | `[low, high]` that the source promises or a part bears: the lines in a curve |
| `tried` | `[low, high]` in which somebody has verified it |
| `of` | the `id` of what it belongs to: the unit, the joint of a curve, the link of a joint |
| `about` | one line for a person, from the package |
| `main` | true for what people use; what is left are tolerances, faults, and parts nobody looks at (`minor`) |
| `place` | the part on the board, to be clicked at |

What nobody knows is left out, not made up.

### Kinds

| `kind` | what | besides |
|---|---|---|
| `button` | 1 while it is held | set |
| `switch` | 0 or 1, and it stays | set |
| `plug` | 1 while it is in, a supply or a connector | set |
| `wire` | 1 while it is whole | set; `of` the cable |
| `slider` | any value of `range` | set |
| `choice` | one of `choices`, each with `value` and `name` | set |
| `terminal` | hears and says text or bytes | `words`: lines that it is known to understand |
| `display`, `lamp`, `sound` | what people see and hear of it | `size` in pixels; `colour` |
| `joint` | | `slides`, `driven`, `max_speed`, `max_torque`, `of` the link that it moves |
| `link` | what can be pushed | `of` the link that carries it |
| `thing` | what is loose in the scene: it can be pushed and put somewhere | |
| `stop` | an emergency stop | `presses`, the `id` of its button; `within`, s |
| `unit` | a device in a machine, or a machine in one | `of` the link that it sits on |
| `curve` | what can be measured | `of` the net, part or joint |

"set" is `"set": {"<id>": value}` of a `step`; text goes by `"send"`; a joint, a link and what holds them by `touch`. A curve is asked for by its `id`: `rows` of the wire subscribes to a list of
them, and each row has the values in that order. An `id` is unique in the list; `thing cup` has the word in front as links have it, and a request says `cup`.

Curves of a machine: `angle`, `speed` and `torque` of each joint (`position`, `speed`, `force` of a slide), and `height`, `tilt`, `ahead` and `aside` of the base if nothing holds it.
Of each unit, and of a device: `volts` of its nets, `current` of supplies and lamps, `light` of lamps and `sound` of sounders as docs/DEV.md has them, and the `temperature` of what gets warm.
Numbers that change with time go over the wire of `nihilo dev`; `nihilo step` has volts and joints in its answers.
A page that computes for itself has some more, `load`, `warming` and `supply` of a joint. The list that comes over the wire has only what the wire can give, and a request for anything else is refused as a whole.
Of what is loose in the scene: `height cup`, `tilt cup`, `ahead cup`, `aside cup`, `touch finger cup` for each link with a pad, in N, and `place cup`, seven numbers as `base`.
`base` is where the base is, seven numbers in one curve: x, y, z in m and the quaternion w, x, y, z; for a page that draws the machine. It has no `unit`.

### Scenarios

`{"name": "squat", "seconds": 10, "about": ".."}`: what one can play.

### What it does not say

What a thing looks like, where it stands in the panel and what it is called in one's own language: that is `view.toml`. A block in the way of a joint and a finger that is pinched are no things but
requests. A table comes with the scene, as a link that belongs to no machine.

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
