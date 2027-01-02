# Architecture

For whoever changes Nihilo: which crates there are, what each may rely on, how the simulator and the physical back end
work, and how all of it is tested. [README.md](../README.md) says what the program does, [LANGUAGE.md](LANGUAGE.md) what
a source may say, [PACKAGES.md](PACKAGES.md) what the package of a part may, [FAB.md](FAB.md) which rules boards and housings follow, [PHYSICS.md](PHYSICS.md) how heat, copper and
emissions are computed, [LIMITS.md](LIMITS.md) what no stage models.

```
 hw/main.nhl ─┐                          ┌─ nihilo-native ──► ./sentinel      (sim, evolve, redteam)
 fw/*.c       ├─► nihilo-lang ─► Design ─┤
 registry/    ┘        │                 ├─ nihilo-check  ──► diagnostics
                       │                 ├─ nihilo-fab    ──► Layout, Gerber, drill, BOM, CPL
                   nihilo.lock           ├─ nihilo-mech   ──► STEP, STL, jig
                                         └─ nihilo-physics ─► heat, rail drop, edges, emissions
 Gerber, drill, BOM, firmware.bin ──► nihilo-decompile ──► hw/main.nhl
```

## The crates

| crate | job | depends on |
|---|---|---|
| `nihilo-ir` | the types that every stage shares: `Design`, `Layout`, `Machine`, `Diag`, reports | nothing |
| `nihilo-geom` | plane geometry with exact distances and areas; what current, voltage and impedance ask of copper | ir |
| `nihilo-lang` | project directory to `Design`: parser, packages, inference, pin assignment | ir |
| `nihilo-motion` | links and joints: MJCF and URDF, kinematics, tables for the engine `rt/nh_bodies.c` | ir |
| `nihilo-solid` | parts that carry load: exact solids, mass, strength, assembly, STEP and STL | ir |
| `nihilo-mech` | enclosure and jig, STEP and STL | ir, geom |
| `nihilo-physics` | heat, copper, losses, edges, emissions | ir, geom |
| `nihilo-check` | the static laws and the search behind a stop | ir, geom, mech, motion |
| `nihilo-fab` | placement, routing, design rules, factory files, cost | ir, geom, mech, physics |
| `nihilo-native` | `Design` and firmware to an executable to a `Session`; C runtime in `rt/`, firmware interface in `fw/` | ir, lang, motion |
| `nihilo-decompile` | factory files to source | ir, geom, lang |
| `nihilo-lab` | whatever needs many runs: evolve, faults, redteam, replay, test plan and its coverage | ir, geom, lang, check, native, mech, motion |
| `nihilo` | command line, MCP server, pages, order packages | all |

A crate uses no others. The packages below `registry/` ([PARTS.md](PARTS.md)) are compiled into the binary;
`NIHILO_REGISTRY` names a directory to take instead.

## Rules for the whole code base

- **One source of truth.** A fact about a part stands in its package and nowhere else. Firmware learns it from the
  generated `board.h`; simulator, layout and test plan read the same `Design`.
- **Units.** `f64` in SI base units. Lengths of geometry are millimetres and say so in the name (`_mm`). Temperatures
  are °C, angles of joints radians.
- **Every complaint is a `Diag`** with a code that [DIAGNOSTICS.md](DIAGNOSTICS.md) explains. A stage collects all it
  can instead of stopping at the first. Nothing that a user writes makes the program panic.
- **Nothing is claimed that was not computed.** An estimate says what it rests on. What a stage does not model stands in
  LIMITS.md, what is assumed about parts in ESTIMATES.md.
- **Programs of others are referees.** Only tests start them. At run time Nihilo needs one: clang 18 or later with lld
  (`NIHILO_CLANG` names it).
- **Few dependencies.** The commit message says why one more is needed. It is Rust, not C++, builds with `rustc` alone
  and without the network, and its licence asks for no more than its own text (`tools/notices.py`).
- **No `unsafe`.** The workspace denies it; libraries such as `serde_json` contain some.

## Same input, same bytes

Every stage gives the same bytes for the same input, with any number of threads. Only the field `host_seconds` of a
report may differ, and the time that `fab --draft` expects the whole `fab` to take. What this asks of you:

- Take functions such as sine and logarithm from `nihilo_ir::math::Exact`, whose methods end in an underscore (`sin_`,
  `exp_`). Those of `f64` come from the C library of the system and differ in the last digit; `clippy.toml` forbids
  them, `tools/exact_math.py` replaces them. In C take `rt/nh_math.h`, in the
  models of parts as well; `tests/same_everywhere.rs` looks for others.
- Generated C is compiled with `-O2 -ffp-contract=off -fno-strict-aliasing`, firmware with `-Werror=date-time`.
- Seeds are arguments. No result may hang on the order of a hash map, on the clock or on which thread was first.
  `Watch::each` runs jobs side by side and gives their results in the order of the jobs.
- Effort is counted in steps of a search, never in seconds.
- A run may be cut anywhere: `run_until(1)`, `run_until(2)` gives the same bytes as `run_until(2)`.

Tests such as `session_cuts.rs`, `redteam/same.rs` and `evolve.rs` hold the program to it, some with one processor
against all. No test compares two operating systems.

## What is kept

**The finished board** (`nihilo-fab/src/board.rs`, `nihilo/src/stages/laid.rs`) is no cache and belongs to the source: `nihilo fab` writes it
into `nihilo.board` once it has passed, and every command takes it from there. Parts stand in it by their paths, nets by their names, every
number in whole nanometres (`whole_nm`), which is what the factory gets. The areas lie in `nihilo.copper`, each corner as the way from the one
before, with the sum over the board to which they belong: nine tenths of the bytes, and nobody reads them. Without that file `filled` pours
them anew around what is on the board; `Layout::filling` keeps what they took their shape from besides, mostly tracks that they have replaced,
and F037 says that it was done. Where the source says the same as then the file decides and nobody
asks the rules whether the board may stay; what they find is told as ever. Where something is different (`Fit`) the copper of nets that are
gone goes, texts are set anew, and then the rules decide: a finding, more heat than before or a case that no longer goes around it has the
board laid out anew, with a word why (F037). `--seed` and `--effort` ask for another board and do not look at the file. So whoever changes the
placer or the router moves no part on a board that was judged. Who changes what stands in the file counts `FORMAT` up and goes on reading
the earlier ones.

Three stores lie below `build/cache`, or where `NIHILO_CACHE` points.

**What clang made** (`nihilo-native/src/cc.rs`). An object is kept under the hash of the version of clang, the flags and
the text after preprocessing, or the path if the directory is itself named after its content. An edit compiles only what
it touches. What nobody used for 30 days goes. `NIHILO_COMPILED` gives this store a place of its own: the tests share one,
for the same text always becomes the same object, and each keeps its results to itself, or it would only see what another
has computed. Of several threads that want the same file one makes it and the others wait.

**What simulations answered** (`nihilo-native/src/session/talk.rs`, `answers.rs`). A simulation follows from its program
and from what it was told since it began, to the last bit. So every answer lies under a name made of just that: the sum
over the bytes of the image, then each request that changes something, in order. Which version of Nihilo asks is not in
it. Whoever changes how a device is judged, a page or a package that this device does not have asks the same as before
and hears the same, and no process is started for it. What is new is answered by one that first hears all that was said
before.

- Which requests change something and which only ask stands in `only_asks`. That neither questions nor the pieces of a
  run change anything is what `tests/session_cuts.rs` holds the runtime to: a new question belongs into its `stroll`.
  Runs one after the other have one name, under which it says how far somebody has come from there.
- A snapshot is a name as well. Its bytes are made when a process needs them for the first time.
- Answers lie in packs below `answers/` and the name of the image, one for each program that added something. Of a pack
  that is damaged counts what is whole before the damage. An answer that takes more than a megabyte there, which is one with curves, is
  not kept: the run is played again for it.
- Beside `PROTOCOL` in `session.rs` stands `FORMAT`, the sum of all lines on both sides that write or read a message. A test says what to write there when one has
  changed, and two branches that both changed the format are a conflict there.
- `NIHILO_ANSWERS=off` asks everything anew. `NIHILO_ANSWERS=check` asks again in one of twenty talks, `check=1` in all,
  and an answer that is another one than before is an error, S053. The library keeps nothing unless somebody says so
  (`session::keep_answers`), and a run without an end keeps nothing (`Session::keep_nothing`). Neither do `faults` and
  firmware gone mad in `redteam`: every look there is a whole report, 180000 and 130000 of them for one board, and what comes of each
  fault and each story is kept as a result.
- Answers hold on any computer, because the runtime and the models take from the C library only what has one result
  (`nh_math.h`). A model that asks it for a `sin` or `exp` all the same gets that of musl, which a page has as well
  (`rt/web/musl`, `Host::link_alike`). On a Mac it does not, and nothing is kept of such an image.

**Results** (`nihilo-lab/src/kept.rs`): runs of scenarios, layouts, attacks, broken parts, test plans and their
coverage, what the rules find on a board and what the scenarios do to it, verdicts of `evolve`, ways past a stop, strength and shapes of solids. Each lies under the hash of everything
it follows from and of the text of the crates that work it out (`nihilo-lab/made_by.rs`): `Kept::new` for what this crate
finds, `Kept::made_by` for the others. A page or a package that the device does not have takes nothing away. Only what
any part of the program may have a hand in lies under the program itself (`Kept::of_this_program`). So a change of the
board plays no scenario again, a change of one scenario only that one, and firmware or scenarios route the board again only if they show other currents. When you keep
something:

- `kept::name` makes the name. Put everything into it that the result reads, what it reads of the registry as well. `kept::circuit` is the design without
  board, enclosure, search space and notes, for results that do not depend on them.
- A layout follows from less than the device. `nihilo_fab::reads` takes away what it does not read, the value of a resistor for one, and the
  layout is made of what is left. So whatever it reads is in its name, or it would not know it.
- What a board is judged by lies in `stages/judged.rs`, and is made of what is in its name as well: the rules get no scenario to see, and
  the physics nothing that a program has printed. `NIHILO_ANSWERS=check` works out a share of the layouts and of these again; another
  result than before is an error, T024.
- Results do not hold places in the source. `kept::whose` takes them out of findings, `kept::put_back` finds them again,
  so that a line added above changes nothing.
- `Watch::each_kept` keeps each job as soon as it is done. Whoever was interrupted goes on there.
- All results share the room of `NIHILO_CACHE_MB`, usually 1024. What was unused for longest goes first, never what the
  running command has used. Results of other versions of the program stay until then.

Each file carries its own hash: what a full disk, a crash or a hand has changed is made again.

## The simulator

`nihilo_native::build(&Project, &Design)` makes one executable, the image. A `Session` is one process that runs it.

### What is linked

| object | content | compiled again when |
|---|---|---|
| runtime | `rt/*.c`: scheduler, buses, recordings, protocol | Nihilo changes |
| models | one for each model of behaviour in use | its package changes |
| board | tables of this circuit and the solvers generated for it | the netlist changes |
| bodies | tables of links and joints, in machines only | the machine changes |
| firmware | what the chip is flashed with | its text after preprocessing, the flags or the linker script change |
| translation | that image as C | the bytes of the image change |

Two controllers with the same image share one translation. The values of parts are data, which a `Session` takes from
its `Design`: changing a resistor compiles nothing, unless the firmware reads its value.

These headers are the contracts:

| header | between |
|---|---|
| `rt/nh_model.h` | a model of a part and the runtime |
| `rt/nh_cpu.h`, `rt/nh_cortex.h` | the model of a chip, translated code, and the core |
| `rt/nh_circuit.h` | the scheduler and the circuit |
| `rt/nh_bodies.h`, `rt/nh_acts.h`, `rt/nh_reduced.h`, `rt/nh_watched.h`, `rt/nh_servo.h` | bodies, what happens to them, joints that are not computed in full |
| `rt/nh_flash.h`, `rt/nh_net.h` | flash that a program writes, and what stations and access points agree on |
| `rt/host.h` | the process and the operating system |

A model keeps all its state in the block that it is given: no globals, no heap, no pointers. The same calls have to give
the same answers. In return no call into a model happens inside another one: services only take notes. A part that its
circuit or firmware misuses says so with `nh_fault()`.

Only `host_posix.c` and `host_windows.c` know an operating system. On Windows clang has no C library: a model may
include the headers in `rt/windows/` and no others.

### State

All that changes during a run lies in one block of bytes for each simulated device, without pointers in it. A snapshot
is a copy of the blocks and of what was recorded. It fits every session of the same image, number of devices and
fidelity, in this process or another one.

However long a run is, a device records at most 64 MB of curves and 32 MB of pictures, a machine 32 MB of motion. The
longest curve gives way first: it keeps both ends and what lies around steps, faults and verdicts. What terminals
receive is kept whole.

### Time

Time is an unsigned 64-bit count of picoseconds. Every event is handled with `nh_now()` equal to the moment it is due.
At equal times this order holds (`nh_due` in `rt/core.h`):

1. windows of expectations that close,
2. what comes from outside: ends of pulses and moving values by the number of the stimulus, then steps of the scenario
   in the order of the source, then letters from the neighbour and packets from the air, by part,
3. the circuit: supplies that go off, supplies that come on, inputs, each by part and pin,
4. motors among the elements of the circuit, which tell their shafts how it went, every 50 us in `Fast`, else every
   20 us,
5. messages that begin and end and edges of pulse trains, by port and pin,
6. wake-ups, by part,
7. the bodies of a machine,
8. windows that open.

A core that is awake runs until the next of these moments, or until something that it did makes an earlier one. It may
be ahead of the rest by less than one basic block, at most 64 cycles, and only with work that nobody else can notice:
registers, RAM, reads of the image. An access to a peripheral happens at the start of its instruction. Interrupts are
taken where the core stands when the model of the chip finds them, at most one block late.

Of several controllers the one that is furthest behind goes on, at equal times the first in the order of the parts.

### Circuit

The voltage of a net is the truth. Pins are never copied to each other; they are conductances into one node.

A device may have further grounds (`Net::over`, `Design::ground_of`). `nihilo_native::number` gives them the node of the first one as long as
nothing but resistors and capacitors leads from one to the other (`Design::is_zero`): two circuits that meet at one point send no current
through it, so each keeps the voltages that it has alone, and every voltage is one against its own ground. `tests/two_grounds.rs` compares that
with the same device whose sides float. What knows one ground only asks `Design::one_ground_only` first.

- An input goes high above its `vih` and low below its `vil`, at the present voltage of its supply: the levels that the
  datasheet guarantees are those that count.
- A model of behaviour is off and draws nothing until its supply is above `supply_on`. After it was below `supply_off`
  it begins again with an empty state.
- At time 0 everything is discharged.

[analog.md](../crates/nihilo-native/rt/analog.md) has the resistances and capacitances of pins, the equation of every
element, how a circuit is cut into clusters, the tolerances and what is measured. A net with linear elements alone is
solved in closed form. Everything else gets a nodal solver with a variable step, generated for exactly this cluster. A
cluster that has settled costs nothing. Where more than eight supplies meet in a cluster, as those of many boards on one line, their numbers
stand in lists and loops go through them, with the same steps in the same order: the text grows with the boards and not with their third power.

`Fidelity` sets the tolerances, and whether a bridge with a coil or motor behind it switches or goes by its mean:

| | tolerances | bridges | used by |
|---|---|---|---|
| `Fast` | coarse | mean | everyday runs, searches |
| `Exact` | fine | every pulse | the last word on a circuit without such a bridge |
| `Fine` | fine | mean | the last word on a circuit with one |

`final_word` chooses between the last two from the circuit alone, never from the time that a run takes. It holds for
`fab`, for what `evolve` reports and for the damage of attacks. What the mean leaves out is measured: `windows` runs the
start of the supplies and the stretch with the heaviest load by the mean and, after `Session::every_pulse`, pulse by
pulse.

### The small form of a board

`small::build` makes the same image with `rt/small.c` in the place of `rt/circuit.c`: firmware, core, timers and models are untouched, and the
circuit is solved as coarsely as nobody at its plugs, its inputs and its displays notices. analog.md gives the reason for each
simplification. `nihilo small` plays each scenario in full and in the small form; `small::apart` says what differs. What has
to be equal stands at S043 in [DIAGNOSTICS.md](DIAGNOSTICS.md). Models of converters call `nh_converted`, so that their numbers can be compared; `NodeReport::events` says from
where they are counted, `nh_note_event` and `nh_gate` in `rt/core.c` make them. The report of a small
run has no crests and no heat of moments: `findings` must not be asked about it, only `broken_promises`; the full run is the judge.

With what a form has been tried is a `small::Range`: volts and amperes of the supplies, volts at the plugs, the ambient, all measured in the small runs that
were equal to the full ones. `RunOptions::within` hands it to the image, whose circuit notes the first moment beyond it (`nh_circuit_within`, `nh_circuit_left`); the
ambient is known before. `nihilo small` writes it to `build/small/form.json` with the hash of the image, which is made of source, firmware, packages and program;
`nihilo small --play` reads it, and plays in full what leaves it. That form is the one of the small image; the full circuit refuses a range.

`between.rs` in `nihilo` plays a large machine without joints with every board in its small form (`Stand::small`), for `sim`, `view` and `fab` alike. Each device has its form compared in its own directory first, sixty
equal boards once. After the runs of the machine `Between::void` compares where each board has been with where its form was tried. Whatever lies beyond is tried with that board alone, in full and in the small form, by
something that touches its nets (`Form::stretch`). Where the two differ, or no trial comes as far, the scenario of the machine is played in full from its start.
What the small form does not know is not asked of it: such scenarios are played in full as well (S056), and `Moved::small` marks the runs of which only the promises count.

### Messages and pulses

A character of a serial line, a word of SPI, a frame of CAN, a packet of USB and a pair of samples of I2S are one event
each, `nh_msg`, with the time that they take on the wire: a fast bus has too many edges to play. I2C keeps its edges.
`rt/talk.c` carries them.

The wires count all the same. When a port sends, the runtime solves the network around its output with the line at rest
and active, and compares what each input sees with its thresholds: no difference, the right one, the reverse, or one
that comes too late by the capacitances (Elmore's sum). So no cut, swap, short, second driver or missing resistor at the
end of a bus needs a rule of its own. A transceiver passes on from one port to another (`nh_pass`).

What arrives is worked out bit by bit, with the rate of the receiver, stuffing, checksums, arbitration and
acknowledgement. The answer is `sent(.., good)`. Counting errors, retries and time-outs is up to the models of both
ends.

Serial lines, SPI and I2S have edges as well where a part on the way reads edges, and always in `Exact` and `Fine`. CAN,
USB and the pair of RS-485 never have any. A pulse train (`nh_pwm`, `nh_pwm_around`) is told to those who hear it if all
of them take it as a message; otherwise, and always in `Exact`, it makes edges. A closed switch is a wire to it, an open one
and a torn resistor (100 Mohm) are nothing; when one of them changes or somebody touches the wire, all are asked again and those
who are cut off hear that it ends. At a pin that is alone on its net it makes
them only if a scenario, a promise or a curve looks at that net: elsewhere the net rests at low. A gate driver tells how its two
transistors switch with `nh_half_bridge`, and the circuit takes their mean over a period. If that would not be the same,
the answer is false and the driver makes edges; `gate-driver/drv8323` is the example.
A floating supply that only a diode fills belongs to the bridge: the circuit finds the diode and lets it conduct for the
part of the period in which the lower transistor does. `gate-driver/half-bridge/mean.h` is the example for it.

A packet through the air (`nh_radio`) reaches every other part of the device that listens, and none is lost. A model
cannot know which part it is: to be told apart in the air it brings a number of its own. `rt/nh_net.h` stands for a
finished network stack: a network is there or not, a password is wrong, bytes come in order, a connection ends.

### Shafts

What turns together is a net of `shaft` ports, so that the netlist and its checks serve for it, too. `rt/shaft.c` adds
up torque, inertia, friction and stops, and has angle and speed between two changes in closed form. `nh_torque` is for
what drives, `nh_friction` for what rubs, losses of a gear among it. Never tell friction as a torque: it would hold
until the model looks again, and throw back a joint that has run against its stop.

### Machines

`Found::load` tells a device from a machine, `compile_machine` compiles each device once, as if it were alone,
`check_machine` holds the laws that no device can know of itself. `nihilo_ir::machine` says of each field in which frame
and unit it is. A machine that stands in a machine is gone after `compile_machine`: `Builder::within` puts its units, links, joints, cables, stops
and buses into the lists of the outer one, with its name and a stroke in front, and each kind of device stays in `designs` once. So nothing behind the front end knows of levels, and no law can miss one. The
name of a unit is all before the last `/`, for in a device no part has one in its path. `CompiledMachine::inner` keeps the inner machines as they are alone, for their own limits
and for the hashes of a package. `Machine::device(unit)` is the design of a unit with its own macros and without the parts of its harness
that a cable has replaced.

`nihilo_native::Whole` makes one `Design` of all units, with the name of the unit in front (`elbow/q3`) and a part for
each cable. It runs like any other device, with one clock; `Stand` builds, starts and plays it. Each firmware is built
in its own project, from the device alone.

The grounds of all units are one node: a supply wire has the resistance of the ground wires added to its own, and the
inductance of two wires side by side; a resistor parallel to it, the wave impedance, takes the current when it is cut. A
signal wire has its resistance only. The stimulus `wire<n>` of the cable cuts one, and with the last ground wire between
two units all wires between them open.

### Bodies

`rt/nh_bodies.c` moves a tree of links on hinges, slides and fixed joints, or free in space. It is our own, so a run
repeats to the last bit and needs no other program. `nihilo_motion::Bodies::table` writes the machine as a constant
table in C. Speeds come first, then positions with those speeds. Damping, springs, dry friction, stops and elastic gears
are taken at the end of the step and solved together with the masses, so stiffness does not limit the step; the motion
does, with an error in proportion to it. Dry friction lets a speed of 1e-6 rad/s through. A gear loses a share of the
torque, `1 - efficiency` when the motor drives and `1 - efficiency_back` when the load does; where that is all of it, no
load moves the gear from rest. Only pads touch: balls or corners with spring, damping and friction, against boxes, cylinders or the
ground. What is loose in a scene is one more link that is free in space, behind all links of the machine, with the corners of its shapes as pads and
its shapes as blocks: so one solver moves the hand and the cup, and the force between them acts on both in the same step. `friction` of
the table is NULL or has a number for each pad with each block.

In a machine `rt/body.c` joins bodies and circuit. Every 0.5 ms, and when an act begins or ends or a rotor gets another
inertia, `nh_bodies_lend` gives the shaft of each motor to the circuit, with the inertia and torque of all that hangs on
it. `shaft.c` moves it on for each change of torque. Then `nh_bodies_take` turns the speed that came out into the mean
torque of the motor, and the bodies take their step with it. A record has the angles, the pose of every free link, and which pad presses on which
block with how much; what hits what, what a camera sees and what touches are judged from that afterwards.

| module of `nihilo-motion` | promise |
|---|---|
| `mjcf`, `urdf` | read and write robots. MJCF takes all but the losses of gears; URDF has no word for rotors, springs, gears and servos. What does not fit is said (`B004`), never dropped |
| `machine` | `Moving::new` makes the bodies of a `Machine`. The base is the world, its z points up |
| `reach`, `touch` | `bring`: angles at which a tool is at a place, or the nearest one, and nothing touches; `holding`, `hardest`, `reach`: torque to stay, the worst of it, how far a tool gets |
| `reduced` | `nh_reduced` stands for a joint whose circuit and firmware are not computed. `fit` finds its values from runs of the whole joint, `apart` how far its angles are off: put that number beside every result |
| `watched` | `nh_watched` stands for a joint that is told angle, speed, torque, limit and stiffness, as over `firmware/joint-can`: its motor, board and firmware in 20 numbers, for watching and never for judging. Rotor, gear and friction stay with the bodies, so angle and speed that it gets are those of the shaft. `Watched::fitted` finds what no document says in full runs, `Tried` holds between what they lay. `examples/joint24/watched.json` are the numbers of that board, made and held against runs that the fit did not see by `crates/nihilo-native/tests/joint_watched.rs` |
| `servo` | `nh_servo` stands for a bus servo that hears a place alone, for watching and never for judging: motor, position loop and protection of its package, without the wire. What rubs in its gears depends on what presses on them, so it takes the shaft from `nh_bodies_lend` and gives it back with `nh_bodies_take`. Nothing is fitted. `examples/arm6/hub/servo.json` are the numbers of the servos of that arm, held against full runs by `crates/nihilo-native/tests/servo_watched.rs` |
| `watch` | a machine to look at: bodies, joints of a few numbers, the volts behind each cable by the currents of all joints a step earlier, the time that orders need. `c/nh_watch.h` is one block of state without pointers and needs no system, so that a page can step it. It never says that anything passes; it names the joint that leaves the range of its numbers. `nihilo sim` of a large machine finds the hardest seconds with it, and has the full joint judge them (`crates/nihilo/src/quick.rs`) |
| `identify` | stiffness, damping, friction, rotor and delay of each joint from a record of commands and angles, each with an uncertainty. The tests find every value within four times that |
| `film` | a page that plays a motion and loads nothing. `Film::dress` gives a link the shapes of its solids, by their numbers in `Film::shapes`: each is there once |

Outside of the crate places are `nihilo_ir::solid::Pose` in millimetres, inside `space::Pose` in metres; `From` in
`space.rs` is the only way between them. `solid::Pose::then` goes from the inside out, `space::Pose::carry` from the
outside in.

## Firmware

`fw/hal.h` is what portable firmware sees; the package of every microcontroller implements it. What not every chip can
do stands in headers beside it: `hal_can.h` refuses a chip that does not define `HAL_HAS_CAN`. What many devices need is
a package without parts, in portable C, such as `firmware/foc` ([JOINT.md](JOINT.md)): tests run it on this computer as
well as on the simulated chip. The bytes that are flashed in the factory are the bytes that the simulator translates and
runs.

### board.h

It is generated from the `Design` for each controller, with its own pins and all parts; `nihilo explain board.h` prints
it. Names begin with `BOARD_` and are upper case, with `_` for everything that is not a letter or digit of any script.
Two sources of the same macro are an error (E041). Pins come in the order of the roles: `sda, scl`, `tx, rx`. The last
argument of `HAL_PWM` is the `complementary` attribute of the pin map, that of `HAL_ADC` its `channel`.

### Compiler and linker

There is no C library but the freestanding headers; `fw/` supplies multiplication, division, memory functions, floating
point, `sqrtf` and `fmaf` where a chip has none. The flags of the compiler and of the linker are

    -std=gnu17 -Os -ffreestanding -fno-builtin -nostdlibinc -ffunction-sections -fdata-sections -Wall -Wextra -Werror=date-time
    -nostdlib -fuse-ld=lld -Wl,--gc-sections

with those of the package and of the core: `--target=riscv32-unknown-none-elf -march=<isa>_zicsr -mabi=ilp32`, with
`ilp32e` for a chip with E, or for Arm what `Core::flags` in `thumb.rs` says.

`fw/cortex.c`, `fw/cortex.ld` and `fw/cortex.h` start every Cortex-M; a package adds its memories and interrupts.
`_estack` in a linker script says where the stack begins, else it is the end of the RAM. Start-up code must not pass
`sp` through other addresses of the RAM, for every value counts as a depth of the stack.

### Translation

`aot.rs` finds the code in the image and writes C that counts cycles. It does not know for which processor: an
`InstructionSet` (`src/ops.rs`; `rv32.rs` and `thumb.rs` are the two) turns the bytes at an address into a list of
operations and says what classes of instructions cost. The head of `ops.rs` has the rules for such lists, `Inst::check`
tests them, `rt/nh_cpu.h` has the table of cycles. For RISC-V the package may give other numbers (`McuInfo.cycles`).

- Code that was not found ahead of time is interpreted by the same operations, one instruction at a time
  (`aot/table.rs`, `rt/interp.c`).
- Code that a program copies to RAM is translated too. Where a block does not stand in RAM as translated, it is
  interpreted.
  A finished image does not say what is copied; for Arm `aot/loaded.rs` finds it by the addresses that the start-up code
  has among its constants. What it misses is interpreted: slower, with the same result.
- Code that is made at run time works on RISC-V. On Arm it is a fault that is told, except for the few instructions that
  `InstructionSet::composed` names.
- What Arm's manual calls UNPREDICTABLE is no instruction here.

`McuInfo` says what memory a chip has:

| field | meaning for the translator |
|---|---|
| `windows` | other addresses at which parts of flash and RAM are seen. The model is not asked about them |
| `data_ram` | a second RAM for data. Nothing is executed there |
| `cache`, `data_cache` | each line of flash from which code or data comes goes through a cache that replaces the line used least recently, or the oldest one. Loops that only wait are skipped only while all their lines are in it |
| `mapped` | the size of the pages of flash that a program shows itself where it likes, as the loader of ESP-IDF does (`aot/layout.rs` reads its image). Code is translated for the place where the image wants it, and runs translated only while the table shows it there; else it is interpreted |
| `rewritable` | so many bytes behind the image may be written, and in it pages of 1 KiB in which nothing is programmed and what an image of Espressif's tools calls a partition for data (`aot/layout.rs`); a write that would change the program is a fault. They stay when the supply goes, and a snapshot has them. The model of the chip decides what erasing and programming do (`nh_flash_store()`, `nh_flash_waits()`) |

### Cores by Arm

`rt/nh_cortex.c` has what a Cortex-M has beside its instructions: priorities and nesting of interrupts, stack frames,
the way back from a handler, SysTick, sleep, faults, the registers from `0xe0000000` on. The model of a chip begins its
state with an `nh_cortex`, describes its core in an `nh_cortex_chip` and passes on what concerns the core.

- Every fault is told with what the firmware did, also if the firmware has a handler for it. A bus error comes after the
  instruction that caused it: `BFAR` is right, the saved `pc` may be a few instructions late.
- Into a handler it takes 12 cycles (M4) or 15 (M0+), 6 from one handler into the next, 29 when floating-point registers
  are stored at once, as Arm says for memory without wait states. The 8 cycles of the way back are an estimate; the M33
  counts like the M4.
- What is not modelled is told when firmware switches it on. The memory protection unit holds its regions, and `TT` tells
  what they say, but no access is compared with them: a program that switches it on runs, with one note about that.

### The model of a chip

`registry/mcu/stm32` is the example. `g431.c`, `g474.c` and `g031.c` are tables of what one chip has: blocks of
registers with address, clock enable and kind, interrupts, timers, inputs of the converters. Each includes `soc.c`,
which knows no chip, and that the kinds of blocks in `soc/`.

- A block hears of accesses only while its clock runs. Elsewhere an access is a fault, as in silicon nobody would
  answer.
- A block that is in the table and has no model says so when firmware touches it.
- A write that has no effect on the real chip at that moment is no fault; the model tells it when it would take effect.
  Where a model is stricter than its chip, say so in LIMITS.md.
- Timers go from event to event, never cycle by cycle. `tests/stm32/timer.c` compares them at random with a slow
  description that does.
- The drivers in `fw/` reach registers through `stm32_io.h` only. Tests put another file of that name in front of it and
  so run the same drivers on this computer against the model.

### Adding a chip

It needs a core whose instructions `src/rv32.rs` or `src/thumb.rs` decodes: none with double precision.

1. The part: pins, pads and alternate functions, by a generator in `tools/` from the maker's own data, never typed.
2. The model from the reference manual, block by block: clocks and their limits, flash and its wait states, pins with
   their interrupts, resets first. What is not modelled is in the table of blocks all the same, so that it is refused by
   name.
3. Start-up code, linker script, the drivers, and `hal_mcu.h` with `HAL_HAS_..` for what they can do.
4. An entry in `CHIPS` of `crates/nihilo-native/tests/drivers.rs`: its package and how it gets its supplies. That suite
   is one for all chips: `NAME.nhl` is a device with a gap for the chip and says what has to happen on its wires,
   `NAME.c` its program, which knows `hal.h` alone. The chip is there when no case is left out that it has the means
   for. `NIHILO_DRIVERS=uart,stm32g431` runs only what is named.
5. A witness that is not ours: a finished image that says the same on a board which QEMU plays, if there is one, and a
   program on the library of the maker (`tests/stm32_library.rs`).

## What a Session promises

`crates/nihilo-native/src/session.rs` documents every call. Between them this holds:

- **Building.** `build_firmware` gives one `Firmware` for each controller, `build_with` an image for them. Its design
  may be a damaged copy: a pin without a net is an open joint, a part without any a missing part, an added harness
  resistor of 50 mΩ a bridge of solder. Change `Part::pins` and `Net::pins` together. Only the object of the board is
  compiled anew.
- **Scenarios.** `begin` makes this moment time 0, sets the ambient, forgets statistics, consoles, log and waves, and
  arms steps and expectations, which the runtime judges at every step of the solver. `finish` gives the verdicts.
- **Stimuli** have a base value and at most one pulse on top. `stimulus` changes the base, at once or in a straight
  line; `pulse` hides it until it ends, and a later one replaces an earlier one. A `temperature` that nothing has set
  follows the ambient. Parameters of elements that hang on a stimulus move with it in every step of the solver.
- **Several devices.** `node: None` means all of them. A byte that the terminal of node k receives at time t is sent by
  that of node k+1 from t + 100 us on. What the last one says goes nowhere.
- **From outside.** `inject` touches any net but ground with a source, a sine or a charged capacitor. `hold_core` keeps
  a controller as if nobody had programmed it. `break_part` takes a part away or lets a controller hang or stand still;
  `Broken::Sound` mends it.
- **Snapshots** hold everything, also what `report` and `finish` return, parameters, stimuli, injections, steps to come
  and open windows.

`nihilo_native::judge` is the one place that says what a run means: `findings` turns reports into diagnostics (promises,
faults, ratings, budgets), `overloads` lists what no datasheet allows.

## The physical back end

| crate | entry points | promise |
|---|---|---|
| `nihilo-fab` | `layout`, `route`, `drc`, `factory_files`, `kicad_project`, `cost`, `order_sheet` | `layout` fails only when the parts do not fit. Connections that it cannot make stand in `unrouted`. `drc` measures the finished geometry |
| `nihilo-mech` | `enclosure`, `jig`, `obstacle` | solids called `base`, `lid`, `button-<refdes>`, `jig-foot`, `jig-bed`, `jig-clamp`, `jig-key-1`, `jig-key-2`, in the places where they are mounted. `obstacle` says why no contact of the jig gets to a place |
| `nihilo-solid` | `build`, `judge`, `strength`, `assemble` | below, "Parts that carry load" |
| `nihilo-physics` | `heat`, `rails`, `shunts`, `hot_loops`, `contacts`, `edges`, `emissions`, `findings` | reports; only `findings` judges: errors where a limit is broken, warnings where it is close |

### Coordinates, sides and layers

Board coordinates are millimetres with the lower left corner of the outline at (0, 0), y up, seen from the component
side. Heights count from there. Only `Placement` maps footprints to the board, for our geometry (`apply`) as for the
assembler (`cpl`). KiCad's angle of a part is `rot_deg` on F.Cu and `rot_deg + 180` on B.Cu.

A side of the board and a layer of copper are two things. `Face`, top or bottom, is where a part stands, a letter is
printed and the mask opens. `Copper(n)` is a layer of copper, 0 on the component side, counted downwards. Which one is
the last only the board knows: ask `BoardSpec::coppers()`, `copper(face)`, `face(copper)`. Reports say `top`, `in1`,
`in2`, `bottom`. A `Stackup` says what a board with more layers is pressed from; `copper_um_of`, `dielectrics` and
`copper_depth_mm` answer for every board.

An outline that is no rectangle is a rectangle of which something is missing (`nihilo_geom::edge::missing`). Whatever
keeps away from the edge treats that like cut-outs. Only who draws the edge asks `edge::ring`.

`nihilo_geom::copper` says what a finished layout is in copper and holes, `surface` what lies on top of it.

### Placing

`nihilo_geom::place` says where a part may stand and how far a layout is from what the source wishes. The placer keeps
that small, `drc` and `check` report it. In `layout/place/` it also minds

- the loops of power stages (`rings.rs`), found from the models of the parts, each with a capacitor of its own if there
  are enough;
- distances that nothing reports when they are not kept (`manners.rs`, all of them estimates): from the transistors of
  such a loop to analog nets, from what gets warm to a part that feels it, room for vias around a chip with a fine
  pitch;
- parts that take sparks close to their plugs (F032), large ceramic capacitors away from edge and screws (F028).

`layout` keeps the best of several attempts: fewest connections missing, then least copper above its limit of
temperature, fewest other findings, fewest wishes missed, tidiest groups, shortest tracks, with a via counted as 2.5 mm.
While connections are missing, places with many pins of both sides cost more (`crowd.rs`), and where few are missing
parts get up to 4.5 times the room. When copper gets too warm it routes the same places again with that in mind
(`layout/cool.rs`), then tries twelve others at most.

Where the source states less current than the runs show, the runs count: `nihilo_physics::demands` finds what flows,
`Shown` makes `amps` of it, rounded up to two digits so that a run which differs a little gives the same board. Router,
rules, KiCad and report use these currents. The device itself stays what the source says, so no attack runs again (F031
tells the difference).

### Routing

The router searches a grid of nodes over all layers. Tracks of different nets may first run over each other, for a price
that grows until none does. The files in `layout/route/`:

| file | job |
|---|---|
| `lines.rs`, `apart.rs` | where the lines of the grid lie, about 0.1 mm apart and through the pins of a fine pitch; a second grid for nets of more than 30 V |
| `scene.rs`, `search.rs` | what each layer is for (`Role`), what a step and a via cost (`Prices`) |
| `rooms.rs`, `taps.rs` | places kept for nets that carry much; pins that measure as nets of their own |
| `mend.rs` | after ten rounds, helps one by one those that have no way |
| `missing.rs`, `blame.rs` | what is connected, read from the finished copper; what stands in the way of the rest |

`layout/pairs.rs` lays differential pairs before all others, the router finds them as copper that is there.
`layout/pour.rs` computes areas from exact shapes, not from the grid.

`drc` shares only the primitives of geometry with the router and extracts the nets again from the copper, so a layout
that connects the wrong things cannot pass.

If you change the search:

- Three knobs matter: how many rounds nets fight (`ROUNDS`), how dear a fought place gets (`DEAREST`), how quickly they
  learn (`QUICK`, or `PATIENT` for the best arrangement alone). Try a change on several hard boards with two seeds each:
  on one it is mostly luck.
- Whatever is laid outside of the search (pairs, taps, seams, areas) must enter the grid as copper before it, or keep
  `drc`'s distances exactly after it.
- A track moves only by being searched anew.
- `tests/route.rs` has boards of small chips, `tests/dense.rs` chips with a fine pitch. `tests/route/audit.rs` is
  stricter than the factory: it also knows sharp angles and tracks that end nowhere.

### Parts that carry load

`nihilo_ir::solid::SolidSpec` is a list of features with names: forms added or cut away, edges rounded or bevelled. An
edge is meant by the two sides that meet there, `("wall.right", "foot.top")`, never by a number, and a face keeps the
name of the feature that made it. (When language models fail with CadQuery, 16 % refer to something that is not there:
[P3D-Bench](https://arxiv.org/html/2606.11152v2).)

| function | how it works |
|---|---|
| `build` | makes the features one after the other as an exact solid; M003 names the one that cannot be made. Every solid passes the complete checker of the kernel before anybody sees it |
| `judge` | holds the surface against the rules of makers, with rays from many points of it, and unfolds bent sheets |
| `strength` | puts the loads on it. There is no mesh: cells with 20 nodes stand on a regular grid, and only what lies in the solid counts (finite cell method). The worst places are solved twice more in finer cells, which tells whether the stress has settled |
| `assemble` | goes through the steps of an `assembly` with rays along the way that a part comes. A hit counts only if its neighbours 0.03 mm to each side hit as well. Of a screw the core must be free, the flanks must bite, head and key need air |

The kernel is `arris`, fixed to version 0.15.0 because its interface changes with each release; only `kernel.rs` names
it. The complete checker is there because, by its makers' count, 2,729 of 10,752 booleans of surfaces that nearly touch
fail (`tests/tolerance_band.rs` of `arris-ops`). `nihilo_ir::gear` holds the law of cycloidal gears: one set of numbers
gives the disc, as arcs within 0.001 mm of the true curve, and the cuts in all that touches it.

### The bench of whole boards

What a change of the placer or the router is worth shows only on whole boards. `crates/nihilo-fab/tests/bench.rs` lays
out eleven of our own and those of [PCBench](https://github.com/PCBench/PCBench) that `bench/chosen.txt` names.

    PCBENCH=.. FREEROUTING=".." BENCH=out cargo test --release -p nihilo-fab --test bench -- bench --ignored --nocapture

| variable | meaning |
|---|---|
| `PCBENCH` | a copy of that collection, the directory with `PCBs/` in it. Without it only our own boards are laid out |
| `FREEROUTING` | the command that starts [Freerouting](https://github.com/freerouting/freerouting), a router under the GPL. Its answers are kept in `BENCH` until the placement changes |
| `BENCH` | where boards and `bench.md` go |
| `ONLY`, `SKIP` | `ONLY=chips,starfish` takes boards by parts of their names, `SKIP=given,ours,freerouting` leaves out ways |
| `SEED`, `EFFORT`, `LIMIT` | those of `layout`, 1 and 8; seconds that Freerouting gets for a board, 600 |

A row is one way to a finished board: "given" with the places of the designer, "ours" with those of our placer, after
the comma who routes it. "ours" alone is `layout`, which places and routes in turns, "designer" the tracks that were on
the board. KiCad judges all of them. "open" are missing connections, "faults" its other findings, less those of the same
placement without tracks; ink, courtyards, libraries and vias that only lead into the ground do not count. "s" are
seconds of the clock: we make one board after the other with all threads, Freerouting four at a time.

From a board of others come outline, pads, nets and the places of connectors, switches and holes. Widths and distances
are ours. Of 679 real boards in [PCBWorld](https://arxiv.org/abs/2607.05915) Freerouting finishes 76 % of those with 31
to 100 pads and 48 % of the larger ones, best of five attempts.

The board of moteus c1 in STATUS.md is `hw/` of [mjbots/moteus](https://github.com/mjbots/moteus), commit
5d9c6693123a68a71894b2b1acdaa12868313307, plotted by KiCad 7 and read by `nihilo decompile`. Holes, sensor, power posts
and connectors kept their places, every part its side. Rules: edge 0.3 mm, gap 0.15, track 0.127, hole to hole 0.45,
`part-gap 0.2mm`; in the packages courtyards 0.2 mm and bodies 0.3 mm smaller, rings of holes at least 0.181 mm.

## From stages to a package

`fab` runs the stages in the order of their price: laws, firmware, all scenarios, layout, rules, enclosure, physics,
cost. All of these report together, so one run shows all there is to repair. With errors only the cheapest attacks
(`Attack::first`) follow. Without, all attacks and broken parts come, then the package, and last the test of finished
boards, which is added to it.

The package is written beside the old one and then takes its place, completely or not at all: not while any stage
reports an error, a scenario fails or an attack does more than it may, and not if the source changed meanwhile (F040).
Files that somebody added to the old one, such as the results of tested boards, move on. `manifest.json` has the hash of
every file in it and of every source file it was made from. `deploy` checks both and that nothing was added, and stops
there: money is spent by people.

### The verdict of a board in its machine

`report/verdict.json` in the package of a board (`crates/nihilo/src/verdict.rs`) says what the board was asked alone: scenarios, attacks, broken parts, its test, and
what the stages could not judge, which `report.md` lists as well. `fab` of a machine makes the packages of its boards first (of a device that is only bought there is none, see `is_bought` in `whole.rs`), takes one that is whole and belongs to its source
without asking anything again, and takes its verdict over for every unit that is such a board: sixty equal boards are judged once. What a verdict rests on is the seal
of the package, which covers the sources of the board, the sums of its part packages and all files; `report/boards.json` of the machine names it. A changed board so loses its own verdict
and no other. Names become those of the machine by `in_unit`, `q.G` of the unit `tip1` is `tip1/q.G`, and `of_unit` leads back; nothing else builds such names.

The machine judges what only the whole can do wrong, in its own scenarios and attacks, in full or, where that takes too long, with the small forms of its
boards, which are tried with what they meet there (see "The small form of a board").

### Adding a stage

1. Its report is a type in `nihilo-ir`; its function takes the `Design` and the results of earlier stages and gives the
   report and its `Diags`.
2. `crates/nihilo/src/known.rs` holds what all stages have found out (`Known`), `stages` in `fab.rs` calls them in the
   order of their price. Keep its result as "What is kept" says if anybody would have to wait for it.
3. `package.rs` and `report.rs` write it down, `Scene` in `view.rs` hands it to the page.
4. Every code gets a section in DIAGNOSTICS.md, every limit a line in LIMITS.md, the stage a test with a referee.
5. A command is one line in `commands!` of `crates/nihilo/src/lib.rs`. The comment above it is what `--help` and agents
   read; its arguments make the schema for MCP. It returns an `Outcome`: diagnostics, text for people, JSON for
   programs, pictures.

[STEP.md](STEP.md) says how a program outside closes a loop around a device or a machine. The part `Limbs` of
`world/limbs` leaves the bodies on its shafts to another simulator.

## Everything that needs many runs

`nihilo-lab` starts as many sessions side by side as there are processors, branches them from snapshots and puts the
results in order before anyone sees them. A `Watch` hears how far they are and can end them. With `NIHILO_TIMES=1` a command says at its end
where its time went (`times.rs`): each piece of work by the words in which it was told, how many processors had a job meanwhile, and the jobs that took most. That goes to whoever
waits and into no result: what a report says hangs on work that is counted (`Session::worked`), never on a clock.

Whoever changes a device wants to hear first whether what was wrong still is. `kept/order.rs` notes of each scenario, attack and broken part by its name whether it failed, how near it
came to a limit and how long it took, and the next time the jobs are begun in this order: what failed, what is new or came near, then the longest, so that no processor waits at the end.
What failed is told at once. The notes outlive a change of the device and of the program, for they decide only when something is begun: results are put together in the order of the jobs, as before.

### evolve

It changes only what the source allows, to values that are on stock. Each step is for those that the one before has
left:

1. Laws and whatever is known without a run: cost, lines of the parts list.
2. All scenarios with `Fast`, the shortest first, cut short once something is wrong that no later moment makes good. The
   best so far run once more with the parts at the ends of their tolerance where most is to be feared.
3. The best at all ends of the tolerance that count.
4. The best with `final_word`. This is what is reported, and whatever came within 1 % of a limit or promise is judged
   like this too.

A limit has to hold in the worst scenario, a goal counts as the mean over simulated time. One variant beats another if
it is better in a goal and worse in none, by more than the tolerances of its parts do. Of a space larger than the budget
Gaussian processes choose what to try next; `Evolution`, from `explore`, says what nobody looked at. A variant gets an
image of its own only if its firmware would read something else in `board.h`.

### faults

`list.rs` makes the faults; `image.rs` puts up to 16 switches into one image, with which pins open and touch.
A pin at the bridge of a converter gets an image of its own: with a switch before its coil every pulse is played. Each image
plays every story once sound: that gives the snapshots from which faults begin and what they are compared with.
`watch.rs` judges the promises step by step, `told.rs` whether anybody could notice, `moments.rs` chooses when. The
rounds: one moment, the other moments, the next start with second faults and accidents, what is excluded.

What is found of a fault is kept under a name made of the circuit, the firmware and the fault, never of which others were asked for. So a row of machines can
play some names each, and `faults` or `fab` with all their `NIHILO_CACHE/faults` in one place plays nothing again. That rests on three things: the images are dealt out of all
faults, and only those that are needed get played; an image whose switches break a promise of the sound device is dealt out by halves; and before the third round the
neighbours of a fault are played, too, for from them its second faults are chosen. `faults NAME` takes the longer for it if nobody is told of that fault; `--rounds 2` leaves it out.

An open pin that listens is played behind 100 kΩ at ground and at its supply, a gate at ground and at the highest
voltage that its net ever had; the worse of the two counts, and what comes after it is played for each. Leakage does not, for datasheets give only its maximum. What
a fault overloads breaks next, three links at most (`LINKS`), and the chain is one fault (IFA Report 2/2017e, 6.2.10).

### redteam

It derives its attacks from the device: connectors are touched, reversed and hit by sparks, supplies sag, buses are
disturbed, power fails at bad moments of the start.

**Does the device work?** Its own scenarios judge, begun again on the living device, with `Fast`.

- What it owes is what holds in every undisturbed run: at four moments, twice in a row, after the other scenarios and
  with the supply at both ends of its range. What breaks when a sensor stands at an end of its range is not owed under
  that attack either.
- An attack of less than 20 ms comes before the scenario, a longer one while it runs.
- `Unharmed`: the promises held throughout. `Recovered`: it keeps them again within 10 s. `Shifted`: it works, up to 5 %
  from what it was. `Unknown`: not simulated, or no promise sees what it does (R008, R022); tolerated, but not green.
  `Stuck`: the rest; its supply is cut for 2 s to say whether that helps. A device in another mode, from which a press
  or a text of its scenarios brings it back, is not stuck.

**Is anything damaged?** Datasheets judge, with `final_word`. A spark always gets such a run, any other attack one if
its `Fast` run came within 1 % of a voltage, 5 % of a current or 0.6 mA through a protection.

- A strike counts for 10 us, by current and charge as R002 says; for a part with `esd_contact_volts` that number alone.
  A gate and the wires of a transceiver have no protection in the model: there the volts count, against `gate` and `absolute`, unless the
  strike is one that `esd_bus_volts` covers.
- At an output with diodes of its own (`harm::own_diodes`) their current counts. The solver keeps no account of it, for it would have to in
  every run of a motor: the strike is played once more with a look at the ends of the diodes from 1 ns on, and once without the spark.
- A signal behind nothing but resistors is spared if what they let through while it is beyond its volts is within `esd_hbm_volts`
  (`harm::Fed`), by waves of its net and of what it counts from.
- Everything else counts, after a strike from 1 ms on: clamp current (5 mA where the datasheet is silent), `absolute`,
  `max_amps`, `ratings`. Averages are taken second by second.

What the usual scenario would hide has files of its own: loads that are off (`loads.rs`), sensors that change nothing
(`unseen.rs`, R022), a bus that is held (`blind.rs`, R024), a cell with its charger (`chargers.rs`), a clock that begins
anew (`wrap.rs`), a temperature below zero (`cold.rs`, R029), a second blow (`twice.rs`).

Pieces that differ (`differs`) are no event but another device (`whole.rs`). It plays the scenarios from power-up, with
each piece at either end of its range and with all at one end. It has to keep what the usual device keeps, what
overloads it alone is damage, and every scenario that finds a difference judges it (`Attack::also`). A piece
that a shorter scenario shows is not tried again in a longer one that shows something already. Two corners of the tolerances and two
random devices are played through all scenarios that are not long, whether anything `differs` or not, the shorter ones first and at most
until that takes as many simulated seconds as the other attacks (`whole::played`): simulated and not measured, so that every machine finds
the same. With the supply at the same end they are played through the scenarios that look at something else, and there too each time from
power-up (`Stand::anew`): what the scenario before has left behind would be told of the pieces. All other attacks
find the device at work: a scenario that it cannot play then as from power-up is no witness (R027).

### Attacks on machines

`assault` puts attacks (`MachineAction`) into the scenarios of a machine, at the moment at which each joint is fastest.
What the undisturbed run finds as well is not the attack's.

The attack `mad` presses a stop while firmware does its worst. `Stand::mad` runs `fw/mad.c` in every controller in place
of its firmware, the host moves the pins with `Session::poke`, and a pattern counts only while all controllers run that
still can. In a single device (`redteam/mad.rs`) the scenarios play with that firmware.

### The search behind a stop

`nihilo_check::stop` searches for a way in which something stays alive after the button is pressed. For every net of
`cuts` it takes the highest and the lowest voltage that the net can have for good, with every part at its worst: a way
that nobody knows to be shut is open. How long a voltage takes to fall is not looked at, nor two failures at once.

1. All ways count, also those through the inside of chips and pumps (`small`), with each supply that firmware can pull
   down there and gone. A net that is alive gets J020 if ordinary ways alone lead there and `stop/witness.rs`, which
   solves the circuit, agrees, else J024.
2. If all are dead, the supplies go of which nobody knows whether they are there (`strict`). What lives then gets J024.
3. J022 names what was dead before the press. If there is none, J021 says that no way was found. `rests_on` says what
   that rests on: it breaks one part, wire or gap between pads after the other, which takes most of the time.

If you change it:

- A chip pulls low only while its supply is sure (`feed_surely`, `feed_through_chips`). So a doubt about a supply shows
  as a live net far away.
- What gets into `sure`, `firm` or `kept_apart` by mistake can make a false J021, the dangerous error. A way or a volt
  too many makes a false J020 or J024.
- What only a datasheet knows is a word in the package, such as `keeps-apart`, never the name of a part.
- Begin with a case in `tests/stop.rs` that is wrong without the change, and one that differs in one part and needs the
  other answer. A machine that fooled the search goes into `tests/stop-cases`, where `tests/mad.rs` of `nihilo-lab` runs
  firmware gone mad on it. Last, `plan/stop/tools/judge.sh PROGRAM REGISTRY` (absolute paths) asks a release build about
  its machines and random ones: no false J021 may come.

### replay

A record of a real device and the simulated one come from the same lines of C, so what is noted and what is left out is
the same. Inputs of the record become stimuli, moved by what the last run was late. Measured values agree if they are
within two steps of the record. If the two part, three questions follow: Is it another piece of the same design (least
squares within the tolerances, H026)? Is one number wrong? Is a joint open, or are two bridged? An answer is named only
if it leaves less than 30 % of the difference and at most twice as much as the best one.

## Production test

`nihilo_lab::test_plan` makes a `TestPlan`, `coverage` says what it finds, `nihilo_mech::jig` makes what holds the board
on spring contacts. `test/test.py` in the package runs the plan with Python 3.8 or later and nothing else.

Contacts stand at test points, round plated holes and discs of bare copper (`Layout::spots`), below if one side reaches
all of them; sockets get plugs (`TestPlan::plugs`), and a net that a plug touches no spring contact. Without room for
all, ground comes first, then supplies, the programming pin and the line on which the board sends (`Q008`).

The steps come in the order that protects the board: first what is measured without power, last what only a person can
do and judge. The numbers come from runs:

1. **Candidates** are everything that contacts allow, and what a person or a terminal can follow of the scenarios
   ([FAB.md](FAB.md)). The drop of the diode that most chips have from ground to every pin shows an open joint without
   power.
2. **Limits.** Good boards differ in every value of every part, in the room (15 to 35 °C), in the supply of the jig
   (±2 %) and in what else the world does (`StimulusDef::bench`). A Hadamard matrix gives the effect of every value, and
   their sum the worst board. Around that come the error of a 3 1/2 digit meter and a quarter of the spread, but never
   more than half the way to the nearest board with a fault. For a number that follows the room `test.py` moves the
   range to what the operator measured (`TestPlan::compared`). For steps after somebody
   did something only a few boards of the matrix speak. `NIHILO_FEW_BOARDS=1` has only a few and their opposites start
   the firmware: quicker, with wider limits ([LIMITS.md](LIMITS.md)); `NIHILO_EVERY_BOARD=1` holds all against those.
3. **Choice.** One board with each fault goes through the candidates. One that a meter has found before the firmware is written
   goes no further, unless the chosen steps let it through, or a step would be there for its sake alone: then it goes
   through all of them, and the choice is made again. Steps are taken as they find most faults for each
   second of the operator, up to 70 s, and up to 180 s where one finds a fault in 2 s that no other does (`Q006`).
   `Q014` names nets where a test point would pay off. Good boards at their extremes go through the finished plan; a
   step that one of them fails goes (`Q005`), except `Power` and `Flash` (`Q007`).

What `test.py` does in reality the simulation does like this:

| step | in the simulation |
|---|---|
| `Power` | a source behind 0.1 Ω, or as much more as keeps the current at the limit: twice the most that a good board takes, at least 50 mA, and more until boards with unlucky tolerances come up as well. The voltage has to arrive within 0.1 s |
| `MeasureOhms` | `to` at 0 V, `from` fed with 0.2 V behind 1 kΩ, read once it moves by less than 1 % in 50 ms |
| `MeasureFarads` | the time to 63 % of that curve |
| `MeasureDrop` | the net is pulled below ground through 2.2 kΩ from -2.8 V. A step only if a good board shows less than 0.8 V; limits leave 0.2 V more, an estimate |
| `MeasurePlugs` | contacts of the plugs tied together, then as `MeasureOhms` |
| `Flash` | the chip is blank until then, and must have its supply within 1 s, which a supervisor may keep back; its programming pin has to follow a tool with 1 kΩ and 50 Ω |

`Coverage` counts one fault at a time: every part missing, every part that does not fit both ways turned by 180°, every
joint open, every two neighbouring pads bridged with 50 mΩ. Pads are neighbours if at most 1.4 mm of bare board lie
between them and no third pad is closer to both. `harmless` names faults that are none, `unseen` those with which a
board reads and works like a good one, `unfelt` contacts of connectors that may be loose on a board that passes:
`jig.md` and `test.py` ask for a real cable there.

## The view

There is one page, made of blocks of data that src/page.rs lists, and of `crates/nihilo/page`, which src/bundle.rs puts together into one script.
Whatever has to do with a picture is this page with other blocks in it: `nihilo view` has the runs that `view::runs` has recorded and the reports of
the stages, `view --page` a simulation, `nihilo dev` a wire to one, `film.html` of `sim --frames` and `motion --play` a single way. `nihilo view`
shows the page of the package while that is whole and belongs to the source, else a draft that says so.

- The file loads nothing. Its Content-Security-Policy knows the hash of its script and forbids all others.
- `kit/` is the framework: cells, effects, elements, words. `store.js` has the state and `sources.js` where it comes from: a simulation in a worker,
  joints that are only put somewhere, a recording, a wire. `scene.js` draws, for all of them. A sheet is a file in `panels/` that adds itself.
- The page computes nothing about the device. What is in no report is worked out in `view/data.rs`, and the texts hold no digits: that is how tests hold
  the page against the reports.
- Where nothing changes nothing is done: no picture, no timer.
- A broken limit or promise, an error or a missing stage keeps it from saying that all checks passed.

## Decompiling

`nihilo_decompile::decompile` makes a project from factory files. Copper and holes give the nets, openings in the mask
the pads, lists and land patterns the parts, the registry their meaning. Nothing relies on how a program draws, nor on
unit, origin and sense of rotation of a list: its positions are matched with the pads. A board without one of its layers
of copper is refused, because its nets would be wrong. An outline of the language has to lie within 0.02 mm of what was
drawn.

What is not known is marked in the source: `ASSUMED` where something was taken for granted, `QUESTION` where the user
has to answer. Parts that the registry lacks get a package below `packages/`. The result is compiled and compared with
the copper; `notes` tells if the two differ.

## Tests and referees

A test compares with something that is not our own work: a published number, a formula, another program.

- Each program in `crates/*/tests` has one subject (`cargo test -p nihilo-fab --test route`), and the scripts of its
  referee beside it.
- The `test/` of a package holds a device that shows what the datasheet promises, and wrong ones:
  `NIHILO_PACKAGES=sensor/ cargo test -p nihilo --test packages`.
- Random cases have fixed seeds. What takes minutes is ignored: run it by hand after changes.
- CI tests on a branch what that touched, on the main line everything (`.github/parts.py`). There the test programs of a
  machine overlap (`.github/beside.py`), so each of them keeps its files in directories that no other program uses, and one that measures itself
  against the clock is named in `CLOCK` of parts.py. `.github/minutes.py` reads from the logs how long they take.

`tools/setup.sh` installs the referees on Debian or Ubuntu. A test whose referee is missing says so and passes
(`cargo test -- --show-output` shows it); in CI it fails where everything is tested.

| referee | what it judges |
|---|---|
| ngspice | circuits, half bridges, motors, losses, attacks, resistances of the production test, the search behind a stop |
| QEMU, also that of Espressif | instructions, programs and finished images for RISC-V and Arm |
| disassembler of LLVM | the decoders |
| OpenOCD | the command that puts a program into a RAM through a debugger |
| libraries and firmware of others: ST, Pico SDK, TinyUSB, moteus, KRC, ODrive | the models of chips and of USB |
| KiCad with its samples, gerbv, gerbonara | design rules, files for the factory, `decompile` |
| OpenCASCADE, trimesh | solids and STEP files |
| MuJoCo, ruckig, LeRobot | bodies, motion, bus servos |
| finite elements in Python, atlc, tables of NEC2 | heat and copper, impedance, emissions |
| Chromium, Gymnasium | the pages, `nihilo step` |
| PCBench, Freerouting | the bench of whole boards |
| a real ESP32-C3 board on USB | what [TRUTH.md](TRUTH.md) lists |
