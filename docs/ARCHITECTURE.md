# Architecture

Nihilo compiles one hardware source to two targets: a native executable that
behaves like the finished device, and the files a factory needs to build it.

```
 hw/main.nhl ─┐                          ┌─ nihilo-native ──► ./sentinel      (sim, evolve, redteam)
 fw/*.c       ├─► nihilo-lang ─► Design ─┤
 registry/    ┘        │                 ├─ nihilo-check  ──► diagnostics
                       │                 ├─ nihilo-fab    ──► Layout, Gerber, drill, BOM, CPL
                   nihilo.lock           ├─ nihilo-mech   ──► STEP, STL, jig
                                         └─ nihilo-physics ─► heat, rail drop, edges, emissions
 Gerber, drill, BOM, firmware.bin ──► nihilo-decompile ──► hw/main.nhl
```

| crate | job | may depend on |
|---|---|---|
| `nihilo-ir` | types every stage shares: `Design`, `Layout`, `Diag`, reports | nothing |
| `nihilo-geom` | plane geometry: exact gaps, areas of polygons, areas with arcs; what current, voltage and impedance ask of copper | ir |
| `nihilo-lang` | project directory → `Design`: parser, packages, inference, pin assignment | ir |
| `nihilo-native` | `Design` + firmware → executable → `Session`; the C runtime is in `rt/`, the firmware interface in `fw/` | ir, lang |
| `nihilo-motion` | links and joints: robot descriptions in and out, kinematics, tables for the engine `rt/nh_bodies.c` | ir |
| `nihilo-check` | static laws, milliseconds | ir, geom, mech |
| `nihilo-fab` | placement, routing, design rules, factory files | ir, geom, physics |
| `nihilo-mech` | enclosure and jig solids, STEP and STL | ir, geom |
| `nihilo-solid` | parts that carry load: exact solids from named features, mass, STEP and STL | ir |
| `nihilo-physics` | steady heat, copper drop, edge quality, emission estimate | ir, geom |
| `nihilo-lab` | whatever needs many simulations: evolve, redteam, replay, test plan and its coverage | ir, geom, lang, native, check, mech |
| `nihilo-decompile` | factory files → source | ir, geom, lang |
| `nihilo` | the CLI, the MCP server, the viewer, order packages, `init` | all |

`registry/` holds the standard packages. It is compiled into the binary.
[LANGUAGE.md](LANGUAGE.md) describes the source language.

## Rules for the whole code base

- **One source of truth.** A fact about a part lives in its package and nowhere
  else. Firmware learns pins, peripherals and part values from the generated
  `board.h`; the simulator, the layout and the test plan read the same `Design`.
- **Same input, same output.** Every stage is deterministic, whatever the number
  of threads: seeds are explicit, no result depends on hash-map order, on the
  clock or on which thread finished first. Only `host_seconds` may differ.
- **Units.** `f64` in SI base units. Geometry is in millimetres and says so in
  the name (`_mm`). Temperatures are °C.
- **Every complaint is a `Diag`** with a stable code that `nihilo explain`
  documents (`docs/DIAGNOSTICS.md`). Stages collect as many as they can instead
  of stopping at the first. Bad user input never panics.
- **Nothing is claimed that was not computed.** Estimates carry their basis.
  What a stage does not model is listed in [LIMITS.md](LIMITS.md) and [STATUS.md](STATUS.md).
- **Third-party EDA tools are referees, not parts.** ngspice, QEMU, KiCad, gerbv
  and OpenCASCADE appear only in tests. A test whose referee is not installed
  says so and passes (`cargo test -- --show-output` shows it); CI installs all of
  them, and `.github/workflows/ci.yml` is the list to install them from.
  At run time Nihilo needs one thing: clang 18 or later with lld
  (`NIHILO_CLANG` overrides the name). `NIHILO_CACHE` names another place than
  `build/cache` for what is compiled, and `NIHILO_REGISTRY` a directory of packages to use
  instead of those in the binary.

## Machines

```rust
// nihilo-lang
pub enum Found { Device(Box<Project>), Machine(MachineProject) }
impl Found { pub fn load(dir: &Path) -> Result<Found, Diags>; }  // the nearest nihilo.toml
pub fn compile_machine(p: &MachineProject) -> CompiledMachine;    // each device once, as if alone
// nihilo-check
pub fn check_machine(m: &Machine) -> Diags;                       // what no device can know of itself
```

`nihilo_ir::machine` has the types. A `Unit` is one use of `Machine::designs[unit.design]`;
`Machine::device(unit)` is the design with the macros of this unit and `Unit::replaced` lists the
parts of its harness that are not there. Angles are radians, a slide has metres and newtons in the
same fields. `Joint::at` places the frame of the child in that of the parent while the joint is at
0, and `Joint::axis` is in the frame of the child. `Drive::ratio` is radians of the shaft per radian,
or per metre, of the joint. `Machine::mass(link)` includes what is mounted on it, as a point.

## The native back end

`nihilo_native::build(&Project, &Design)` produces one executable. It is linked
from objects that are compiled separately and cached under the hash of everything
that went into them, so an edit recompiles only what it touches:

| object | content | compiled again when |
|---|---|---|
| runtime | `rt/*.c`: scheduler, circuit, bus decoding, protocol | Nihilo changes |
| models | one per behavioural model used | its package changes |
| firmware | what the chip is flashed with | its sources change after preprocessing, or flags or linker script |
| translation | the image as C | the bytes of the image change |
| board | tables and the solvers generated for this circuit | the netlist changes |

Part *values* are data, not code: a `Session` takes them from the `Design` it is
started with. Changing a resistor recompiles nothing, unless the firmware uses its
value.

### The system below

The process of a session asks the system for five things: bytes from and to the other side, a cry on
standard error, a tick for each quarter of a second it has computed, and a word before it dies of a crash.
`rt/host.h` names them; `host_posix.c` and `host_windows.c` do them, and nothing else in `rt/` knows a system.
`session/line.rs` is the other end. On Windows clang has no C library. `src/host.rs` therefore brings the
declarations that models may use (`rt/windows/*.h`), links with `ucrtbase.dll`, which belongs to the system,
and adds what that has not (`rt/windows/base.c`). A model that includes another header does not compile there.

### Device state

Everything that changes during a run lives in one block of bytes per simulated
device, without pointers in it. A snapshot is a copy of the blocks and of what was
recorded so far; several devices are several blocks; a snapshot saved by one
process continues in another process of the same image. However long a run is, what is
recorded of it stays below a hundred megabytes for each device: the longest curve keeps
its beginning and what lies around steps, faults and verdicts, and becomes one pulse for
every step of time in between; looks at displays become rarer. The text that terminals receive
is the exception: all of it is kept, a byte for each byte sent. Models are written against
`rt/nh_model.h`, processor models also against `rt/nh_cpu.h`; `rt/nh_circuit.h`
separates the scheduler from the circuit. These headers are the contract; read
them first.

### Time

Time is an unsigned 64-bit count of picoseconds and never goes backwards. Every
event is handled with `nh_now()` equal to the moment it is due, in the order of time.
At equal times:

1. windows of expectations that close,
2. what comes from outside: ends of pulses and moving values by the number of the
   stimulus, then steps of the scenario in the order of the source, then letters from
   the neighbour,
3. the circuit: supplies going off, supplies coming on, inputs, each by part and pin,
4. messages that begin and end, and the edges of pulse trains, by port and pin,
5. wake-ups, by part,
6. windows that open.

The core may be ahead by less than one basic block (at most 64 cycles), and only with
work nobody else can notice: registers, RAM, reads of the image. What is due and concerns
other parts alone does not bring it back: it takes place while translated code is under way,
in front of an access or during a loop that only waits, and nobody can tell the difference.

```
loop
    t = earliest of: circuit, wake-ups, scenario, end of run
    if the core is awake and stands before t
        run translated code until t, or until it falls asleep,
        or until something it did makes an earlier t
        continue
    handle what is due at t
```

With several controllers the core that is furthest behind goes on, at equal times the first in
the order of the parts, and only until another one is. What they do outside of themselves
therefore happens in the order of time. While one waits in a loop, or is known not to touch
anything outside for some cycles, the others have their turns until then without bringing it back.
Each has its image; two with the same firmware share one.

An access to a peripheral happens at the start of its instruction. If something
else is due before that, the core returns with the instruction still ahead of it.
Interrupts are taken where the core stands when the SoC model finds them, at most one
block late. Hence results do not depend on where a run is cut into pieces:
`run_until(1)`, `run_until(2)` gives the same bytes as `run_until(2)`.

### Circuit

The electrical truth is the net voltage. Pins are never copied to each other;
they are conductances into the same node.

- A digital output is a conductance (`1/drive`) to the net of its supply pin when
  high and to the part's ground when low. Pulls work the same way. A virtual part
  whose output names no supply drives from an ideal source of its `volts`
  parameter.
- A digital input switches to high above its `vih` and back to low below its
  `vil`, both evaluated at the present supply voltage. The levels a datasheet
  guarantees are thus the levels that count.
- Every net carries the capacitance of its pins (5 pF where the datasheet is
  silent, nothing for passives) plus 2 pF for each pin's share of the trace.
- Digital and analog pins have protection that conducts beyond the supplies. What
  goes through it is recorded per pin. A pin whose `over-supply` is more than 1 V has
  none towards its supply: with an `absolute` it conducts to ground 3 V above that.
- A behavioural model is off, high-impedance and draws nothing until its supply
  exceeds `supply_on`; it stops below `supply_off` and starts from zeroed state,
  10 us later at the earliest. After less than 1 ms of life the pause is twice as long
  as the last one, up to 1 ms.
- At time 0 everything is discharged.

### Messages

A character of a serial line, a word over SPI, a frame of CAN, a packet of USB and a pair of samples over I2S are one event each, `nh_msg`,
with the time that they take on the wire. `rt/talk.c` carries them. The wires count all the same:
when a port sends, the runtime solves the small network around its output twice, once with the
line at rest and once with it active, with every resistor, coil, switch, transistor, pull and
other output that hangs there, and compares what each input sees with its thresholds. An input
may see no difference, the right one, the reverse, or one that comes too late, which follows from
the capacitances (Elmore's sum). So a cut, a swap, a short, a second driver and a missing
resistor at the end of a bus do what they do in reality, without a rule for any of them. A
transceiver is a part that passes on from one port to another (`nh_pass`).

What a receiver makes of it is worked out bit by bit: a character is sampled where a receiver at
its own rate samples it, a frame of CAN has its stuffing and its checksum, loses arbitration to a
lower identifier, and fails if nobody acknowledges it, if its sender does not see its own bits or
if a node that is set to another rate disturbs it. The answer is `sent(.., good)`; counting errors
as the standard says is up to the model of the controller. A packet of USB at full speed has its
checksum, its stuffing and the pause before it; on swapped wires, or while the other end talks too, it
arrives damaged. Which packet follows which, retries and time-outs are up to the models of both ends.

Not everybody knows messages. If somebody on the way reads edges, and always in `exact`, a serial
character and a word over SPI are made of edges as well. A part with `spi()` gets the word and is not told of
the edges that belong to it; if none that is selected has `spi()`, the answer is what MISO is at the edges.
A port that hears characters samples those that others make bit by bit. A frame of I2S is told at its end to all parts with
`sound()`, which then say what they put on the wire during the next one.

A pulse train (`nh_pwm`, and `nh_pwm_around` with the pulse at both ends of the period) is told to those who hear it
if all of them take it as a message; otherwise it makes edges on the wire. A part that is told may answer that it wants the
edges, and may ask to be asked again (`nh_pulses_again`), always at the start of a period. A part that would
rather make its edges itself, as a timer whose pulses change, asks before whether anybody is told (`nh_pulses_heard`). In `exact` there are always edges.

### Radio

A packet through the air (`nh_radio`) reaches every other part of the same device whose model has `radio()` and
which is on, 100 us later, in the order of time and with the letters of the neighbour at equal times, by part.
The runtime knows no names, distances, collisions or losses. `rt/nh_net.h` holds what a station, an access point and
a computer behind it have agreed on: it stands for a finished network stack, whose user sees that a network is
there or not, that a password is wrong, that bytes come in order or a connection ends, and no frames of
802.11 or segments of TCP. Models that want to be told apart in the air bring a number of their own, for a
model cannot know which part it is.

A gate driver that knows how its two transistors switch says so with `nh_half_bridge`, and the
circuit takes their mean over a period instead of a dozen edges. It answers false where that would
not be the same, and the driver makes the edges. `gate-driver/drv8323` is the example: how it finds the
beat of the pulses, when it begins and what ends it.

### Shafts

What turns together is a net of `shaft` ports. `rt/shaft.c` adds up torques, moments of inertia,
friction and stops, and has the angle and the speed between two changes in closed form, so a shaft
costs nothing while nobody asks for it. `nh_on_shaft` tells a part what the others have said, for a
gear or a servo whose losses depend on it.

[analog.md](../crates/nihilo-native/rt/analog.md) has the equations, how the
circuit is cut into clusters, and what is measured. A signal net with linear
elements only is solved in closed form; everything else gets a nodal solver with
variable step, generated for exactly this cluster. A cluster that has settled costs
nothing.

`Fidelity` sets the tolerances, and whether a bridge with a coil or a motor behind it switches or goes by the mean
of its period: `Fast` for everyday runs and searching, `Exact` for attacks and the final word, with every pulse. A converter
makes half a million pulses in a second, so where a circuit has such a bridge the final word is `Fine`, the
tolerances of `Exact` with the mean. `final_word` decides that from the circuit alone, never from the time it takes.
What the mean leaves out is measured: `windows` runs the stretch in which the supplies come up and the one with the
heaviest load from the same snapshot by the mean and, after `Session::every_pulse`, pulse by pulse. All
are checked against ngspice.

### Machines

`nihilo_native::Whole` makes one `Design` of a machine: the parts and nets of all units, with the name of the unit
in front (`elbow/q3`), and a part of its own for each cable. It is compiled and run like any other device, so
snapshots, reports, waves and tapes are those of a `Session`, all units have one clock, and their controllers take turns as
those of one board do. Each unit's firmware is built in its own project, from the device alone.

    let stand = Stand::build(&machine, root, &projects)?;     // projects: of machine.designs
    let mut s = stand.start(Fidelity::Fast)?;                 // a Session of stand.whole.design
    let played = stand.play(&mut s, &machine.scenarios[0], &RunOptions::default())?;
    played.checks[i]                                          // of expects[i]; None: about heat
    played.motion.links[stand.moving.joints[j]].angle         // of joint j at the times motion.at

`Whole::part` and `Whole::net` lead from a unit to that design; `Whole::scenario` is the scenario without what is about
joints. The grounds of all units are one node. A supply wire has the resistance of copper with that of the ground wires
added, and the inductance of two wires side by side; the resistance in parallel to it, the wave impedance, takes the
current when the wire is cut. A signal wire has its resistance only. Each has a contact that the stimulus `wire<n>` of the
cable opens. When the last ground wire between two units is cut, all wires between them open, since no current comes back.

`rt/body.c` joins the bodies to the scheduler, in images of machines only: `NH_BODIES` is due every 0.5 ms and when an act begins or
ends. Until then `nh_shaft_lend` has given each motor's shaft to the circuit with the inertia and the torque of all that hangs on
it, and `shaft.c` moves it on whenever a part changes its torque. Then the bodies take the step with the mean of what the parts
did. Friction and stops that parts state themselves act within the step; the inertia they state goes to the rotor. State
of the bodies is in the block of the device, acts and motion on its tapes, so a snapshot holds them. `Moves` is what a scenario does
to bodies, `Session::begin_moving` takes it. For runs without an end `Session::move_bodies` does the same at once, and
`Stand::moved` is the motion since the last question.

`Stand::film(&played.motion)` is a `nihilo_motion::Film` of it, 100 pictures a second with the torque of every gear;
`film.page(title)` makes one page of HTML that needs nothing else. A motor with brushes, a gear of 20:1 and an arm agree with
their equations within 0.003 rad over 0.4 s, with 2 degrees of play and a soft spring in the gear within 0.004 rad
(`tests/machine_drive.rs`). The lever of the examples falls as in MuJoCo within 0.09 degrees, with the firmware and the circuits of its
boards (`nihilo-motion`, `tests/machine.rs`).

### Bodies

`rt/nh_bodies.c` moves a tree of links on hinges, slides and fixed joints, or free in space. Whoever steps it, in a machine
`rt/body.c`, says with which torque each motor turns, and reads angle and
speed (`nh_bodies.h` is the contract). The machine is a constant table that
`nihilo_motion::Bodies::table` writes as C; what changes is one block without pointers, as everywhere.

    let (bodies, said) = nihilo_motion::mjcf::read("so101.xml", nihilo_motion::SO101);
    let c = bodies.unwrap().table("machine");      // const nh_machine machine
    // compile it with nihilo_motion::ENGINE and nh_math.[ch]

    nh_bodies_start(&machine, b);
    for (;;) {
        nh_bodies_motor(b, link, newton_metres);   /* at the shaft, stays until changed */
        nh_bodies_step(&machine, b, 1e-3);
        nh_bodies_shaft(&machine, b, link, &angle, &speed);
    }

Speeds first, then positions with the new speeds. All that is stiff is taken at the end of the step
and solved together with the masses: damping, springs, dry friction, stops, elastic gears with play. That
is the minimum of a convex function; Newton's method finds it in one or two rounds, and
`nh_bodies.unsolved` counts the steps where it did not. So no friction or stiffness limits the step; what does
is the motion itself, with an error proportional to the step.

Dry friction is ideal but for a speed of 1e-6 rad/s that it lets through. A stop is as good as rigid and does
not bounce. Friction and damping of the motor come before the gear. The gear loses a share of what they leave, `1 - efficiency` when the motor drives and
`1 - efficiency_back` when the load does, as dry friction that follows the torque of the step
before. With `Gear` the rotor moves by itself behind a spring with play.

What shall touch gets pads: balls or corners on a link (`Bodies::pad` puts them on its solids), each a spring with damping and
friction, against blocks: boxes or the ground, on a link or in the world. They are solved together with all the rest, so a stiff
pad needs no small step. Friction acts against the way of the slide, up to `friction` times the force across of the step
before; what it holds creeps by 1e-6 m/s. Pads and ground cost little; a pad on one link that touches another makes the matrix a
full one.

A circuit takes many steps within one of the bodies. `nh_bodies_lend` gives it the shaft of each motor for that time:
an angle, a speed, an inertia and a constant torque with everything in them that hangs on it, rubs or stands at a
stop. `nh_bodies_take` turns the speed that the circuit ends with into the mean torque of the motor, and after the step the
shaft has that speed.

A model that turns a shaft tells what drives as `nh_torque` and what rubs, losses of a gear among it, as `nh_friction`. Friction
that a model works out itself and tells as a torque holds until it looks again, and by then the joint may have run against its stop: it
is then thrown back.

The arm of `registry/world/so101` does the same in a device: its six joints are shafts, on which servos hang, and the
engine is asked every millisecond.

`nihilo_motion::mjcf` and `urdf` read robots and write them. MJCF takes everything but the losses of
gears: a gear that gives way becomes a rotor of its own and a tendon with a dead band. URDF has no word
for rotors, springs, gears and servos. Whatever does not fit is said (`B004`), never dropped.

The geometry of motion is in `reach.rs` and `touch.rs`. `Bodies::poses` goes forward. `Bodies::bring` goes back:
a place, and if wanted a direction or a whole orientation, become angles within the ranges at which nothing touches,
from where the machine stands and then from 65 other poses; without a solution it returns the nearest place it found.
`Bodies::holding` is the torque that keeps every joint still, `Bodies::hardest` the most that each has to hold and
in which pose, with what that asks of the shaft of its motor as a share of `Motor::lasting`, and `Bodies::reach` the box and the
greatest distance that a tool gets to. These need no grid: along a single joint every such value is
a + b cos q + c sin q, so each joint has its best angle in closed form, and going round them climbs to a
maximum. `Touch` finds links that stand in each other, by the distance between simple convex solids, and how far a
joint can turn before something touches.

A joint whose circuit and firmware are not computed is an `nh_reduced` (`rt/nh_reduced.h`): stiffness, damping, delay,
a target of limited rate and acceleration, a lag, the limit of the board, the line from the torque at rest to the speed without load, one
heat store. `Reduced::fit` finds the values from runs of the whole joint, first at 1500 places all over what is possible, then
downhill from the best four, and leaves out every limit that the runs do not need. `Reduced::apart` lets it move by itself
under everything that acted in a run and says how far the angles are apart; that number belongs beside every result
that used it. The Rust that is fitted and the C that runs give the same bits.

`machine::Moving::new(&Machine, rotor)` makes the bodies of a machine: links from the base outwards, masses with what is mounted on
them, joints with their friction, ranges, gears. `Moving::links` and `Moving::joints` say which link of the bodies is which. `rotor`
gives the moment of inertia behind a drive; `machine::rotor` adds up the parameters `inertia` (kg m2) of the parts on its shaft. The frame of the base is the
world and its z points up. `Moving::acts` takes `block`, `release`, `load` and `push` out of a scenario, and `acts_table` writes them for
`rt/nh_acts.c`; `Moving::film` makes the film of a run from angles and torques; what acts follows from the time alone, so there is nothing to copy with a snapshot:

    nh_acts_tell(acts, acts_count, now, b);        /* ps, before each step of the bodies */
    nh_bodies_step(&machine, b, h);
    b->link[k].angle, .speed, .passed              /* passed: what the gear gives to the joint */

Outside of the crate places are `nihilo_ir::solid::Pose` in millimetres, inside `space::Pose` in metres; `From` in `space.rs` is the only
way between them. Beware: `solid::Pose::then` goes from the inside out, `space::Pose::carry` from the outside in.

`identify` finds stiffness, damping, friction, rotor and delay of every joint from a record of
commands and angles alone, as a real machine gives them, and if the record shows them the limits of the target, the most torque that the loop
asks for and what the gear loses. The links weigh what the description says. The whole machine is played
to the commands (`c/replay.c`) with other values until its angles are those of the record; as the joints hardly disturb each other, one replay
tries a value of each at once until the last few rounds. Volts and amperes of a motor, if there, give its resistance and its constant from sums over
stretches of 0.1 s, so that no angle has to be differentiated. The uncertainty is that of leaving out one stretch of the record after the other.
From 16 s of an SO-101 that MuJoCo moved, seen 50 times a second through an encoder of 4096 steps, it finds the
stiffness and damping of the five joints that carry something within 5 %, friction and rotor within 10 %, in two to four minutes,
and nothing is off by more than four times its stated uncertainty. With motors that give out at 2 N m, it finds that, stiffness,
damping and rotor of the four that carry most within 1 %. From 12 s of the arm of `examples/arm-driver`, whose firmware, board and
six STS3215 were simulated, the three joints that carry the arm come to within 0.12 degrees (root mean square), and to these values:

| | of the servo's model | lift, elbow, wrist |
|---|---|---|
| stiffness | 18.2 N m/rad | 17.9, 17.7, 16.8 |
| damping | 1.26 N m s/rad | 1.18, 1.17, 1.10 |
| friction | 0.20 N m | 0.19, 0.19, 0.18 |
| rotor | 0.028 kg m2 | 0.024, 0.023, 0.022 |
| loss of the gear | 52 % | 52, 52, 48 |
| most torque of the loop | 6.4 N m | 6.0, 6.0, 5.6 |
| acceleration of the target | 39.0 rad/s2 | 39.0, 38.7, 38.9 |

That record is of a servo with one dry friction and a loss in proportion. The STS3215 of the registry has had a friction since that grows with the load in
another way at rest than in motion, which `identify` has no words for. A record of the same arm with it, tried by hand on 25 December 2026 and by no
test, is still met within 0.13 degrees (root mean square), but the values are farther off: stiffness 17.8, 18.2, 16.5 of 18.6; damping 1.03, 1.09, 1.05 of 1.27; rotor 0.013, 0.022, 0.017
of 0.023 kg m2, up to 11, 19 and 44 % too low; the acceleration of the target 7.67, 7.66, 7.67 of 7.67.

The valleys of such a search are long and have false ends, so it starts from several places, also from what fits another joint. The last corrections play in steps of 0.1 ms, and slopes are taken
along directions that differ (`Search::basis`): on a jaw that weighs nothing all values could grow together unseen, and the
uncertainty has to say so.

`Film` is what a page needs to show a machine at any moment: the links with their solids once, and per joint only the
moments between which its value does not change evenly, as differences of whole numbers. Ten seconds of an SO-101 that never
rests are 13 kB of JSON and put no link off by more than 0.2 mm. A page multiplies the poses along the tree as `Film::poses` does.
`Film::page` is a file that plays it (`crates/nihilo-motion/page/film.js`, WebGL, nothing loaded); `film::PLAYER` and `film::STYLE`
put the same player into another page. `Film::curve` adds what a joint went through (torque, force, current, voltage, temperature, with
its limit): one chart for each quantity, a pointer in it moves the machine to that moment, and a table says every value at it.
`Film::dress` gives a link its real shape instead of simple solids: numbers of `Film::shapes`, triangles such as `nihilo-solid` makes them, each at its
place, so what several links wear is there once. In the page of a machine the shapes stand beside all its films. `nihilo::dressed` makes them once and keeps
them in the cache. In Chromium its poses agree with those of `Film::poses` to 1e-12, and every link drawn alone
fills the box that its solids should fill to a pixel.

The judge is MuJoCo 4.2.0 (`crates/nihilo-motion/tests`). Accelerations of 300 random states of the SO-101
agree to 8e-16 of the largest, of 24 random trees with several joints per body, slides and free bodies to 3e-13. Seven
seconds of the SO-101 with friction, servos and stops stay within 0.09 degrees. Robots that
we write accelerate in MuJoCo like the originals (5e-11 as MJCF, 6e-9 as URDF), and an arm with play in its elbow
stays within 0.05 degrees of the engine for a second. A bus servo whose winding, bridge and loop are computed step by step
gives its values back within 1 % of the formulas (2 % if its target also has a limited acceleration), and the reduced one stays within 0.04 degrees of it at steps of 0.5 ms, within
0.1 degrees at 1 ms with an encoder of 4096 steps. Distances between 795 pairs of
solids agree to 2e-10 m, the links that touch in 400 poses of the SO-101 are the same, holding torques agree to
1e-14 N m, and 20 000 random poses never ask for more than the hardest one. A brick of 1 kg stays on a slope up to the angle
of its friction and slides down a steeper one with the acceleration of the formula within 1 %, a ball comes back from the floor as
fast as a damped spring throws it within 0.2 %, and two jaws hold a box from the force on that friction needs. The SO-101 finds its
angles, takes a cube from the table, carries it aside and puts it down within half a millimetre. A step of the SO-101 takes
2 us, so with 1 ms steps the arm runs some 500 times faster than the clock.

### Firmware

`fw/hal.h` is what portable firmware sees; every microcontroller package
implements it. `board.h` is generated from the `Design` for each controller (`Design::mcus`),
with its own functions and all parts:

```c
#define BOARD_NAME "sentinel"
#define BOARD_VERSION "0.1.0"
#define BOARD_LED     HAL_PIN(PD4)                       /* mcu.out(led)    */
#define BOARD_BUZZ    HAL_PWM(PD2, TIM1, 1, 0)           /* mcu.pwm(buzz)   */
#define BOARD_BUS     HAL_I2C(PC1, PC2, I2C1)            /* mcu.i2c(bus)    */
#define BOARD_BUS_HERTZ 400000                           /* its members and pull-ups allow this */
#define BOARD_LINK    HAL_UART(PD5, PD6, USART1)         /* mcu.uart(link)  */
#define BOARD_VSENSE  HAL_ADC(PA2, 0)                    /* mcu.adc(vsense) */
#define BOARD_REMAP_TIM1 0                               /* pin-mux fields  */
#define BOARD_ENV_ADDRESS 0x44                           /* I2C targets     */
#define BOARD_USB_RCC1_OHMS 5100                         /* part values     */
#define BOARD_V3V3_MILLIVOLTS 3300                       /* supplies        */
```

Rules: names are upper case with everything that is not a letter or digit turned
into `_`; letters of all scripts stay, `mcu.in(按钮)` gives `BOARD_按钮`. Two sources of
the same macro are an error (E041). `HAL_PIN` serves both `in` and `out`. Pins come in
the order of the roles: `sda, scl`, `tx, rx`. The last argument of `HAL_PWM` is the
`complementary` attribute of the pin map, that of `HAL_ADC` its `channel`. Resistances
are in ohms, those that are not whole numbers in milliohms (`_MILLIOHMS` instead of
`_OHMS`), capacitances in picofarads (`_PICOFARADS`), rounded. Numeric parameters of other
parts follow as `BOARD_<part>_<parameter>_<unit>`; LANGUAGE.md lists the units.

Start-up code sets `sp` without passing through other addresses of the RAM, with `lui`
and `addi` for example: whoever watches the stack takes every value of `sp` seriously.

The image is linked by clang for the real chip with
`--target=riscv32-unknown-none-elf -march=<isa>_zicsr -mabi=ilp32e` (`ilp32` without
E) `-Os -ffreestanding -fno-builtin -nostdlib -ffunction-sections -fdata-sections
-fuse-ld=lld -Wl,--gc-sections` and the package's own flags. There is no C library:
firmware can include the freestanding headers, and `fw/builtins.c` and
`fw/softfloat.c` supply multiplication, division, memory functions and floating
point where the chip has none, `fw/math.c` `sqrtf` and `fmaf`.

For a Cortex-M the target is `thumbv6m-none-eabi`, `thumbv7em-none-eabihf` with
`-mcpu=cortex-m4 -mfpu=fpv4-sp-d16`, or `thumbv8m.main-none-eabihf` with `-mcpu=cortex-m33 -mfpu=fpv5-sp-d16`. `fw/arm.c` gives those routines the names and the ways of passing
values that Arm's run-time ABI asks for. What starts such a chip is the same for all of them:
`fw/cortex.c` from reset to `main()`, `fw/cortex.ld` with the sections, `fw/cortex.h` for the
vectors, the interrupt controller and code in fast memory. A package adds its memories and
its interrupts. `tests/arm_firmware.rs` starts such firmware on machines that QEMU plays, and compares the simulator with them. `tests/thumb/storm.c` is firmware
that lets exceptions nest, wait, chain and fail in random order; the core has to do what QEMU's does.

The same bytes are flashed in the factory and translated for the simulator:
`aot.rs` finds the code and emits C that counts cycles by the
table in `nh_cpu.h`. It does not know which processor it translates for: an
instruction set (the trait `InstructionSet` in `ops.rs`; `rv32.rs` is the one for RV32 with
E or I, C, M, Zicsr) turns the bytes at an address into a list of operations - registers
by number, loads, stores, arithmetic, flags, a guard, jumps, events - and says what classes
of instructions cost and which registers are the stack pointer and its companions. For RISC-V the package gives the numbers (`McuInfo.cycles`): the decoder looks at the instruction behind a load,
and what a register of the chip takes longer than the RAM is charged where the address is known, at run time.
A loop that waits learns from the first look ahead how many of its loads go to such registers. The rules for such
lists stand at the head of `ops.rs`, and `Inst::check` tests them. Code it did not find ahead of time is interpreted by the
same rules, one instruction at a time: `aot/table.rs` writes the same operations as numbers, for every
halfword of the image, and `interp.c` carries them out, so there is one decoder for both ways. Code
that the program copies to RAM is translated, too: each block is
compared with what stands in RAM before it runs, and what has changed is interpreted. If it is an
instruction that stands anywhere in the image, that has an entry already. For RISC-V
`interp_rv32.h` decodes what does not; on other processors code that is made at run time is a fault
that is told, apart from the few instructions that `InstructionSet::composed` names because a known library makes
them: the SDK of the RP2350 writes jumps into RAM to chain the handlers of an interrupt.

A chip has one flash and one RAM; `McuInfo.windows` names the other addresses at which parts of them
are seen: tightly coupled RAM, flash that is mapped twice. `aot/memory.rs` turns an address into a place
in one of the two, for the translator, and `place_at()` does it in `interp.c`. A constant address in a
window costs nothing, one that is computed goes the slow way behind the comparison with the RAM itself.
`McuInfo.data_ram`, a second RAM
for data, is such a window onto the bytes that the model keeps behind those of the first; an instruction is not fetched
there. A model is not asked about addresses in windows. Of the flash only the image has entries in the
tables; what is erased behind it is one directive for the assembler, so that 4 MiB cost no time.

With `McuInfo.cache` each line of flash from which code is fetched goes through a cache that replaces the
line used least recently, or the one that came first, translated and interpreted alike: `NH_LINE` stands in a block where a line
begins, `through_cache()` in front of an interpreted instruction. A line that is not there costs what
the model has said; a run may end there, or the core would get further ahead than 64 cycles. Loops
that only wait are left out only while all their lines are there. What is read from flash as data is paid
for behind the load, `NH_READ` where the translator knows the address and has put the value in its place,
`nh_image_read()` elsewhere, through the same lines or those of `McuInfo.data_cache`. The cycles are
compared with a count of our own over QEMU's list of executed instructions and their registers
(`tests/aot_qemu.rs`, `tests/cpu/count.rs`).
Compiler and library decide where a loop crosses a line, so times change with every build as they do in
the chip.

A program may write the flash behind itself, `McuInfo.rewritable` bytes of it. The image is the same for
all devices and constants of it are part of the translated code, so what would change the image is a
fault. The pages that differ lie in the state of the device, beside the models (`nh_flash.h`): they stay
when the supply goes, and a snapshot has them. The model of the chip decides what erasing and
programming do and calls `nh_flash_store()`. With `nh_flash_waits()` the core stands still from the first
moment on in which it needs something from flash: at once if the store stands in flash, later if it
stands in RAM and goes on there.

### Cores by Arm

What a Cortex-M has beside its instructions is the same in every chip: priorities and
nesting of interrupts, stack frames with and without floating-point registers, the return
from a handler, SysTick, sleep, faults, the registers from `0xe0000000` on. It is in
`rt/nh_cortex.c`. A model of a chip begins its state with an `nh_cortex`, describes its core in
an `nh_cortex_chip` and passes on what concerns the core; `rt/nh_cortex.h` shows how.
Interrupts are lines with a level. The core notes them at once and takes them in
`nh_cortex_look()`, where its registers may be changed.

Every fault is told with what the firmware did, also if the firmware has a handler for it.
A bus error comes after the instruction that caused it: `BFAR` is right, the saved `pc` may be a few
instructions late. Entering a handler takes the cycles Arm names for memory without
wait states: 12 (M4), 15 (M0+), 6 from one handler into the next, 29 when floating-point
registers are stored at once; the way back takes 8, which is an estimate, and so is everything about the time
of the M33, for which Arm publishes no cycles: it counts like the M4. The memory protection
unit, trace and debugging are not modelled, and firmware that switches them on is told.

An exception that finds no memory for its frame, or no room above the limit of the stack, has not begun: it and the
fault compete, and the more important one comes first (`tests/thumb/nowhere.c`, `tests/thumb/limits.c`).

The limits of the two stacks came with Armv8-M. Whatever moves the stack pointer there says so first with an
`Op::Limit`; the model puts the limit in force into `x[16]` of `nh_cpu` and sets `NH_TRAP_STACK` while there is one.
A Cortex-M33 with the Security Extension (`secure` in its `nh_cortex_chip`) runs everything in the secure state, in
which it starts.

`src/thumb.rs` decodes Armv6-M, Armv7E-M with single precision floating point and Armv8-M Mainline with the same, and
`src/thumb/lower.rs` says what each instruction does in the operations of `src/ops.rs`. What an
encoding must not be by Arm's manual (UNPREDICTABLE) is no instruction here. An IT hands its
conditions on as the context of the next instruction. Data that looks like an IT may stand in front of
code, and a program may jump between an IT and what follows it: so no block starts behind an IT, the
interpreter keeps in `nh_cpu.within` what is left of one, and the table has an entry for each context
in which an instruction can stand. Bit 0 of a jump's target is turned round, so
that a jump into the Arm state, which these cores do not have, goes to an odd address and is a fault.
What takes more than a few operations - saturation, parallel arithmetic, floating point - is a pure
function in `rt/nh_thumb.h`. The decoder is compared with LLVM's disassembler
(`tests/thumb_decode.rs`), and all registers after each instruction with QEMU's
(`tests/thumb_steps.rs`); whole programs of random instructions, as finished images, and programs in C
have the same output as under QEMU, translated and interpreted (`tests/thumb/translated.rs`,
`tests/aot_arm.rs`).

### STM32

Those of the families G4 and G0, whose blocks are nearly the same by the headers of ST, are one package,
`registry/mcu/stm32`; the STM32F405, whose blocks have those names and other registers, is `registry/mcu/stm32f4`, made
the same way. `g431.c`, `g474.c` and `g031.c` are tables of what one chip has:
blocks of registers with address, clock enable and kind, interrupts, timers with their
abilities, inputs of the converters. Each includes `soc.c`, which knows no chip, and that the kinds of
blocks in `soc/`. A block gets reads and writes by offset only while its clock runs; outside of that
the access is a fault, as in silicon nobody would answer. A block that is in the table and has no
model says so when firmware touches it. Blocks that work in time have an alarm each; the one
wake-up of the part is the earliest of all and of the core. Timers go from event to event, never
cycle by cycle, and are compared at random with a second, slow description that does
(`tests/stm32/timer.c`). What the families do in different ways lies in
files of its own, `clock_g0.c` beside `clock_g4.c`. All test programs run for each chip that has what they
test; `BIG` names the pads of the G474.

The drivers in `fw/` reach registers through `stm32_io.h` only. The tests of `nihilo-native` put
another file of that name in front of it and so run the same drivers on this computer against the
model, with nested interrupts as the core takes them (`tests/stm32/program.h`).

`crates/nihilo-native/tests/drivers` is one suite for the drivers of every chip. Each `NAME.nhl` is a
device with a gap for the chip and scenarios that say what has to happen on its wires, and `NAME.c` its
program, which knows `hal.h` and no chip. A new chip is one entry in `CHIPS` of `drivers.rs`: its package
and how it gets its supplies. What a chip lacks its `hal_mcu.h` does not define as `HAL_HAS_..`; the
suite then leaves the case out and says so. A second test compares the headers with the cases, so that no
function is without one unnoticed. `NIHILO_DRIVERS=uart,stm32g431` runs only what is named.

### A further chip

There are the CH32V003 for the smallest things, the ESP32-C3 for radio, the STM32G031 as a cheap node, the STM32G431
and STM32G474 for motors and CAN FD, the STM32F405, which many published motor controllers have, and the RP2354A, whose
PIO speaks what no other unit does. A further one is worth its work if it brings what none of these has. It needs a
core whose instructions `src/rv32.rs` or `src/thumb.rs` decodes (the double precision of an STM32H7 is more than that),
and then, each compared with something that is not ours:

1. The part: pins, pads and alternate functions by a generator in `tools/` from the maker's own data, never typed.
2. The model from the reference manual, block by block: clocks and their limits, flash and its wait states, pins with their
   interrupts, resets first. What is not modelled is in the table of blocks all the same, so that it is refused by name.
3. Start-up code, linker script and the drivers behind `hal.h`, with a `hal_mcu.h` that says what they cannot do.
4. Its entry in `CHIPS` of `drivers.rs`. The chip is there when that suite passes with nothing left out that it has.
5. A witness: a finished image that says the same on a board which QEMU plays, if it plays one, and a program on the
   library of the maker (`tests/stm32_library.rs`). The library has found faults that our own tests had not: it does
   things in another order, and other people's firmware does as it does.

### Rust interface

```rust
/// One for each entry of `Design::firmware`, in the order of the parts.
pub fn build_firmware(p: &Project, d: &Design) -> Result<Vec<Firmware>, Diags>;
/// `d` may be a damaged copy of the design the firmware was built for: a pin
/// without a net is an open joint, a part without any a missing part, an added
/// harness resistor of 50 mΩ a solder bridge. `Part::pins` and `Net::pins` are
/// changed together. Dangling nets and unpowered parts are fine here, and only the
/// board object is new.
pub fn build_with(p: &Project, d: &Design, f: &[Firmware]) -> Result<Image, Diags>;
pub fn build(p: &Project, d: &Design) -> Result<Image, Diags>;       // both in one

pub struct Firmware {
    pub chip: PartId,                    // the controller that runs it
    pub image: Vec<u8>,                  // what is flashed, from `base` on
    pub base: u32,
    pub elf: PathBuf,
    pub sha256: String,                  // of the image
    pub flash_bytes: u32,
    pub ram_bytes: u32,                  // static data
    pub value_parts: Vec<PartId>,        // parts whose value the sources use
    pub warnings: Diags,                 // of compiler and linker
}
pub struct Image { pub exe: PathBuf, pub hash: String }

pub struct SessionOptions { pub fidelity: Fidelity, pub nodes: usize, pub chain: Option<PartId> }
pub struct RunOptions { pub waves: Vec<NetId>, pub frames_every: Option<f64> }
pub struct Snapshot { .. }               // fits every Session of the same image and number of nodes

impl Session {                           // one process running an Image
    /// Takes all part values from `d`.
    pub fn start(image: &Image, d: &Design, o: &SessionOptions) -> Result<Session, Diag>;
    pub fn now(&self) -> f64;
    pub fn run_until(&mut self, seconds: f64) -> Result<(), Diag>;

    /// Scenario time 0 is now. Sets the ambient, forgets statistics, consoles,
    /// log and waves, arms steps and expectations.
    pub fn begin(&mut self, d: &Design, sc: &Scenario, o: &RunOptions) -> Result<(), Diag>;
    /// Verdict on every expectation so far, and `report()`.
    pub fn finish(&mut self) -> Result<SimReport, Diag>;

    // `node: None` addresses all devices. `over` moves in a straight line.
    pub fn stimulus(&mut self, node: Option<usize>, part: PartId, name: &str, value: f64, over: f64) -> Result<(), Diag>;
    pub fn pulse(&mut self, node: Option<usize>, part: PartId, name: &str, value: f64, hold: f64) -> Result<(), Diag>;
    pub fn ambient(&mut self, node: Option<usize>, celsius: f64, over: f64) -> Result<(), Diag>;
    pub fn param(&mut self, node: Option<usize>, part: PartId, element: &str, param: &str, value: f64) -> Result<(), Diag>;
    pub fn send(&mut self, node: Option<usize>, part: PartId, bytes: &[u8]) -> Result<(), Diag>;
    /// Touches a net with something from outside: a probe, a short, a spark.
    /// Not the ground net: against itself it cannot be touched.
    pub fn inject(&mut self, node: Option<usize>, net: NetId, what: Injection) -> Result<(), Diag>;
    pub fn volts(&mut self, node: usize, net: NetId) -> Result<f64, Diag>;
    /// Keeps the core from starting, as on a chip nobody has programmed yet. When
    /// released it starts like after power-up.
    pub fn hold_core(&mut self, node: Option<usize>, hold: bool) -> Result<(), Diag>;
    /// A part is off, or a controller hangs or stands still; `Broken::Sound` mends it.
    pub fn break_part(&mut self, node: Option<usize>, part: PartId, how: Broken) -> Result<(), Diag>;
    /// The memory of a controller's firmware at an address of its RAM, as a debugger sees it.
    pub fn peek(&mut self, node: usize, chip: PartId, address: u32, bytes: usize) -> Result<Vec<u8>, Diag>;
    pub fn poke(&mut self, node: Option<usize>, chip: PartId, address: u32, bytes: &[u8]) -> Result<(), Diag>;
    /// The temperature that a model has told last with `nh_tell()`.
    pub fn told(&mut self, node: usize, part: PartId) -> Result<Option<f64>, Diag>;

    /// Everything, including what `report` and `finish` return, parameters,
    /// stimuli, injections, steps to come and open windows.
    pub fn snapshot(&mut self) -> Result<Snapshot, Diag>;
    pub fn restore(&mut self, s: &Snapshot) -> Result<(), Diag>;
    /// Statistics since the start or the last `reset_stats`.
    pub fn report(&mut self) -> Result<Vec<NodeReport>, Diag>;
    pub fn reset_stats(&mut self) -> Result<(), Diag>;
}

pub enum Injection {
    None,
    Source { volts: f64, ohms: f64 },
    Sine { offset: f64, amplitude: f64, hertz: f64, ohms: f64 },
    /// A charged capacitor behind a resistor: the usual ESD models.
    Discharge { volts: f64, farads: f64, ohms: f64 },
}

/// `begin`, `run_until` its end, `finish`.
pub fn run_scenario(s: &mut Session, d: &Design, sc: &Scenario, o: &RunOptions) -> Result<SimReport, Diag>;
```

A stimulus has a base value and at most one pulse on top. `set` changes the base, at
once or in a straight line. `pulse` and `press` hide it until they end; a later one
replaces an earlier one. A `temperature` that nothing has set follows the ambient,
also after a pulse. While a value moves, parameters of elements bound to it move with
it in every step of the solver, and `nh_stimulus()` returns the value at `nh_now()`.

Expectations are evaluated inside the runtime, on every solver step, not by sampling
from Rust.

In a scenario of several nodes a byte that node k's terminal receives at time t is
sent by node k+1's terminal from `t + NH_LINK_DELAY` on; until then it is kept in the
block of node k+1. Nodes advance in turns a little shorter than that, each beginning
with the first thing that any of them has to do. What the last one says goes nowhere.

What comes from outside at one moment has an order: first pulses end and moving values
arrive, by the number of the stimulus, then come steps in the order of the source, then
letters from the neighbour.

## The physical back end

```rust
// nihilo-fab
pub struct LayoutOptions { pub seed: u64, pub effort: u32 }              // more effort: more attempts
/// Places, routes, pours, letters. Of several attempts it keeps the one with the fewest
/// connections missing, then the fewest findings of `drc`. Fails only when the parts do
/// not fit; connections it cannot make are listed in `unrouted`.
pub fn layout(d: &Design, o: &LayoutOptions) -> Result<Layout, Diags>;
/// The part of it that begins when the parts have their places.
pub fn route(d: &Design, placements: Vec<Placement>, seed: u64) -> Layout;
/// Everything docs/FAB.md demands, measured on the finished geometry.
pub fn drc(d: &Design, l: &Layout) -> Diags;
/// Board files, their archive, and the lists for assembly and purchase, by path
/// below `electronics/`.
pub fn factory_files(d: &Design, l: &Layout) -> Vec<(String, Vec<u8>)>;
pub fn factory_files_with(d: &Design, l: &Layout, beside: &Beside) -> Vec<(String, Vec<u8>)>;
/// `<name>.kicad_pcb` and, with our rules, `<name>.kicad_pro`; `<name>.kicad_dru` where the
/// voltage of a net asks for distances of its own.
pub fn kicad_project(d: &Design, l: &Layout) -> Vec<(String, Vec<u8>)>;
/// `Bodies`: the volume of the enclosure of one device, and its solids.
pub fn cost(d: &Design, l: &Layout, bodies: &Bodies, devices: u32) -> CostReport;
/// Several kinds of board in one machine: an order for each, and one table of all parts.
pub struct Job<'a> { pub name: &'a str, pub d: &'a Design, pub l: &'a Layout, pub bodies: Bodies, pub each: u32 }
pub fn machine_cost(jobs: &[Job], machines: u32) -> MachineCost;
/// `order.md`. `purchase.csv` among the factory files is for `limits.quantity` devices.
pub fn order_sheet(d: &Design, l: &Layout, devices: u32) -> String;
pub struct Beside { pub screw_mm: Option<f64>, pub jig: bool }           // what else is in the package
pub fn order_sheet_with(d: &Design, l: &Layout, devices: u32, beside: &Beside) -> String;
/// What the files of a device are called, whatever is in its name.
pub fn file_name(d: &Design) -> String;

// nihilo-mech
pub struct Enclosure { pub base: Solid, pub lid: Solid, pub plungers: Vec<Solid>, pub screws: Screws }
pub struct Screws { pub count: u32, pub thread_mm: f64, pub length_mm: f64 }
/// Solids are called `base`, `lid`, `button-<refdes>` (`-2` for its second button),
/// `jig-foot`, `jig-bed`, `jig-clamp`, `jig-key-1`, `jig-key-2`, and lie as they are mounted.
/// The screws of a board have one thread.
pub fn enclosure(d: &Design, l: &Layout) -> Result<Option<Enclosure>, Diags>;
pub fn jig(d: &Design, l: &Layout, plan: &TestPlan) -> Result<Vec<Solid>, Diags>;
/// Why no contact of the jig gets to a place on the board, and what would help.
pub fn obstacle(d: &Design, l: &Layout, p: &Probe) -> Option<(String, String)>;

// nihilo-solid
/// Makes the features one after the other; an error (M003) names the one that cannot be made.
pub fn build(spec: &nihilo_ir::solid::SolidSpec) -> Result<Solid, Diag>;
impl Solid {
    pub fn volume(&self) -> f64;                       // mm3
    pub fn mass(&self, density: f64) -> Mass;          // g/cm3; kg, mm, kg m2 about the centre
    pub fn step(&self) -> Result<String, Diag>;        // AP214, mm
    pub fn mesh(&self, error_mm: f64) -> Result<Mesh, Diag>;
}
/// What each load of the source does, and M007 where it is too much.
pub fn strength(spec: &SolidSpec, solid: &Solid) -> Result<(Vec<Holds>, Diags), Diag>;
/// The steps of each assembly in words, its mass and lists, and M009 to M011 where it does not go together.
pub fn assemble(specs: &[AssemblySpec], solids: &[(&SolidSpec, &Solid)], ready: Vec<Assembled>) -> (Vec<Assembled>, Diags);
/// The device or a piece of it as something that `assemble` can put: `ready`.
pub fn device(name: &str, bodies: Vec<Piece>) -> Assembled;

// nihilo-physics
/// The heat of every part in the scenario that heats it most.
pub fn watts(d: &Design, runs: &[SimReport]) -> Vec<f64>;
/// Steady state; `watts` per part.
pub fn heat(d: &Design, l: &Layout, watts: &[f64], ambient_c: f64) -> ThermalReport;
/// The same with the heat that currents make in copper, from `copper_heat`.
/// `Heats { watts, growing, copper }`; the watts of the report are those at the temperature found.
pub fn heat_with(d: &Design, l: &Layout, heats: &Heats, ambient_c: f64) -> ThermalReport;
/// What of the parts' heat grows as they get warm.
pub fn growing(d: &Design, runs: &[SimReport], lasting: bool) -> Vec<Growing>;
pub fn copper_heat(d: &Design, l: &Layout, runs: &[SimReport], lasting: bool) -> Vec<CopperHeat>;
/// Every supply net and ground, each in the scenario in which its copper loses most.
pub fn rails(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<RailDrop>;
/// What copper adds to the voltage of every resistor through which a current is measured.
pub fn shunts(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<ShuntReport>;
/// The loop of every power stage in which current stops at once, and the volts that this makes.
pub fn hot_loops(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<HotLoop>;
/// Nets with more than 30 V between them that come close to each other.
pub fn spacings(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<Spacing>;
/// What each contact of a connector carries.
pub fn contacts(d: &Design, runs: &[SimReport]) -> Vec<ContactLoad>;
/// Before there is a layout: how wide the copper of a net has to be for what flows in the runs.
pub fn demands(d: &Design, runs: &[SimReport]) -> Vec<Demand>;
/// Heat of switching transistors, coils and cables by formulas: `Leg`, `Fet`, `copper_watts`.
pub mod losses;
/// Winding and housing of a motor, at rest and after seconds: `Motor`, `Load`, `Warm`.
pub mod motor;
/// Copper under a current that does not last: `Strip`.
pub mod pulse;
pub fn edges(d: &Design, runs: &[SimReport]) -> Vec<EdgeReport>;
pub fn emissions(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<EmissionReport>;
/// Errors where a limit is broken, warnings where it is close.
pub fn findings(d: &Design, r: &PhysicsReport) -> Diags;
```

Board coordinates: millimetres, lower-left corner of the outline at (0, 0), y up, seen
from the component side. Heights are counted from the component side. `Placement` is the
only place that maps footprints to the board, for our geometry (`apply`) as for the
assembler (`cpl`). KiCad turns a part on the solder side the other way round: its angle
is `rot_deg` on F.Cu and `rot_deg + 180` on B.Cu.

`nihilo_geom::place` says where a part may stand and how far a layout is from what the
source wishes. The placer minimises that, `drc` and `check` report it. Beside the wishes and
the length of all tracks it knows the loops of power stages, `layout/place/rings.rs`: from a
supply through two switches in series, one of them a transistor, a shunt, ground and a
capacitor. Which these are follows from the models of the parts. Each loop gets a capacitor
of its own if there are enough that the source puts nowhere else.
`manners.rs` keeps the transistors of such a loop 5 mm away from what is connected to an analog
net, and regulators and transistors 10 mm away from a part with a stimulus `temperature`, where
there is room; analog nets count more than others, those of a shunt still more
and those of a crystal most, so that it gets the place at its pins. These distances are
taste, no rule: nothing reports when they are not kept. Around a chip with a pitch of 0.5 mm or
less and a pad for the heat below it, room for a row of vias stays free, because its tracks leave
it only outwards. Short wires draw chips of both sides to the same place, where no room is left
for vias. So once connections are missing, `layout` searches again with a price on places
where many pins of both sides are (`crowd.rs`), and with such chips standing on their corner.
It does not do so at once, because that makes tracks longer and more vias where a board has room.
Large ceramic capacitors keep away from edge and screws (F028).
What takes sparks is drawn to the plugs that it is connected to (F032): `nihilo_geom::place::struck`
says which parts these are, for the placer and for the rule. The ways of
nets whose `amps` need an area cost more by the millimetre, and so does what the pads of others
take from their width. Whether the copper is wide enough shows only once it is there: `layout`
sends the stated current from every contact of such a net to every other but capacitors and asks the
rule of P003 (`layout/warm.rs`). While a place gets too warm it routes the same arrangement again
with that in mind (`layout/cool.rs`), and then tries twelve others at most.
Where the source states less, the runs count: `nihilo_physics::demands` finds what flows
in them, `Shown` turns it into `amps` of the net and the most that each part gives or takes, and
the rules, KiCad and the report judge the design with these currents, as the router did. The device
itself stays what the source says, so that attacks and test plans need not run again (F031 tells
the difference). The amperes are rounded up to two digits: a run that differs a little gives the
same board. `fab --draft` runs nothing; it takes the currents that `fab` has found for the same
source, and says so if there are none.

If the best attempt leaves a few connections open, `layout` searches again with two, three and
four and a half times the room between parts until none is open. Such a board takes several times
as long. Where more than one of fifteen pads is without its connection it does not try.

A side of the board and a layer of copper are two things. `Face`, top or bottom, is where a part
stands, a letter is printed, the mask opens; `Copper(n)` is a layer of copper, 0 on the component
side and counted downwards. Only the board knows which one is the last: `BoardSpec::coppers()` goes
through all, `copper(face)` is the one on a side, `face(copper)` the side or none for a layer inside.
`Placement::pad_faces` says from where a pad can be reached, `has_copper` in which layers it has some.
Reports name a layer with `CopperName`: `top`, `in1`, `in2`, `bottom`. What a board of more than two
layers is pressed from is a `Stackup` of `nihilo_ir::stackup`; `BoardSpec::{copper_um_of, dielectrics,
copper_depth_mm}` answer for every board how thick a layer is, what insulates it and how deep it lies.

An outline that is no rectangle is a rectangle of which something is missing:
`nihilo_geom::edge::missing` splits that into convex pieces, and everything that keeps away from
the edge treats them like cut-outs (`place::gone` has both, `copper::holes` lists them as
`Origin::Beyond`). `place::outline` stays the rectangle around the board. Only who draws the edge
asks `edge::ring` for it.

`nihilo_geom::copper` says what a finished layout is in copper and in holes,
`nihilo_geom::surface` what lies on top: openings in the mask, paste, ink,
`nihilo_geom::plunger` how much room a plunger over a button needs in the case.

The router searches a grid of nodes over all layers. `layout/route/lines.rs` says where its lines
lie: about 0.1 mm apart, moved so that one leads out of every pin of a fine pitch, closer
together where chips do not agree. `Role` in `layout/route/scene.rs` says what
a layer of the board is for, `Prices` in `search.rs` what a step on it and a via cost; a layer for
ground is shut for tracks. Tracks of different nets may first run over each other for a price
that grows, until none does. After ten rounds of that `layout/route/mend.rs` helps those that still
have no way one by one: each takes the way that it wants, the others make room, and all is taken
back if more is missing then. What still lacks a few connections is laid again: more patiently, and in the way where all
fight for long and nobody is helped (`QUICK` and `PATIENT` in
`layout/route.rs`); the best is kept. Of several arrangements only the best gets the patient ways. Nets of more than 30 V have a grid of their own over the same
nodes, in which everybody is farther away (`layout/route/apart.rs`). `layout/route/rooms.rs` sets places aside for nets that carry
much; others pay to pass. `layout/route/taps.rs` makes nets of
their own of pins that measure, and gives their copper back in the end. `layout/pour.rs` then
computes the areas from exact shapes, not from the grid. `layout/route/missing.rs` reads from the
finished copper what is connected, and `layout/route/blame.rs` asks the grid what is in the way of
what is not.

Before all others `layout/pairs.rs` lays the pairs of the source, and the router finds their tracks
as copper that is there. `search` looks for one line in the middle, on a grid of 0.1 mm that begins
where the two come together in front of their pads; it knows on which side of it each net lies, so it
arrives in the right order. `draw` makes two tracks of it and lets the shorter one take detours.
What finds no way is left to the router, and the check says what is wrong with it.

`drc` measures the finished geometry exactly and shares no code with the router beyond
the geometry primitives; KiCad's checker confirms it in tests. Nets are extracted again
from the copper, so a layout that connects the wrong things cannot pass.

What somebody who takes over the layout should know:

- The search has three knobs that matter: how many rounds nets fight (`ROUNDS`), how dear a fought
  place gets (`DEAREST`), how quickly they learn (`QUICK` and `PATIENT` in `route.rs`). Every value is the best on some board. Change one only
  with several hard boards and two seeds each; a change that looks good on one is mostly luck.
- What lacks a few connections in all four ways is placed again with more room (`ROOMIER` in
  `layout.rs`). `blame.rs` says what stands in the way of a connection.
- Effort is counted in steps of the search, never in seconds: the same board has to come out on a slow machine.
- Whatever is laid outside of the search (pairs, taps, seams, areas) must enter the grid as copper
  before it, or pass `drc`'s distances exactly after it. The audit of `tests/route/audit.rs` is stricter than
  the factory: it also knows sharp angles and tracks that end nowhere.
- There is no push-and-shove: a track moves only by being searched anew.
- `tests/route.rs` has made up boards of small chips, `tests/dense.rs` chips with a fine pitch. Both compare
  with KiCad's rules where KiCad is installed.

[FAB.md](FAB.md) has the rules, the file formats, the shape of the enclosure and the
prices.

### Parts that carry load

`nihilo_ir::solid::SolidSpec` is a list of features with names: a form added or cut away at one
or more places, edges rounded or bevelled. An edge is meant by the two sides that meet there,
`("wall.right", "foot.top")`, never by a number, and a face keeps the name of the feature that
made it through all that follows. `nihilo-solid` makes an exact solid of it.

The geometry kernel is `arris` 0.15.0 (Rust without `unsafe`, MIT or Apache-2.0), decided on 24
December 2026 after a trial against the alternative of teaching the stacked slabs of `nihilo-mech`
cuts from a second side. A bracket, a link with bearing seats from both sides and a motor flange
agree with closed formulas to 1e-9 in volume; OpenCASCADE reads each STEP file as one valid solid
and finds the same volume, area, box, centre and inertia; two runs give the same bytes; of three
hundred random brackets none came out wrong or was refused. The kernel is young and its interface
changes with every release: its version is fixed, only `kernel.rs` names it, and every solid
passes its complete checker before anybody sees it. Of the crates that it brings along, the
libraries for matrices contain `unsafe`, as `serde_json` does.

`nihilo_lang/src/solid.rs` reads `solid` from the source. It finds the flat side that a hole starts
in, and puts the `mount` of a part there; the rest is names and numbers.
`nihilo_solid::judge` holds the finished surface against the rules of makers, with rays from many points of it.
A `flange` becomes a bend and a flat box (`nihilo_ir::sheet`), so everything else sees ordinary features; the list of flanges
stays beside them, and `judge` unfolds the sheet with it.
`nihilo_solid::strength` puts the loads on it. No mesh is made: cells with 20 nodes stand on a regular grid, and
only what lies in the solid counts, summed up along rays (the finite cell method). A box around the worst places
is solved again in finer cells, twice, with the movements of the coarser grid at its sides; what the last step
changes tells whether the stress has settled.
`nihilo_solid::assemble` goes through the steps of an `assembly` with rays along the way that a part comes: what they see of the part must not be
in or below what they see of the rest. A hit counts only if its neighbours 0.03 mm to each side hit as well, or every shaft would
jam in its bore. A screw is asked on circles around its axis: its core must be free, its flanks must bite, its head and key need air.
`nihilo_ir::gear` holds the law of cycloidal gears: one set of numbers gives the outline of the
disc, as arcs within 0.001 mm of the true curve, and the cuts in all that touches it.

Enclosures and jigs stay with the slabs of `nihilo-mech`, which are faster and serve them well.

### The bench of whole boards

What a change of the placer or the router is worth shows only on whole boards.
`crates/nihilo-fab/tests/bench.rs` lays out eleven of our own with 48 parts and more, and those
of [PCBench](https://github.com/PCBench/PCBench) that `bench/chosen.txt` names. The boards of
PCBench belong to many people and none of them is in this repository.

    PCBENCH=.. FREEROUTING=".." BENCH=out cargo test --release -p nihilo-fab --test bench -- bench --ignored --nocapture

- `PCBENCH` is a copy of that collection: the directory with `PCBs/` in it. Without it only our
  own boards are laid out.
- `FREEROUTING` is the command that starts the command line of
  [Freerouting](https://github.com/freerouting/freerouting), a router under the GPL that is no
  part of the product. It is started without a window, in its offline mode. Its answers are kept in
  `BENCH` until the placement changes. Without it those rows are missing.
- `BENCH` is where boards and `bench.md` go. `ONLY=chips,starfish` takes boards by parts of their
  names, `SKIP=given,ours,freerouting` leaves out ways, `SEED` and `EFFORT` are those of `layout`,
  `LIMIT` is how many seconds Freerouting gets for a board (600).

A row of the table is one way to a finished board. "given" starts from the placement of the
designer, "ours" from that of our placer; after the comma stands who routes it. "ours" alone is
`layout`, which places and routes in turns. The row "designer" has the length and the vias of the
tracks that were on the board.

All are judged by KiCad: "open" are connections that are missing, "faults" its other findings,
less as many as it has on the same placement without tracks. Ink, courtyards and libraries do
not count. Vias that only lead into the ground are not counted. If our own `drc` counts
differently on a result of ours, a note below the row says so. "s" are seconds of the clock:
our boards are made one after the other with all threads, Freerouting routes four at a time.
Compare times only of runs on a machine that did nothing else.

From a board of others come outline, pads, nets and places. What a net is for is guessed from
its name, and no part has a rating or a model. Connectors, switches, holes and what
reaches over the edge stay where the designer put them; a capacitor that stood at a pin has the
wish to be there. Rules for width and distance are ours, not the designer's.

### From stages to a package

`fab` runs the stages in the order of their price: laws, firmware, all scenarios in
`Exact` or `Fine`, layout, rules, enclosure, physics, cost. All of these report together, so that one
run shows everything there is to repair. Only when none has an error do the long ones
follow: the attacks, and if they change nothing in the circuit, test plan, jig and what the
test is worth. Whatever the stages found out is on the page `build/view.html`, with or
without a package.

Layouts, runs of scenarios, attacks, the test of finished boards with what it finds and the
verdicts of `evolve` can be repeated to the last digit, so `build/cache` keeps each under
the hash of all it follows from, this very program included (`nihilo_lab::kept`). A change
of the board plays no scenario again, a change of one scenario only that one, and neither
firmware nor scenarios route anything again. What was found of a stop of a machine (J020, J021, J024) is kept as well, under
what it reads of it (`read_by_a_proof`): parts, nets, cables and the stop itself. Each scenario, each attack and each
good or faulty board on which the test is tried is kept as soon as it is over
(`Watch::each_kept`), so that whoever was interrupted, or killed, goes on there; the last line
of `fab` says how much was taken over. The places in the source at which findings point are
not kept but found again. All results together have room for 1 GB, or for `NIHILO_CACHE_MB`
megabytes; what has not been used for longest goes first, and never what the running command
has used. What clang made is beside them and not counted. Whatever is kept there carries a hash of its own:
what a full disk, a crash or a hand has changed is made again.

### The proof of a stop

`crates/nihilo-check/src/stop.rs` answers `stop` (J020, J021, J022, J024); what the answers mean stands in docs/DIAGNOSTICS.md, what they
leave out in docs/LIMITS.md. Everything is a bound upwards: a way that nobody proves shut is open. For whoever changes it:

- **Order.** `stops` first builds each circuit with all ways, small ones included (`Circuit::new`, `small`). Dead there: once more with every
  supply gone that is only taken as there (`strict`), then J022 if nothing was alive before the press, else J021, for which `rests_on` breaks
  each part, wire and gap between pads (`faults`). That last step takes nearly all of the time. Alive: again with ordinary ways alone, and then
  J020, unless `stop/witness.rs` solves the circuit and finds the net where it should be; everything else is J024.
- **Within `Circuit::new`** the order counts: parts, then `stand` (what a supply holds), `regulated` (converters whose net names its volts),
  `boost` (coils that are switched), `feed_surely` and `feed_through_chips` (which chips have a supply for sure), `pump` (capacitors), `slow`.
  A chip pulls low only if its supply is in `sure`, so a doubt about a supply shows up as a net far away that is alive.
- **Two directions of error.** Whatever goes into `sure`, `firm` or `kept_apart` can make a false J021, and that is the dangerous one. An
  additional way or a higher voltage only makes a false J020 or J024.
- **Constants** stand at the head of the file, each with its reason. Those called an estimate or our own choice come from no document, above all
  `SURELY_OFF`, `SURELY_ON`, `SCATTERS`, `CHIP_AMPS`, `CONVERTS`, `LINE_BURNS`, `BURNS` and `SAGS`. `ANY_VOLTS` is no voltage but "nobody knows".
- **What only a datasheet knows** is a word in the package (`keeps-apart`, `low-while-low`, ..; docs/LANGUAGE.md), never the name of a part here.
- **A new rule** begins with a case in `tests/stop.rs` that is wrong before, and beside it a circuit that differs in one part and has to be
  answered the other way. A machine that fooled the search goes into `tests/stop-cases` as well: `mad` of `nihilo-lab` runs firmware gone mad on it.
- **Tests, in this order:** `cargo test -p nihilo-check --test stop` (a minute); `plan/stop/tools/judge.sh PROGRAM REGISTRY minutes=6`, both paths absolute, with a
  release build, 84 machines by hand and then random ones, whose false proofs have to be 0; `check` in `examples/arm6` (ten minutes, J021); then
  `cargo test -p nihilo-lab --test mad` (half an hour). plan/stop/left.md lists the right machines that are still refused.

The package is written beside the old one and then takes its place, completely or not at
all: not while any stage reports an error, a scenario fails or an attack does more than it
may. Files that somebody added to the old one, such as the results of tested boards, move
on. `manifest.json` has the hash of every file in it and of every source file it was made
from. `deploy` checks both, and that nothing was added, so nobody orders what was not
verified, and stops there: money is spent by people.

## Everything that needs many runs

`nihilo-lab` starts as many sessions side by side as there are processors, branches them
from snapshots, and puts the results in order before anyone sees them.

```rust
/// Whom to tell what is going on, and whether anybody still waits.
pub struct Watch<'a> { pub progress: &'a mut dyn FnMut(&str), pub cancel: &'a AtomicBool }

/// One result for every scenario, so that one that breaks down does not hide the others.
pub fn play(i: &Image, d: &Design, scenarios: &[&Scenario], f: Fidelity, o: &RunOptions, w: &mut Watch) -> Result<Vec<Result<SimReport, Diag>>, Diags>;
pub fn evolve(p: &Project, d: &Design, o: &EvolveOptions, w: &mut Watch) -> Result<EvolveReport, Diags>;
/// `evolve`, with an account of what was left out.
pub fn explore(p: &Project, d: &Design, o: &EvolveOptions, w: &mut Watch) -> Result<Evolution, Diags>;
pub fn redteam(p: &Project, d: &Design, o: &RedteamOptions, w: &mut Watch) -> Result<RedteamReport, Diags>;
pub fn replay(p: &Project, d: &Design, record: &str, o: &ReplayOptions, w: &mut Watch) -> Result<ReplayReport, Diags>;
pub fn assault(s: &Stand, o: &RedteamOptions, w: &mut Watch) -> Result<RedteamReport, Diags>;   // on a machine
pub fn test_plan(p: &Project, d: &Design, l: &Layout, f: &[Firmware], w: &mut Watch) -> Result<TestPlan, Diags>;
pub fn coverage(p: &Project, d: &Design, l: &Layout, plan: &TestPlan, f: &[Firmware], w: &mut Watch) -> Result<Coverage, Diags>;
```

What a run says about the device is decided in one place for all of them,
`nihilo_native::judge`: `findings` turns reports into diagnostics (promises, faults,
ratings, budgets), `overloads` lists what no datasheet allows.

**evolve** changes only what the source allows it to, to values that are on stock. A
variant is what the front end makes of the source with other values in it, so inference,
bus speeds and laws react as they will for the user, who can write down just what was
simulated. Each step is for those the one before has left:

1. Laws (`nihilo_check`) and whatever is known without simulation: cost, lines of the
   parts list.
2. All scenarios with `Fast`, the shortest first, cut short at fixed moments of simulated
   time once something is wrong that no later moment makes good. Whoever is among the
   best so far is run once more, with the parts that vary at the ends of their tolerance
   where most is to be feared. The runs so far tell which these are. The other parts are not
   the same in every device either. One variant is run with every value of every part at both
   edges that the production test allows a good board (`plan/spread.rs`); this tells for each
   limit and numeric promise which pieces together bring it closest, and whoever comes near
   is run with those. The search then leaves that much room.
3. The best at all ends of the tolerance that count: each number at its lowest and
   highest, each part at both ends; with one or two parts every combination.
4. The best with `Exact` and all expectations. This is what is reported.

Who fails leaves its place to the next, and the search goes on if there is budget. The
budget counts variants, not how often the best of them are run again.

Heat and current count by the worst second, as in every other run. What comes within 1 % of
a limit or a numeric promise at the ends is judged by `Exact`.

A limit has to hold in the worst scenario and node, a goal counts as the mean over
simulated time. One variant beats another if it is better in a goal and worse in none,
and only differences count that are larger than what the parts that vary did to both at their
ends. The front holds
one of each group that real parts cannot tell apart, the one with the fewest changes.

A space no larger than the budget is simulated completely, except for variants that a
cheaper one already beats when only laws rank them. Of a larger one the next batch is
chosen, after a first one that has both ends of each variable, by Gaussian processes over the logarithms of the values, one for each goal, limit
and numeric promise, by the volume a variant is expected to add to the front. The search
ends early when none is expected to add any, or when all that got so far break the same
rating by the same number; `Evolution`, from `explore`, says what nobody looked at.

A variant gets an image of its own if its firmware would read something else in
`board.h`: a part in `Firmware::value_parts`, the speed of a bus. All others run on the
first one, with their own values from `Session::start`. Runs at the ends of a tolerance
always keep the image, because that is what will be flashed. Verdicts without findings
are kept.

**faults** puts each fault of `list.rs` into a running device. Values are set by `Session::param`, pins open
and touch by switches of which `image.rs` puts up to 16 into one image, so that 25 circuits need one. Each image plays every story once sound:
that gives the snapshots from which the faults begin and what they are compared with. `watch.rs` judges the promises step by
step, `told.rs` whether anybody could notice, `moments.rs` chooses when. The rounds: one moment, the
other moments, the next start with second faults and accidents, what is excluded.

**redteam** makes first what is cheap and often deadly (`Attack::first`: a spark into each contact, a
wire that slips to the contact beside, a supply the wrong way round) and `fab` makes these even for a board
with errors of its own. A second blow (`twice.rs`) falls while the device deals with the first, and no
scenario plays meanwhile, for it might take the device out of the state in which the blow has to find it.
`clock wrap` (`wrap.rs`) is another device: its firmware is compiled with a `HAL_BEGINS_MS` that lets `hal_millis()` begin anew in the middle of the
scenario. A third one, whose clock begins far from both ends, says which promises hang on a clock that begins at 0: those do not count. Where no firmware has
`hal_millis()` in it the hashes are the same, and there is no such attack; where one has it and never asks, the attack shows nothing. Every hal.c adds `HAL_BEGINS_MS`, 0 unless somebody says otherwise.
It derives its attacks from the device: every connector is touched, reversed and
hit by sparks, every supply sags, every bus is disturbed, power fails at every moment of
the start. An undisturbed run tells which moments hurt: the bits of a transfer, the voltages
at which parts wake up, how long a supply takes to fall to each of them, and when to cut it so
that the processor stops while a sensor holds the data line. A neighbour on a serial line goes
on feeding a device that has lost its supply, through the input. So levels that are not reached
because of that are tried with all cables out, and so is a plug that bounces. The simulated
design has a switch behind the pin of every supply of the harness, and in the wires at each of two
contacts that are exchanged, so that a plug is pulled without touching the source behind it. A wire
belongs to a contact: a load on the net of a supply stays with the device when the supply is
pulled, and `Design::plugs` tells what is plugged into which connector. Two more things are in a
second design that only the attacks get which need them: the wires that change places, and 1 uH in
each supply cable for the moment at which it is plugged in under voltage. The voltage of a laboratory supply is turned; a power brick, a
charger or a battery makes its own, so its plug is pulled and a source of 50 mohm put on the net instead, and before the plug goes
back that source has the voltage that was there before. What that is shows when the device has come to work. In a USB socket no
contact meets more volts than the plug brings. Where a source of the harness stands on another net
than ground, as a cell behind its protection, that contact is only touched with ground: any voltage
there is a short of the source. Contacts on ground are not struck and are listed
as not tested. What could not be simulated is `Unknown`.

**replay** holds a record of a real device against the simulated one. Both run the same firmware with the same black box, so
the two records are made by the same lines of C: what is noted, when, and what is left out as too small. Inputs
and commands of the record become stimuli. The firmware notices them a little after they happen, and how
much later depends on where its loop is; so the script is played up to six times, each input moved by what the last
run was late. Contacts do not bounce by themselves, as every bounce that was seen is in the record.
Measured values are equal if they are within two steps of what the other had within the slack around that moment,
states if the other had the same one, events if they come in order; of a count, which goes on over a reset, only
how far it has gone since the record began. Then:

1. Another piece of the same design? Each value with a tolerance, and each supply, is moved alone and the record of
   that kept. Least squares within the tolerances give the one set of deviations that comes closest
   for the whole record, and a device with it is simulated. If it agrees, that is all (H026). The corners of the
   tolerances would not do: between them lies much that no single piece does.
2. One number that is wrong? Every candidate is tried at values far from its own, over the record up to two seconds
   after the parting, and judged by what the least squares of step 1 leave of the difference. The best eight are narrowed down
   in five rounds. Named are those that leave at most twice as much as the best, and none that leaves 30 % of the
   difference. If some agree until the end of the record, only those are named.
3. A joint or a bridge? Only if no number explains all: each joint is a resistor in a circuit of its own, all bridges are
   resistors in one circuit, and the search is that of step 2. A device that takes four times the work of the sound one is
   given up, and the report has the number of those.

*Whether the device works* is judged by its own scenarios, begun again on the living device.
Before any attack one of them is tried on an undisturbed one, at four moments that have nothing
to do with its main loop, twice in a row and after the other scenarios; what holds every time is
what the device owes, and a promise that is broken already right after power-up is reported
(R012). Where no scenario holds twice, what people do in one is done once more behind it, at the
same pace: a button that switches on may switch off as well. Of a text that comes with other numbers each time, because the device counts, only the
words are owed. The one that says most, and of those the shortest, follows every attack, the
others only a few of each kind. A scenario begins with the stimuli as it sets them itself, or as
nobody has touched them, and leaves no trace for the next one. Its steps on the supply are left
out, since they would help a device that is stuck. A number in a text may be 5 % off, as from
another piece of the same sensor.

An attack of less than 20 ms comes before the scenario, a longer one while it runs. One that
turns a knob of a part takes the scenario's steps on that part away, and nothing is owed that
hangs on them. Of a sensor, the lowest and the highest value that any scenario gives to each of
its knobs are held as well, one at a time, and what breaks then is not owed either, but for the
voltage of a supply: a display that comes on with the light is no failure in the brightest one.
While a sensor is being moved a device may say other things than usual: whether they are right
only its designer knows, so that is a note (R014), but silence is not excused. The same holds for
what the harness tells the device, such as a level switch or a start button on a cable, and for
switches that are no buttons; nothing at all is owed while a load of the harness is told to take
another current. How long the device needs afterwards does not matter there, up to the 10 s below.

A scenario in which a heater never comes on says nothing about the heater. So all scenarios run once
undisturbed, in fifty pieces, and a part that takes 0.25 W or more in one and less than a quarter of that ever in the usual one is
a load that no attack would meet at work (`redteam/loads.rs`). The scenario that shows it joins the others, and
the attacks that speak for their kind are made again in it at the moment at which the load takes the most. The limit of 0.25 W
is a choice: the rating of a small resistor. What feeds the device is no load, and scenarios with
several devices in a row are left out.

That takes as long as all scenarios together, and a spark does not ask what the others are like. So the attacks of `first` that only
the usual scenario judges are made before it, whether they were asked for alone or among all, and one that is asked for by its name
waits for the other scenarios only if they have a say in it.

For the same reason what the world tells a device is turned to both ends of its range in the usual scenario before any attack
(`redteam/unseen.rs`). Where every promise finds the same as without, to 1 %, the first other scenario in which one does not judges the
attacks on that stimulus, those that turn it themselves being asked first; `judged_by` of the attack names it. If there is none, R022 does. The search is bounded
by simulated seconds, not by those of the clock, so that it finds the same on every machine; what it found about a stimulus is
kept with the attacks. An attack on what no promise sees
ends as `Unknown`, which is tolerated and is not green.

What a piece of the world differs in (`differs`) is no event but another device (`redteam/whole.rs`). Scenarios are played with it as
`nihilo sim` plays them, without a snapshot of a device at work and without leaving any step out,
on the device without the plugs that other attacks pull, and what a part is told stands in the first lines of the scenario: whoever writes them there finds the same to the last bit, beside the same run of the usual device: what that one keeps the other
has to keep, and what overloads only the other is damage. Scenarios up to a minute are tried with each piece at either end and with all of them at one end; if a piece makes no
difference in any, longer ones are tried until one does. A piece that a shorter scenario shows is not tried again in a
longer one that shows something already: the answer is the same. The attacks are judged in each that finds a difference (`Attack::also`). Two corners of the
tolerances and two random devices are played through all that are not long, whether anything `differs` or not, the shorter ones first and at most until that takes as
many simulated seconds as the other attacks (`whole::played`): simulated and not measured, so that every machine finds the same. The same run is made once.

A scenario is a witness of what the world does only if a device at work keeps in it what it keeps from power-up on; the others are named (R027).

What goes on while a bus
is held is looked at once per bus and not attack by attack (`blind.rs`, R024).

A scenario is played without what it does to the supply, for that would help a device that is stuck. A device with a cell and
a charger then would stand at its charger in every scenario. So a feed that a scenario plugs in or takes away stays as the scenario
has it if another feed is left alone and no supply of a processor falls below half of its voltage meanwhile; without a
processor the same is asked of every supply that does not come from outside (`redteam/chargers.rs`). What happens to
such a feed itself is judged by the first scenario in which it is plugged in all the time.

Most attacks begin within a second of the start, and some firmware only looks for what it has lost for so
long. Where the longest scenario is three times as long as the usual one or more, the attacks on lines and buses that speak for
their kind come once more after that time (`.., 35s later`). The report has the time of the first blow of each attack.

A promise about the supply cannot judge a device that gets another supply. The usual scenario runs
with each supply at both ends of its range: what it promises of the net of the supply, or of a signal
that rises by more than 80 % of what the supply rises by, is not owed in the attacks that change it,
and of a text whose number changes only the words are. Every other net that is declared as a supply
has to keep its voltage, so a regulator without headroom is found all the same; and a number that is within 5 % of what the
scenario sets around the device, such as a temperature, is owed whatever the supply is.

What holds throughout is `Unharmed`. After that a device has 10 s to keep all its promises
again, `Recovered`; else it is `Stuck`, and its supply is cut for 2 s to tell the reader whether
that helps. Where that does not help, and all it misses are voltages, currents or frequencies at most 5 %
from what they were before, it is `Shifted` (`R019`): it works, and somebody has to say whether it may. A scenario that a dead device would pass, or one whose firmware is held, proves
nothing: then no attack counts as survived, they are `Unknown` with R008 as the reason. Where a
device of other pieces breaks a promise, half of the deviations are taken back, and half of the
rest, until only those are left that it takes, and up to three of them are named.

Some attacks are only more of what people do with a device every day: they press its button, send
it a word that it understands, warm its sensor. That may put it into another mode, such as an
alarm that sounds until somebody presses the button. Where a scenario does the same, the device
is not stuck before every press and every text of all scenarios has been tried in turn, three
times. If none of them brings it back, it is compared with a device that nobody attacks and to
which only the scenario's own act is done: one that misses the same after 10 s, and works again
once its supply was gone, is in the same mode. What no scenario tells anything of is never taken
for a mode.

An attack of more than 20 ms may also have kept the device from noticing what the scenario did
meanwhile, and then a lamp with a button is one press behind for ever. So the presses and texts of
that scenario are tried in turn there too before the device is stuck.

This part runs with `Fast`. *Whether something was damaged* is judged on `Exact` runs,
against the datasheets. They cost several times as much, so only sparks always get one; any
other attack gets one if its `Fast` run came closer to a limit than the coarse tolerances
can account for (1 % of a voltage, 5 % of a current, 0.6 mA through a protection). A
`Snapshot` belongs to one fidelity, so both kinds of runs have their own:

- **The strike**, from a `Discharge` until 10 us later. A pin is damaged by more than
  `esd_hbm_volts / 1500 ohm` through its protection, or by more charge than
  `esd_hbm_volts * 100 pF`, with 2 kV where the datasheet is silent; a pin without
  protection by a voltage beyond `absolute`; a part on the struck net that states
  `esd_contact_volts` by a stronger strike than that, which is then all that counts for its pins
  there. Nothing else counts.
- **Everything else**, and what follows a strike after 1 ms: `clamp_sustained_amps` above
  `clamp_max_amps` (5 mA where the datasheet is silent); a voltage above the `absolute`
  maximum, or below the minimum of a pin without protection; `drive_amps` above
  `max_amps`; `peak_volts`, `avg_amps`, `peak_amps` or `avg_watts` above the `ratings`.

`reset_stats` separates the two. Averages are taken second by second: a long attack does not
hide a short overload, and an event of less than a second counts as spread over one, because
heat needs time. A state in which the device is used, such as the hottest day or another piece,
counts as lasting. What the device overloads when nobody attacks it is told once (R013) and
is no attack's fault, unless the attack makes it 10 % worse. A pin that was `doubtful` is a
finding even when all went well, unless a supply that came or went took it through the levels
in between. Every result can be repeated alone, with the command line the report gives.

Where no package says how much pieces differ, redteam assumes: capacitors 20 %, USB sources
4.75 V to 5.5 V at the plug, other supplies 5 %. A connector that is no USB socket lets people
plug in the next common voltages (5, 9, 12, 24 V) and exchange neighbouring wires.

**assault** is the same for a machine. An undisturbed run of each scenario tells when each joint is fastest; the attacks are steps
(`MachineAction`) put into the scenario at that moment, which then goes on for 0.3 s at least, and 1.1 s while a joint is held, since currents that heat
count over a second. Only a loose plug leaves the promises of the scenario standing, moved to 110 ms after it. The work that a gear does to
its joint tells a drive that pushes from one that brakes. A finding that the undisturbed run has as well is not the attack's.

The attacks `mad` need no scenario (`nihilo-lab/src/mad.rs`). `Stand::mad` builds `fw/mad.c` for every controller in place of its own
firmware and gives it the wired pins. What each pin does stands in its RAM, and the host writes it from outside with
`Session::poke`, so a chip that lost its supply under one pattern goes on with the next one once it runs again. A counter in the same
RAM proves that it runs: a pattern counts only for as long as all controllers do that still can. After the press all pins are low, so that nothing
from before is taken for something new, and a snapshot of that moment lets each pin be tried alone.

A single device (`nihilo-lab/src/redteam/mad.rs`) plays its scenarios with that firmware, once for each way to hold the pins, from the start and
without what `Send` and the promises to a terminal would mean to sound firmware. The run stops every 10 ms, or ten times in the shortest `within`,
for its numbers and to tell the pins again. A promise with `within` is broken by pieces that were outside from beginning to end and
last longer together; without it an extreme decides, and for currents and frequencies the average of the last second. Pins move at 1 kHz there, because an edge
costs as much as a millisecond of rest.

### Steps from outside

`nihilo step` lets a program outside close a loop around a device or a machine. docs/STEP.md has its requests and answers, and a whole
program; `nihilo explain step` shows it. `python/nihilo_gym` speaks this in Python, and the checker of Gymnasium judges it in `crates/nihilo/tests/step.rs`.

Bodies can also be those of another simulator. The part `Limbs` of `world/limbs` has up to fourteen shafts for servos or gears in a
device. 10 us before each full millisecond it writes angle, speed and the mean torque that each shaft got from its motor; whoever is outside
moves its bodies with these torques and sends back, for each shaft, the inertia that the bodies put on it and the torque
with which they turn it. `Limbs` in `python/nihilo_gym/limbs.py` does that with MuJoCo, contacts included: the bodies there have the last word about
where a joint is, and the shafts are led after them within 0.01 degrees. The joints feel each other a millisecond late. `examples/walker` walks this way.

## Production test

The jig holds the board on spring contacts, at test points and round plated holes, below if
one side reaches all of them. Of the leads in such holes it takes the shortest: a long one is
cut by hand, and what is left of it may not reach the contact. Contacts of one side stand
2.4 mm apart. Where there is no room for all, ground comes first, then the supplies, the
programming pin and the line on which the board sends (`Q008` names the net that goes
without). `SerialPort::rx` is empty if no contact reaches the line on which the board listens:
then the jig hears the firmware and does not talk to it. With several controllers each needs the
programming tool on a contact of its own; the jig writes one after the other, and the board runs
only when the last has its firmware. The line it listens to is the one that leads to a terminal, or to a
node of `world/serial-node`: with `SerialPort::pair` `tx` and `rx` are wires A and B of an RS-485 bus, with `hex` texts are
bytes written as numbers.

Two things bring the jig to nets that have neither a test point nor a round hole. `Layout::spots` are discs of
bare copper, 1 mm wide, that `fab/layout/spots.rs` puts on finished copper: on tracks of the solder side,
beside a via or a track, or behind a via of their own. They cut into the pours and move nothing; only those stay with
which the design rules say no more than before. And into every socket whose contacts are not all alike the
operator puts a plug with a wire at each contact (`TestPlan::plugs`). Where a plug touches a net, no spring contact does:
what is measured there goes through the joint of the socket. A USB socket through which the board is talked to keeps its cable.

`TestPlan` says what happens, in the order that protects the board: resistances and
capacitances while it is off, power with a current limit, voltages, supply current, firmware,
what the firmware says, and last what only a person can do and judge. Every step is the result
of simulations:

1. **Candidates.** Everything the contacts allow, against ground, and everything a person or
   a terminal can follow of the scenarios with one device: texts that arrive (`{}` where a
   number stands), a command typed, a button pressed, hot air on a sensor, lights, displays and
   sounders before and after, and whether connectors and other big parts are there (`fitted`).
   Without power there are also the resistance between nets whose pads are neighbours, that of a button held
   down, the contacts of the plugs that lead to no net or are the second one of a net, and the drop of the
   diodes that lead from ground to a net (`MeasureDrop`): most chips have one at every pin, so a
   joint that is open shows although nothing is driven. The gate of a transistor has none, which the bench knows
   although the simulator protects every input. From a scenario with several devices comes one line
   that the first sends and what the second makes of it. Texts that the source forbids fail the
   board at any time.
   A scenario is followed up to the first thing that nobody at a jig can do (`Q011`). Commands come
   without a pause, but a person lets go of a button before doing the next thing. Many scenarios differ only in
   what happens around the device; the end of one that repeats what others have shown is left out, for every faulty
   board would go through it.
2. **Limits.** Good boards differ in every value of every part (`plan/spread.rs` has the
   shares), in the room (15 to 35 °C), in the supply of the jig (±2 %) and in what else the
   world does to them: anything within `StimulusDef::bench`, or where a package does not say
   what there is on a test bench, within the whole range. What a scenario changes and no package
   says anything about stays as it starts, and the plan says so (`Q010`). What a switch lets through
   (`operating` from 0 V on) is no scatter of a voltage that it makes. The current limit of the supply is twice what the
   nominal board takes, or what it takes with those states at their ends. As many boards as
   the next power of two are simulated, each value at one edge or the other as a Hadamard
   matrix says. That gives the effect of every value by itself, their sum the worst board, and
   the two boards at the ends of every chosen reading are simulated as well. What follows
   when a person does something is tried on a few boards that have every value at both edges
   between them; the numbers they say count with twice their spread. A board with nominal
   values also goes through everything at the pace of somebody in no hurry, and each
   instrument is read at every moment of the first 10 s: a bus carries a picture now and then,
   a light flashes. What then does not come is no step (`Q005`), and a number in a text that is
   another one, for it counts seconds, may be any. A voltage that would be allowed to be nearly
   anything, nothing as well as all of it or a range of twice what the net has, is no step
   either. Around all that come the error of a meter of the 3 1/2 digit class and a quarter of
   the spread, for what the models leave out, but never more than half the way to the reading
   of the nearest board with a fault.
   A number that the firmware says and that follows the room gets a second range
   (`plan/around.rs`, `TestPlan::compared`). What a person can measure beside the jig is what
   packages mark with `ask`. A board with nominal values is tried at five values of each, which
   gives the slope of the number and how far it leaves a straight line; what the slope explains is
   taken out of the boards of the matrix, and the rest gets limits as above, plus `Ask::within`
   times the slope. The number counts as following only if its slope moves it by more than what
   is left. `test.py` shifts this range to the values it is told. `Coverage` does not count what
   only this range finds, for the operator may have nothing to measure with.
3. **Choice.** One board with each fault goes through the candidates that are left. A good one does so first: without
   the steps that went, a command may come too soon after another, and what the good board then fails is no step. Steps are taken as they
   find most faults per second of the operator's time, and go again if the others find
   everything they do. A look at every display is always among them: nothing measures a picture,
   and a cracked glass is none of the faults that are tried. What needs a person is only tried on
   boards that the plan so far lets through, in rounds, for such a step may push another one out.
   70 s is what a board may take, and up to 180 s where a step finds at least one mistake in 2 s that no
   other one does (`Q006` names what had to go).
   A net without a contact is a candidate, too, which no plan takes: it tells whether a test point is
   worth its place (`Q014`), and what no instrument could show wherever it touched (`TestPlan::unseen`).
   A step that was fine among all candidates may fail among the chosen ones. Good boards at
   their extremes and one with nominal values go through the finished plan; what one of them
   fails goes, with what depends on it, and they start again (`Q005`). Only `Power` and `Flash`
   may not fail (`Q007`).

The current limit is twice the most that a good board takes during this plan or while it waits
for the operator (an alarm sounds until somebody stops it), averaged over half a second and
rounded up, at least 50 mA. The resistances come first, so a short never gets any power that
way; one that shows only under power gets `volts · limit_amps` at most, and for 0.1 s if the
voltage does not come up.
Where a good board with unlucky tolerances does not come up with that, the limit goes up to the next mark until all do: a
charger that ends above the voltage of a full cell takes all that a small supply has.

`Coverage` is what the finished plan finds, one fault at a time: every part missing, every
part that does not fit both ways turned by 180°, every wired joint open, every two
neighbouring pads bridged. Pads are neighbours if at most 1.4 mm of bare board lie between
them and no third pad on that side is closer to both. Connectors and switches are not turned:
people would see it, and most do not fit. Solder is 50 mohm. A chip whose supply or ground is
not where it belongs stays off: what would come in through its signals is not worked out.
`reasons` says what the failing step reads, or why a board passes; `harmless` names faults that
are none: solder between two free pins of chips, or at a pin that ends inside its package. An
open or bridged contact of a connector is never harmless: the next device may live on the ground
and the 3.3 V it finds there. `unseen` names the mistakes with which a board reads as good ones do at every
net and in every step, and does all that the scenarios tell: a capacitor beside a hundred times
larger one, a diode that waits for a spark. Only somebody who looks at the board finds these, and reports count them apart.
`unfelt` lists contacts of connectors that may be loose on a board that passes; `jig.md` and `test.py` end with them, and ask for a real
cable in every finished device. For these runs

- all pins of harness parts are unconnected; numbers of parts stay as they are. When the
  plan has a serial port, a `world/terminal` is added there, `connected` from `Power` on: a
  jig that connects its serial adapter earlier feeds the board through the pull-up in it.
  Until then `test.py` holds the line on which the board listens low, and so does the
  simulated jig, with 50 ohm. No meter looks at either serial line of a board at rest: it
  would read the adapter.
- `Power` is a `Source` behind 0.1 ohm, or behind as much more as keeps the current at
  `limit_amps` while the voltage rises. It has to arrive within 0.1 s and stays on.
  `SupplyUse` counts it; volts and amperes are averages over 0.5 s. No step may take more
  than the limit on average.
- `MeasureOhms` holds `to` at 0 V (nothing to do for ground), feeds `from` with 0.2 V
  behind 1 kohm and reads `1000 v / (0.2 - v)` once that moves by less than 1 % in 50 ms.
  `MeasureFarads` takes the time to 63 % of the same curve. A chip far below its supply
  voltage draws an unknown current; limits allow for anything between none and what its model
  says or 10 kohm.
- `MeasureDrop` draws current out of a net through 2.2 kohm from -2.8 V, 1 mA at a drop of 0.6 V, and reads
  how far the net lies below ground. It is a step only where a good board shows less than 0.8 V. Limits leave
  0.2 V beside the error of the meter, an estimate: all protection diodes have one model.
- `MeasurePlugs` ties contacts of the plugs together and measures as `MeasureOhms` does.
- `Session::hold_core` keeps the chip blank until `Flash`, which asks whether the chip has
  its supply and whether the programming pin follows a tool with 1 kohm and 50 ohm. A chip with
  SWDIO and SWCLK gets a contact on each, and either has to follow while the other one is held
  the other way. What is
  measured under power before that has limits for an empty chip, so `test.py` leaves it out on
  a board that got its firmware in an earlier test, as its list of results tells.
- What the board says before a `Send` or an act is no answer to it.
- `Operator` does what `acts` says and checks what `sees` says, or the same a little earlier:
  people answer as soon as it is so. Every question has one check. It asks for what is not as
  it was before the act, at the pace of a person: a light is watched for 2 s, for it may
  flash, and one that goes out with the finger is watched while the button stays down for
  1.5 s. What a command brings has to be there still 3 to 5 s later, or nobody is asked about
  it: people read the question first. Of a tone people hear that it is there. That it has stopped is measured on the net
  where the chip makes it: direct current through a sounder is silent.

`test/plan.json` is the plan with everything `test/test.py` tells the operator: names of nets,
places, what is probably wrong with a board that fails a step (`plan/sheet.rs`). The script
needs Python 3.8 and nothing else.

## The view

```rust
// nihilo, view.rs
pub struct Scene<'a> { pub design: &'a Design, pub layout: Option<&'a Layout>, pub enclosure: Option<&'a Enclosure>,
                       pub runs: &'a [SimReport], /* physics, cost, attacks, plan, coverage, found */ pub package: bool }
pub fn page(s: &Scene) -> String;            // one HTML file
pub fn recording(d: &Design) -> RunOptions;  // what a run has to record for it
```

One page for the person who decides whether the device is built. Everything in `Scene`
but the design may be missing; what is, the page names at its top. `fab` records its
`Exact` runs with `recording` and puts the page into the package. `view` shows that page
as long as the package is complete and belongs to the present source, otherwise a draft
of what the quick stages find out, which says that it is one. A source that gives no
device has no page; an older one is removed.

- The file needs nothing else. Its Content-Security-Policy knows the hashes of its scripts
  and its style and forbids the rest, so that no text of a device can do anything and
  nothing is ever requested. Without scripts it shows the decision and the board, without
  WebGL 2 a picture of the board in place of the device.
- What is in no report as such is worked out in `view/data.rs`; the scripts only write it
  down. Every number carries the path of its origin in `data-from`, and the sentences in
  `texts.js` hold no digits, which is how the tests hold the page against the reports.
- Triangles, waves and pictures of displays are whole numbers of variable length in an
  LZ4 block. All waves of a page share a million points; one that would need more than its
  share keeps them around the moments worth a look, and the lowest and highest voltage of
  2000 steps elsewhere.
- The device is drawn when something changes and while it is in sight; one picture is ready
  for whoever jumps to it. A still picture is refined for a second and a half at most, then
  nothing runs.
- The page itself judges only what a limit, a promise or a tolerated harm decides. Any of
  them broken, any error found and any stage missing keeps it from saying "ready".

## Decompiling

```rust
// nihilo-decompile
pub fn decompile(files: &[(String, Vec<u8>)], registry: &Registry) -> Result<Recovered, Diags>;
pub struct Recovered { pub project: Vec<(String, Vec<u8>)>, pub notes: Diags }
```

Copper and holes give the nets, openings in the solder mask the pads, the lists and the
land patterns of the registry the parts, the registry their meaning. Positions on a list
are matched with the pads, so unit, origin, side and sense of rotation of the list do not
matter. Parts of a list without positions are found by the designators printed beside pads that
fit them. A module of the registry is used where the board has exactly its parts with exactly
its wires. Every layer of copper takes part in the nets, planes also when the file shows what is cut out of
them, and a board of which one is missing is refused, because its nets would be wrong. The line around the
board is taken apart into straight lines and arcs, and passes for an outline of the language only if what that
draws lies within 0.02 mm of it. Nothing relies on how a program draws: pads may be flashed or painted with lines, slots routed or
drilled hole by hole, and the strokes of a text come in any order.

Whatever is not known is marked in the new source: `ASSUMED` where something was taken for
granted, `QUESTION` where the user has to answer. Parts that the registry does not have get
a package below `packages/` with their pads and what the lists say. Which pads are theirs
the X2 attributes tell; without these it is the group of pads around the listed place that
looks most like one part and is found around all parts with the same footprint. The result
is compiled and compared with the copper before it is returned, so `notes` tells if the two
differ. Texts end up in the source only if their letters are drawn with a pen. Firmware is
taken along as a finished image (`firmware = ["fw/firmware.bin"]`), and pins of the
microcontroller are wired by name: what the image does with them nobody knows. Only a pin
to which resistors give a voltage between the levels becomes an analog input.

## Numbers to beat

Goals for the example device, on one core with a release build. `sim` is still far from
some of them: `boot` runs at about 16 times real time, `too-hot` at 1.4 times.

| | target |
|---|---|
| `check`, source to diagnostics | < 50 ms |
| rebuild after changing a part value | 0 |
| rebuild after changing one net | < 1 s |
| `sim`, fast, of `boot`, `brown-out`, `relay` | ≥ 100 × real time |
| `sim`, fast, of `too-hot`, where a buzzer sounds | ≥ 5 × real time |
| `sim`, exact, of `boot` | ≥ 1 × real time |
| layout | < 30 s |
