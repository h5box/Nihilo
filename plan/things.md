# What is there: one description for pages, brains and devices

Agreed text for docs/STEP.md; it moves there with the code that says it (`page.rs`: `what_device()`, `what_machine()`, the only place that makes it). The first line of `nihilo step`
keeps all that it has today, and gets `things`, a list with one entry for each thing that somebody can touch, see or measure, and `scenarios`. The panel of a page is made of this list and of
nothing else; a brain and a real device speak it, too.

## One thing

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

## Kinds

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
| `stop` | an emergency stop | `presses`, the `id` of its button; `within`, s |
| `unit` | a device in a machine, or a machine in one | `of` the link that it sits on |
| `curve` | what can be measured | `of` the net, part or joint |

"set" is `"set": {"<id>": value}` of a `step`; text goes by `"send"`; a joint, a link and what holds them by `touch`. A curve is asked for by its `id`: `rows` of the wire subscribes to a list of
them, and each row has the values in that order.

Curves of a machine: `angle`, `speed` and `torque` of each joint (`position`, `speed`, `force` of a slide), and `height`, `tilt`, `ahead` and `aside` of the base if nothing holds it.
Of each unit: `volts` of its nets, and the `temperature` of what gets warm. The `current` of a supply is not in the list until the wire can say it.
A page that computes for itself has some more, `load`, `warming` and `supply` of a joint, `current` of a part. The list that comes over the wire has only what the wire can give, and a request for anything else is refused as a whole.
`base` is where the base is, seven numbers in one curve: x, y, z in m and the quaternion w, x, y, z; for a page that draws the machine. It has no `unit`.

## Scenarios

`{"name": "squat", "seconds": 10, "about": ".."}`: what one can play.

## What it does not say

What a thing looks like, where it stands in the panel and what it is called in one's own language: that is `view.toml`. A block in the way of a joint and a finger that is pinched are no things but
requests. A table and a cup come with the scene, as links that belong to no machine.
