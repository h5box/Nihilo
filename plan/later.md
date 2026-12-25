# Jobs without an owner yet

Whoever has finished the own page writes to the coordinator, who hands out the next one from here. Do not begin one
without that letter: two would do it at once. Free is only 13. Taken: 1 by `solids`, 2 and 10 by `dynamics`, 3 by
`parts-motion`, 4 by `parts-io`, 5 by `cortex`, 6 by `esp32`, 7 by `layers`, 8 by `cpu`, 9 by `reader-sim`, 11 by
`parts-signal`. While `reader-sim` has 9, the speed of the solver's steps (`reckon`, `count_steps`, `solve`) is `cpu`'s.

## 1. Other computers (`platforms`)

Nihilo runs on Linux with an x86-64 processor. Whoever builds machines often sits at Windows or a Mac.

- GitHub has runners for `windows-latest`, `macos-latest` (ARM) and `ubuntu-24.04-arm`, free for this
  repository. First let the whole suite run there and see what falls; not on every push, but on the
  train twice a day.
- What is known: `session/link.rs` speaks over a Unix socket, `rt/serve.c` uses `setitimer` and
  signals, `lab/src/kept.rs` and `lang/src/project.rs` ask for owners of files. Where a system has no
  such thing, take another way with the same promise, not a weaker one.
- The simulated device gives the same bytes on every computer. Where it does not, contracted
  multiplications, `libm` and the order of evaluation are the suspects; say what is the same and
  what is only close.
- clang and lld: what a person installs there, found where it lies, and a message that says how to get
  it if it does not. `nihilo` says at its first start what is missing.
- A release: one archive for each system, made by a workflow when a tag is pushed, tried there by the
  workflow from unpacking to `nihilo sim` on a fresh project. The tag itself is the user's to push.

## 2. A policy in the loop (`policy`)

People train arms and walking machines in simulators that know bodies and nothing else: no bus that takes
time, no supply that sags, no firmware that limits a current. Ours knows these. Let policies meet them.

- The simulated machine as an environment of Gymnasium: a small Python package without anything compiled that
  speaks to `nihilo sim --live` or steps the simulation as fast as it goes. Observations and actions go over the real
  wires of the machine: packets on its bus, its firmware, its latency. The same script moves the real one.
- `reset` from a snapshot in milliseconds, many copies side by side, the same seed gives the same run; what is drawn
  anew each time comes from the tolerances of the parts: friction, inertia, resistances, latency, supply.
- What an episode tells beside the reward: current, heat, voltage at each joint, lost packets, every limit
  that the firmware put in the way. That is what such a policy fails at later, on the table.
- Proof with machine A: a published LeRobot policy or a plain controller that reaches a point in MuJoCo is run
  against both; the report says what the electronics change, and by how much. Speed is measured, whatever it is.
- `nihilo fit <record>`: parameters of friction, inertia, resistance and delay from a record of a real machine, with
  their uncertainty. Tried on records of a simulated one whose parameters are hidden.

## 3. What happens in the field comes back (`field`) – taken by parts-motion

Section 1.4 of CHARTER.md, the part of it that nothing does yet.

- A black box in firmware, a package without parts (contract C11): a ring of the last seconds in RAM with
  time, inputs, measured values, commands and events, held over a reset, kept with `hal_store.h` when
  something goes wrong, given out over the serial port, USB or CAN. Its cost in time and memory is
  measured and stands in its package.
- `nihilo replay <file>`: the record becomes a scenario, stimuli and commands at the times they had;
  the simulated device runs through it; the report names the first moment at which device and simulation
  part, by which quantity and how much, and what in the design explains it best: tolerances, a supply, a
  temperature. Without a difference it says that, too.
- Proof without a real board: a second simulated device with a hidden defect (a worn capacitor, a cable of 3
  ohm, a magnet out of centre) writes the record, and the replay against the good one has to point at
  the right part. Ten defects, five of them of machine B.
- The scenario stays in the project as a test: what happened once is checked for ever.

## 4. The way in (`shell`) – taken by parts-io

- `nihilo init --from <name>`: templates that build and pass at once, taken from the examples: battery sensor,
  bus servo controller, motor joint, machine of several units. Each holds an AGENTS.md that is right for it.
- `nihilo diff <old> <new>`: what changed between two states of a project in the words of the device: parts,
  connections, price, size, promises, measured behaviour. For whoever has to approve it.
- A plugin for coding agents: the MCP server, the guide and the way of working in one step, for Claude Code
  and Codex.
- The page of the finished device shows a machine moving: bodies, joints, torques over time, beside the
  boards; read only like all of it.

## 5. More Arm chips (`chips`)

When the STM32 of the plan run and pass the suite of driver tests: those that others build robots with. First
STM32F405 (Cortex-M4F, common in published motor controllers), then STM32H743 (M7), RP2350 (two M33 and
programmable pins). Each the way of the first ones: pins from the data of the maker, model, drivers, QEMU or the
example programs of the maker as judge. One that is whole is worth more than three that begin.

## 6. Radio (`network`)

After the ESP32-C3 is done, see `esp32.md`, number 5.

## 7. A board for the main computer (`brain`)

What walks or grasps with a camera has a computer that runs Linux, a joint for every motor and something
between them. That board is always one's own: a carrier for a compute module, buses to the joints, power, an
inertial sensor, the stop.

- The module (Raspberry Pi CM5 first, Jetson Orin Nano second) is a part that is bought: its connectors with
  every pin from the maker's table, its supplies and their order, its heat. Its software is not simulated; in
  `nihilo sim --live` a program on the computer of the user takes its place.
- Pairs of wires with an impedance: width and gap from the build of the board, both ways of equal length, no gap in the
  plane below, vias in pairs, checked by a law of its own. USB 2.0 first, then USB 3, PCIe and camera
  links. A field solver of others is the judge of the impedance.
- Proof: `examples/brain` with CM5, two CAN FD buses, USB, an inertial sensor and the supply from 24 V, routed by the
  program, every pair within 10 % of its impedance, KiCad without an error.

## 8. Boards from the shelf (`bench`)

Nobody who tries Nihilo has a board of ours on the table. They have a development board from a shop and two or
three modules on wires. Let that be the first step: the same source, the same firmware, the same simulation, real
hardware within the hour, the board of one's own afterwards. It is also the only way to learn how far the
simulated chips are from real ones, which nobody has measured yet.

- Facts, pins and the order of what to measure: `examples/truth/README.md`. Two comparisons need no purchase, begin with
  them: recordings of a real STS3215 and timings of a real CH32V003, both published (named there).
- `registry/board/*`: NUCLEO-G431RB, a compact ESP32-C3 whose socket leads to the chip's own USB (Waveshare ESP32-C3-Zero;
  that of the DevKitM-1 does not), the CH32V003F4P6 evaluation board of WCH. A board that is
  bought is a part with a chip in it, its clock, lamp, button, the serial line to the computer and its headers, each
  pin from the maker's own schematic. A device made of one is checked, simulated and flashed like any other;
  `fab` does not make a board for it but a wiring list and a shopping list.
- `nihilo flash` through what is on the board: ST-LINK, the USB of the C3, WCH-LinkE. It names the program that has
  to be installed and what to do when the board does not answer.
- `examples/truth`: one firmware for all chips that measures itself and prints lines: cycles of loops of different
  kinds, wait states, the way into an interrupt and out of it, wake-up, the converter's time and scatter, edges
  of I2C, SPI, serial and PWM. `nihilo sim` prints the same lines; `nihilo compare <record>` lays the two side by
  side and says what differs by more than it may.
- `docs/TRUTH.md`: for somebody who has never soldered. What to buy, with numbers and prices, what to plug where,
  which command, what to expect, which file to send back.
- Proof without hardware: the record of a simulated chip whose tables were bent on purpose; the comparison finds
  every bend and names it.

## 9. What breaks (`faults`)

**Worked out in [faults.md](faults.md)**, with twelve small devices whose answer is known in `plan/faults/devices/` and the
count of the faults in `plan/faults/count.py`. Taken by the session `reader-sim`, which knows how the circuit is computed.

Whoever builds something that heats or moves has to answer one question: what happens when one part of it fails?
In the industry people fill tables with that for weeks, by hand and from memory. Nihilo can play every row.

- Every single fault of the finished device, derived from its netlist: a part open, two neighbouring pins shorted, a
  transistor that stays on, a pin of the controller stuck high or low, a controller that freezes at the worst
  moment, a clock that stops, a wire of a cable cut or touching the next one, a sensor that says something plausible and
  wrong. `lab/src/plan/faults.rs` knows about half of these for the factory test; the rest is new.
- The source says what must hold in spite of any one of them, and only that is judged: `safety { mat ..55C;
  angle elbow -100deg..100deg; stop within 300ms }`. Everything else may fail then. The words are agreed with `machine`.
- The verdict of each fault: harmless; noticed, and safe; safe, but nobody was told (the second fault comes later);
  dangerous, with the moment, the quantity and the part. A machine of several boards counts as one device.
- Thousands of runs: from snapshots, faults with the same effect together, the most dangerous first. The report says how
  many were played, how long it took, and what was left out.
- `build/fab/report/faults.md` and `.json`, a table in the words of the trade. It claims no norm: it is not a
  certificate, and says so.
- Proof by devices whose answer everybody knows: a heater with one switch (a shorted transistor is dangerous), the
  same one with a thermal fuse (it is not), an emergency stop with one channel and with two, a gate without
  a resistor that holds it down, a watchdog that hangs with its program. Then the machines A, B and C.

## 10. A machine that walks (`walk`)

The bodies of `nihilo-motion` hang on joints and touch nothing. People who train walking machines have a simulator
for ground and contact already, MuJoCo, and nothing that knows what is inside a joint. Put the two together.

- MuJoCo moves the bodies and `nihilo step` moves everything else: at each millisecond angles and speeds go in, torques
  come out, of real drivers with real firmware on a real bus and a battery that sags. A small Python package, the
  policy or controller stays as it was.
- The robot: a published small biped or quadruped with bus servos (the STS3215 of machine A is common there), if its licence
  allows; else one of our own with ten joints and a plain gait. No files without a licence.
- The report: the same gait with the ideal joints of the simulator and with ours, side by side: does it still walk, how
  far does each joint lag, what the bus, the battery and the heat of the servos have to do with it. Which one
  number of the electronics has to change so that it walks again.
- Fast enough to be used: say how many times real time with 10, 12 and 14 joints, whatever it is.

## 11. Circuits that are right (`blocks`)

There are more than 300 parts now, and only two modules made of them. Whoever designs a device today reads four datasheets
for a supply of 5 V, and the reviews of our own boards show what is forgotten then: the clamp, the capacitor of the charge
pump, the resistor at the gate, the diode for the reversed plug. A module that has been through a review says all that in
one line: `buck: Buck24to5(amps: 2A)`.

- `registry/block/<name>/`: a `module` with ports, a brief that says what it bears, parameters where a design has a choice
  (voltage, current, address, termination), its `layout` rules, the price at 100 pieces. Whatever a parameter changes (inductor,
  resistor, copper) follows from a formula that the package names, not from a table of guesses.
- The first twenty, in this order. *Supply:* an input of 9 to 28 V with fuse, reversed plug, surge and inrush; 24 V to 5 V and to
  12 V, 3 A each; 5 V to 3.3 V; two supplies of which the higher one feeds; one lithium cell with charger, protection and gauge; 5 V from
  USB-C with data and their protection; what motors feed back into a supply that cannot take it. *Stop:* a stop with two
  channels and a way to ask whether both work; a watchdog that cuts a supply; a limit of temperature that needs no
  program. *Bus:* CAN FD, RS-485, servos on one wire with 12 V beside it, each with protection and termination. *Drive:* a half
  bridge with its driver, three of them with shunts, a brushed motor of 5 A, a valve or relay with its diode. *Sense:* a
  thermistor whose broken wire is told, a load cell, a shunt that measures both ways, an encoder on a shaft.
- Take from `examples/arm-driver` and `examples/joint24` what their reviews have made right (plan/reviews), and let those
  boards use the blocks then: a block that no device uses is a guess.
- Proof for each: a device beside it that does what the brief says at both ends of every limit; the attacks survived
  (reversed, 1.5 times the voltage of the plug beside it, hot plug, short at the output, unplugged under load); `fab --draft` without a finding;
  each part taken away in turn, and a test must fail. Compare the quiet numbers (ripple, efficiency, temperature) with the
  datasheet's example circuit and name the page.
- `nihilo explain` lists the blocks before the parts, and the template's AGENTS.md says to look there first.

## 12. Two grounds (`isolation`) – not before this plan has ended

A device has exactly one net of kind `ground` today; the checks, the simulator, the pours and the machine all lean on it.
So nothing that separates two of them is in the registry: ADUM1201, ISO7741, ISO1540, ISO1050, ISO1042, optocouplers across
a barrier, isolated supplies. Long cables between machines and everything beside mains need them. What it takes: `ground` with a
name, each supply tied to one of them, rule of voltage across a barrier (creepage and clearance by the voltage that it stands),
two pours that never come near each other, a simulator that lets the second ground float with the leakage and the capacity
of the barrier, and an attack that pulls the two apart. Nobody begins this in the last day: it touches every crate.

## 13. Boards of others with four layers (`read`)

`decompile` reads two layers of copper and refuses more (D005), so what `fab` writes for a board of four layers does not come
back, and neither does nearly any published board for a motor: those have four or six. It also gives every board back
as a rectangle, although the source can say circles, polygons and cut-outs by now.

- `crates/nihilo-decompile`: the copper of any number of layers (`layers.rs`, `board.rs`, `lands.rs`, `nets.rs`), the order
  of the inner ones from their names, X2 attributes or the maker's notation; nets through all of them; planes told from
  tracks. The source puts ground on every layer inside: where a board has something else there, a supply or tracks, that is said by
  name, and the nets are right all the same. Outline, cut-outs and screw holes as far as the source can say them.
- Proof: the round trip of the boards of this repository with four layers: same nets, same parts, `check` and `fab`
  pass on what came back. Then two published boards for motors whose licence allows it, read from their factory files alone: nets
  compared with the maker's own schematic, and what could not be read is named. Files of others stay out of the repository.
- No photographs, no scans.

## 14. A rod to the elbow

With the elbow's drive at the shoulder and a parallelogram to the forearm, an arm of the same drives lifts about three times as
much. The description of a machine knows only trees of joints: it needs closed loops, in `dynamics` as well.
