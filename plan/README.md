# Plan for 24 and 25 December 2026

Working paper of the sessions that build this together; times are UTC. When the work is done this
directory goes away, and what stays true stands in docs/.

Here: this page with who does what and the contracts between us, one page of tasks per session
(`<branch>.md`; the part sessions share `parts.md`), `facts/` with the research of 24 December, `lists/`
with the parts. In the facts, what is marked as an estimate or as not verified is just that.

## What we build

Nihilo grows from a compiler for one small board into a compiler for machines. One repository is
one machine: boards, chips, motors, joints, structure, cables and firmware. An agent writes text
and gets a machine that runs in its computer, is attacked there, and becomes files for factories
only if it survives. Others draw better every month. What we do better is judge: a small result
that is true is worth more than a large one that is half true.

Three machines drive the work. Nothing is built for one of them in a way that only fits it.

| | what | proof |
|---|---|---|
| **A** `examples/arm-driver` | ESP32-C3-MINI-1, six STS3215 bus servos on one half-duplex wire at 1 Mbit/s, 12 V in, switched and measured servo supply, emergency stop that needs no firmware, USB to the computer | the unmodified LeRobot driver moves a simulated SO-101 arm through a pseudo terminal; the path agrees with MuJoCo within 1 degree; no runaway with a cut wire, a blocked joint, a sagging supply, a stop |
| **B** `examples/joint24` | STM32G431, gate driver, six transistors, three shunts, magnetic encoder, CAN FD; 24 V, 10 A for good and 20 A for seconds; four layers, round; printed cycloidal gear 15:1 | real firmware closes the current loop; torque within 5 % of the formula; the published firmware of an open joint (KRC, MIT) turns our simulated motor |
| **C** `examples/arm6` | base, shoulder and elbow are joints B on CAN FD, the wrist is three STS3215 for 12 V; a hub (STM32G474) with both buses, the stop and 24 V to 12 V; links of 120 mm. Six joints B in a row cannot lift themselves: the shoulder would need 17 to 23 Nm of its 8 | all boards, all firmware and the bodies in one simulation; MJCF and URDF, printed parts, cables, one parts list, assembly guide |

Goals beside these three: about 300 orderable parts beyond the values of resistors and capacitors,
each admitted by the same automatic test; CH32V003, STM32G431, ESP32-C3, STM32G474 and STM32G031
under one suite of driver tests, every instruction compared with QEMU; boards of four layers with
some 100 parts laid out without a person and found clean by KiCad; blind trials in which nothing
is called good that fails a test it had not seen. The speed of every simulation is measured and
written down, whatever it is.

| until | state of the main line |
|---|---|
| 24 Dec 13:30 | contracts C1 to C12 are code, not text |
| 24 Dec 17:00 | ESP32-C3 runs its first program; first files of a four-layer board; 100 parts |
| 25 Dec 00:00 | an Arm program runs; LeRobot moves the simulated arm; the current loop of B closes; 200 parts |
| 25 Dec 08:00 | C runs; B is laid out; 300 parts; blind trials begin |
| 25 Dec 11:00 | no new features |
| 25 Dec 14:00 | accepted, documented |

What accepted means, command by command, stands in `acceptance.md`: read the lines that name you.

Each of these states can be used and is described: whoever comes later can go on from any of them.

## Working together

- **One owner for every piece of code**, see the table. In files of others change what does not
  compile otherwise, and nothing else. What you need from another session, ask it directly: find it
  by its title with `list_sessions`, write with `send_message`, in one message that can be answered
  without a question back. Do not wait for the answer; take the assumption that the contract makes
  likely, and say in the commit that you did. A new file never collides: prefer one to a long
  addition to a file of somebody else.
- **Hand over early and small.** First after two hours at the latest, then every one to three
  hours. A piece that is usable alone counts; a half that breaks something does not.
- **How**: merge `origin/claude/trusting-ride-beymu0` into your branch, fmt, clippy, the tests of
  what you touched, push. The merge train takes every tip that merges and compiles, without waiting for
  the tests of the branch: it tests everything together and hands the result to the main line. What makes
  it red is taken out again and its owner told. No letter is needed for that; the commit messages say what
  came. You need something that is pushed but not in the main line yet? If your next step cannot do without it,
  merge the one commit of which its owner says that it is tested, not whatever is newest there: a bad commit that
  four branches have merged holds up five. Everything else waits for the main line. A tip whose message begins with `WIP` is neither tested nor taken; push
  such ones at least once an hour, since a container can vanish. Resolve conflicts in your own
  branch; never rewrite pushed history.
- Whoever changes a type that others use tells in the commit message how to follow, in two lines.
- On the web a refusal is an answer: a 403, a robots.txt or terms that forbid programs end the matter.
  Never give a program another name to be let in, and look for no way around; `facts/library.md` says
  which sources of parts are open to us.
- Documents: the owner of a thing writes its section in docs/LANGUAGE.md, docs/ARCHITECTURE.md and
  docs/STATUS.md in the same commit. What is not there does not exist for whoever uses Nihilo.
- **Red** through somebody else's work: tell the owner, go on with your own.
- **Guests:** since 25 December, 04:00 UTC, ten sessions of another model try, examine and read what we have built, on branches `guest/NN` (`guests/README.md`).
  What they find comes to its owner through the coordinator and serves as a reference. **Nothing they write is merged**, neither code nor packages, tests or devices: the owner of the project
  decided so on 25 December, 09:42 UTC. Who repairs one of their findings reads the description, sees it for himself, and writes his own repair and his own test; no file of `guest/*`, no
  changed copy of one. Second readings of pins and limits are made by a reader of ours who has not seen theirs.
- Codes of diagnostics: take the next free number of the letter in the newest main line; if the
  train finds two, the later one moves.
- New dependencies of the product need a reason in the commit. None of ours: a C++ library, a licence
  other than MIT, Apache-2.0, BSD, Zlib or ISC, a crate that runs a program or fetches something while it is
  built, and `unsafe` anywhere but in crates that half the world uses. Files of others come in only
  with a licence that allows it and with its notice.
- Machine time: GitHub runs 20 jobs at a time for all of us. From 25 December 03:30 on they belong to the
  trains: push with `[skip ci]` and test in your own container. `trains.md` has the timetable, the rule and who
  tests what.
- Done with your own page? `later.md` holds the next jobs. Write to the coordinator before you begin one.

| session | branch `claude/nihilo-` | owns |
|---|---|---|
| parts platform | `parts-base` | `ir/part.rs`, `lang/partdef.rs`, `check`, tests and lint of packages, `registry/{passive,diode,led,crystal,fuse}` |
| machine language | `machine` | `ir/{machine,scenario,units,board_h}.rs`, the rest of `ir/design.rs` and of `lang`, `check/{machine,stop}.rs`, the section `stop` of `examples/arm6` |
| layers | `layers` | `ir/layout.rs`, `BoardSpec` and what belongs to it, `lang/device.rs`, `geom` without `place.rs`, `fab` without `layout`; from 24 December, 22:35 UTC on the test of finished boards, `lab/src/plan*` |
| runtime | `runtime` | `native/rt/{core,bus,serve,story,tape}.*`, `nh_model.h`, `native/src` except what stands in the next lines |
| translator | `cpu` | `native/src/{aot*,ops,rv32,elf}.rs`, `rt/{nh_cpu.h,cpu.c,interp.*}` |
| Arm core | `cortex` | `native/src/thumb*`, `native/src/firmware*`, `rt/nh_cortex.*`, `fw/` without the headers of drivers |
| STM32, motor side | `stm32-motor` | `registry/mcu/stm32`: clocks, flash, pins, interrupt lines, timers, converters, DMA, amplifiers; `hal_motor.h hal_encoder.h hal_timer.h hal_dac.h` |
| STM32, communication | `stm32-comms` | the same package: serial ports, I2C, SPI, CAN FD, USB, watchdogs, `package.nhl`; `lang/pins.rs`; the other `hal*.h` and the suite of driver tests |
| ESP32-C3 | `esp32` | `registry/mcu/esp32c3`; then network |
| router | `router` | `fab/layout*` without the next line |
| placer | `placer` | `fab/layout/place/`, `letters.rs`, `geom/place.rs`; outside judges of whole boards |
| current and heat | `power-physics` | `physics`, `lab` without `plan*` |
| parts: power | `parts-power` | `registry/{power,battery,monitor}`, `registry/world/bench-supply` |
| parts: motion | `parts-motion` | `registry/{transistor,gate-driver,motor-driver,encoder,imu,load-cell}` |
| parts: signals | `parts-signal` | `registry/{comms,analog,logic,memory,clock}` |
| parts: outside world | `parts-io` | `registry/{sensor,connector,switch,relay,display,sounder,audio,radio}`, `registry/world/{usb-host,terminal}` |
| dynamics | `dynamics` | new crate `nihilo-motion`, `rt/nh_bodies.*`: bodies, joints, MJCF, URDF; since 24 December, 20:10 UTC, `examples/arm6` without `hub/` |
| structure | `solids` | new crate `nihilo-solid`, then `mech` |
| joint | `joint` | `examples/joint24`, `registry/{motor,gear,firmware}`: field-oriented control, joint protocol |
| arm | `arm` | `examples/arm-driver`, `examples/arm6/hub`, `registry/servo`, the test with LeRobot |
| solver | `reader-sim` | `rt/circuit*`, `nh_circuit.h`, `nh_math.*`, `native/src/circuit*`, `ElementKind` |
| merge train | `campaigns` | `.github`, `tools/`, speed of the tests |

`decompile` and `crates/nihilo` have no owner yet: whoever needs a change there makes it,
small, and keeps the rest right.

**From 25 December, 05:35 UTC, five of these sessions rest: `cpu`, `placer`, `solids`, `parts-motion`, `reader-sim`.** The allowance is short. Do not write to them; what
has to change in their files is done by whoever needs it, one commit, with a test, and named in the letter to `campaigns`. Since 09:50 UTC on 25 December all twenty sessions work
again, until 12:00 UTC and with subagents where they help: each has a letter with what the guests found in its part, to be repaired for the eleventh train (11:15 UTC). Afterwards ten of
them accept what others wrote (`acceptance.md`, "Who runs it"), and all rest.

## Contracts

The owner makes a contract code within the first two or three hours and may improve it while
doing so; the others write against the text until then. Names here are binding, details are not.

### C1 Packages carry their tests (parts platform)

    registry/<group>/<name>/
        package.nhl       parts, footprints, numbers, and which document each comes from
        *.csv             rows of a catalog
        *.c *.h           model; driver for firmware
        test/             neither embedded in the program nor part of the package's hash
            nihilo.toml main.nhl main.c   a device whose scenarios show what the datasheet promises
            pins.csv      pad,name,kind   the pin table, read by somebody who has not seen package.nhl

`cargo test -p nihilo --test packages` compiles every such device, checks it and plays all
scenarios in `fast` and `exact`; `NIHILO_PACKAGES=sensor/` takes only those. It also compares
`pins.csv` with the package. Today `nihilo -C registry/sensor/x/test sim` does the first half
already. A family with one pin table and one model is one package with a catalog: columns may set
ratings, limits of pins and parameters of the model. A package without parts, only with C files
and headers, is a library for firmware.

A footprint is drawn from the package drawing in the datasheet: `dual`, `quad` (with thermal pad,
its paste windows and vias), `grid`, `sot` from body, pitch, span and lead with the IPC-7351
formula, or from the maker's own land pattern. KiCad's footprints and symbols are a judge outside
of this repository, never a source: their licence would come along. Nothing from EasyEDA.

A part that is delivered with the device but not soldered to the board - motor, servo, battery,
cable, bearing - is `off-board` and has a `supplier` instead of a number of the assembler. It is in
the parts list, in the simulation and in nobody's layout. `harness` stays what it is: the outside
world of a test. Every part may have a `mass`.

### C2 Interfaces (parts platform)

| in the source | roles | joins |
|---|---|---|
| `spi` | `sck mosi miso`, `cs` | chip and parts on its board; the select line of a further target is an `out` |
| `half` | `data` | one-wire serial bus of servos, TTL levels |
| `can` | `tx rx` | chip and transceiver |
| `canbus` | `h l` | transceivers, also over cables |
| `rs485` | `a b` | transceivers, also over cables |
| `bridge` | `uh ul vh vl wh wl`, `trip` | motor timer and gate driver; `trip`, its fault line, is optional and sits only on some pins of a chip |
| `phases` | `u v w` | power stage and motor |
| `encoder` | `a b`, `z` | quadrature |
| `usbfs` | `dp dm` | data pair of USB, full speed; the port `usb` of a socket or cable gets the roles `dp dm` as well |
| `swd` | `swdio swclk` | programming and debugging of Arm chips |
| `dac` `i2s` `step` | `out`; `bck ws sd`; `step dir` | |
| `shaft` | `shaft` | things that turn together, see C6 |

`i2c uart in out pwm adc usb swio` stay. A chip in which each signal has its own choice of pins, or
any pin will do, says so per role instead of listing all pairs (STM32, communication).

### C3 A transfer is one event (runtime)

The edges of a bus of 10 Mbit/s are too many. In `fast`, and between boards always, a byte, word
or frame is one event with the time that it takes on the wire:

    typedef struct nh_msg {
        uint32_t id;        /* CAN identifier */
        uint32_t bit_ps;    /* length of a bit; of CAN FD in the slow phase */
        uint32_t fast_ps;   /* in the fast one, or 0 */
        uint8_t flags;      /* NH_EXTENDED, NH_FD, NH_REMOTE, NH_BREAK, NH_BAD */
        uint8_t bits;       /* of a serial character or SPI word */
        uint8_t length;     /* bytes in data */
        uint8_t data[64];
    } nh_msg;

    void nh_send(nh_part *p, int port, const nh_msg *m);        /* begins when the wire is free */
    /* callbacks */
    void (*heard)(nh_part *p, void *state, int port, const nh_msg *m);           /* its last bit has come */
    void (*sent)(nh_part *p, void *state, int port, const nh_msg *m, bool good); /* CAN: somebody acknowledged */
    uint32_t (*spi)(nh_part *p, void *state, int port, uint32_t in, int bits);   /* the word after next begins:
                                    what shifts out during it; first call with bits 0 when selected */

A message goes to every part that has a port of the same interface on the same nets, from `tx` to
`rx`, so that swapped wires, a transceiver without supply or in standby, a bus without its
terminating resistors and a wrong baud rate still fail. What joins two kinds, such as a
transceiver, hears it on one port and sends it on at the other. On `canbus` the runtime arbitrates;
on `half` and `rs485` two senders at a time damage each other. Pulse-width modulation is a message
as well: `nh_pwm(p, pin, hertz, duty)` says what a pin does until it changes. In `exact`, what
is slow enough stays bit by bit as today.

### C4 Drivers (STM32, communication)

`fw/hal.h` stays. What not every chip can do has a header of its own beside it: `hal_spi.h`,
`hal_can.h`, `hal_motor.h`, `hal_encoder.h`, `hal_timer.h`, `hal_store.h`, `hal_usb.h`, `hal_half.h`,
`hal_dac.h`. They are there and say which macros a chip's `hal_mcu.h` defines; a chip implements those
that it can and defines `HAL_HAS_..` for them. `board.h` makes the handles with the constructors that
the headers name. Outputs of amplifiers inside a chip are inputs of its converter like others. One
suite of driver tests runs on every chip.

### C5 Several controllers in one device (machine language; runtime)

    [device]
    name = "gateway"
    firmware = ["fw/main.c"]       # with one controller, as before

    [firmware.radio]               # of the controller that the source calls `radio`
    sources = ["fw/radio.c"]
    defines = { NODE = "1" }

`Design::firmware` becomes a list, each entry with its `chip: PartId`; `Design::mcus()` replaces
`mcu()`; `defines(chip)` tells each chip its own `board.h`. The simulator has one translated image
and one core per chip, all on the clock of the device.

### C6 Things that turn (dynamics; runtime)

A pin of kind `shaft` turns. All on one net have the same angle, their torques add up, so do their
moments of inertia: the netlist and its checks serve for shafts as for wires. Models use

    double nh_angle(nh_part *p, int pin);                 /* rad, counted on over full turns */
    double nh_speed(nh_part *p, int pin);                 /* rad/s */
    void nh_torque(nh_part *p, int pin, double newton_metres); /* what this part applies until it says otherwise */
    double nh_amps(nh_part *p, int element);              /* through one of its circuit elements */

Alone on the bench a shaft carries `world/load`: inertia, friction, a torque or a stop that a
scenario sets. In a machine it drives a joint. The engine for bodies is our own, small and
repeatable to the last bit; MuJoCo is its judge and never needed at run time. Beside `fast` and
`exact` there is `reduced` for whole machines and for training: a joint becomes a model of second
order with limits, delay and heat, fitted to its own board and firmware by the compiler, and the
report says how far the two are apart.

### C7 Machines (machine language)

A machine has units (a device, used once or several times), links (bodies), joints, cables and stop
channels. It is a source file like others, `machine Arm { .. }`, and its devices stay projects of
their own that can be compiled, tested and ordered alone. The shape of `ir/machine.rs`:

    Machine { name, designs: Vec<Design>, units, links, joints, cables, stops, scenarios, limits }
    Unit    { name, design: usize, defines, mount: Option<(LinkId, Pose)> }
    Link    { name, solids, mass_kg, centre_mm: [f64; 3], inertia: [f64; 6] /* kg m2 about the centre */ }
    Joint   { name, parent: LinkId, child: LinkId, at: Pose, axis: [f64; 3], kind: Fixed|Hinge|Slide,
              range, friction, drive: Option<Drive>, safe: Coast|Damp|Hold|Brake }
    Drive   { unit: UnitId, shaft: PinRef, ratio, efficiency, stiffness, backlash }
    Cable   { name, from: (UnitId, PartId), to: (UnitId, PartId), wires, length_mm, over: Vec<JointId> }
    Stop    { name, input, cuts, within } /* a chain of hardware, proven without firmware */
    Pose    { at_mm: [f64; 3], quat: [f64; 4] /* w x y z */ }

Scenarios of a machine can block, push and load a joint, cut a wire and press the stop; they can
promise angle, speed, torque, temperature, time to rest. Every unit is a circuit of its own; cables
couple their supplies and carry messages between them. Whatever a stage says about a machine names
the unit first: `elbow/q3`. Units and angles in the source: `N`, `Nm`,
`rad/s`, `rpm`, `kgm2`, `deg`.

### C8 Copper and faces (layers)

`Layer` becomes two types: `Face { Top, Bottom }`, where a part stands, and `Copper(u8)`, 0 on top
and counted downwards. A board has 2, 4 or 6 layers and one of the factory's stack-ups; vias go
through. With two layers every file stays the same to the byte. Nets can say `amps`, `volts` and
that two of them are a pair of so many ohms. The outline may be a circle, a polygon with arcs, and
have cut-outs.

### C9 Instruction sets (translator)

One form of micro-operations between decoders and the writer of C: registers by number, constants,
loads and stores, arithmetic, the flags N Z C V as values of their own, a guard, jumps, calls,
returns, events; one machine instruction is a list of them with a length and a class of cost. Who
adds an instruction set gives a decoder, the roles of its registers and a table of costs.
`native/src/ops.rs` with RISC-V as its only user comes first and fast, everything Arm waits for it.
Memory is a list of regions with aliases. What an Arm core has beside instructions - interrupts,
SysTick, exceptions - is `rt/nh_cortex.*`, used by the models of all Arm chips.

### C10 Chips (STM32; ESP32-C3)

All STM32 are parts of one package, `mcu/stm32`, with common models and drivers; what differs is
data. The ESP32-C3 starts by direct boot, calls nothing in its ROM and comes first as the module
ESP32-C3-MINI-1. A model refuses aloud what it does not know.

### C11 Libraries for firmware (joint; arm)

What any robot needs is a package without parts, in portable C and tested on the host as on the
chip: `firmware/foc`, `firmware/joint-can`, `firmware/sts-servo`, `firmware/motion`.

### C12 Circuit elements (solver)

| element | terminals | parameters |
|---|---|---|
| `npn` `pnp` | collector base emitter | `is`, `bf`, `br` (1), `vaf` (0 = none), `rb`, `cbe`, `cbc` |
| `opamp` | plus minus out vcc vee | `gain`, `gbw`, `slew`, `vos`, `ib`, `ohms`, `low` and `high` (distance from the rails), `iq` |
| `sense` | plus minus out ref vcc vee | the same with a fixed `gain`: amplifiers for shunts |
| `bridge` | high mid low | `duty`, `hertz`, `ron_high`, `ron_low`, `vf`, `dead`: one switching leg, averaged in `fast`, switching in `exact` |
| `battery` | plus minus | `volts` over the charge, `ohms`, `r1 c1`, `coulombs`; can refuse to be charged |
| `pmsm` `dcmotor` | u v w; a b | `ohms`, `henries`, `kt`, `poles`; joined to a shaft |

A converter is a `bridge` with its inductor and capacitors outside and its control in the model. A
gate driver tells its transistors with `nh_pwm` what they do; in `fast` the solver then takes two
transistors in series as one `bridge`.

### C13 The outside (runtime)

`nihilo sim --live` keeps pace with the clock on the wall as well as the machine allows, says how
well that is, and opens a pseudo terminal for every serial cable that ends at a computer: programs
of others talk to the simulated device as to the real one.
