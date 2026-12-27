# Acceptance

## What came out, 25 December

Run on the eleventh train (473a028c9), whose devices, packages and firmware are those of the last state of the day. The project goes on for a week, so `plan/` stays until then; what failed here
stands in [first-train.md](first-train.md) and [findings.md](findings.md) with the session that takes it on.

| line | result |
|---|---|
| README.md on an empty machine | every step works; the five beginnings pass `check` and `sim`; `sentinel`, `room-climate` and `wifi-lamp` end with a package. Of 55 commands typed wrongly 7 get an answer that leads astray (findings.md) |
| A `examples/arm-driver` | **not kept.** `check` and `sim` pass and an unmodified LeRobot moves the arm within 0.22 degrees of MuJoCo; 2 of 472 attacks fail, so no package |
| B `examples/joint24` | package, KiCad finds nothing, torque within 1 %, 217 of 252 attacks without a trace, 32 with a recovery, 3 not judged. One is called harmless that is not for long: ripple at 10 kHz. Its test of finished boards finds 56 % of 888 mistakes, and never moves the motor |
| B ten minutes at 10 A | driver 77 °C, 79 °C for good, in a room of 40 °C |
| C `examples/arm6` | `check` 13.5 minutes, no way past the stop found for the three large joints; `sim` keeps all promises, about 200 times slower than reality. **Not kept:** no whole `fab` of its hub has ended |
| `examples/brain` | **not kept.** 6 of 349 attacks damage a part, and its `fab` cannot end |
| KRC and moteus | both published images turn the simulated motor (126 s and 202 s of test) |
| parts | 677 numbers that can be ordered, 367 packages, all green; 24 drawn by lot were right in all pins and pads |
| three exams | 127 devices with a mistake: 101 refused, 12 only mentioned, 2 named in LIMITS.md, 10 missed, 2 not judged. Of 29 that were meant to be right 12 are refused; seven of those do have a small fault that their author had not seen, five are refused for no good reason |
| devices from a wish | 6 of 7 fit. **The seventh passed and should not have** |
| the search behind a stop | 7,096 random machines and 84 by hand: nothing missed; 73 of 2,384 right places refused |
| the same bytes twice | two whole `fab` of `examples/sentinel` with empty caches, the second on one processor: 51 files, no byte differs |
| one computer with Windows 11 | 13 steps like a user's: 201 files as on Linux, byte for byte. No device with an Arm chip was among them, and none can be simulated on Windows yet: a function is missing in our header |
| a real ESP32-C3 | five programs of `examples/truth` say what the simulation says or what stands in docs/TRUTH.md; 14.1 hours in six runs without a wrong answer |

## What has changed since, 26 December

The state of a097bb619, all sixteen parts of its tests green, and in `main`. Only what somebody saw who had not written it; the rest waits.

| line | then | now |
|---|---|---|
| commands typed wrongly | 7 of 55 led astray | those seven lead on, and so do ten new ones |
| A `examples/arm-driver` | 2 of 472 attacks fail | played again from the beginning and to its end: 2 of 512 attacks fail, the corners of all tolerances, 11.39 V for the servos where 11.5 V are promised. 20 faults of single parts break its safety, 16 of them leave the servos on after the stop: it has one channel. No package. On 27 December the whole `fab` went to its end, with a second way to switch off: 572 attacks survived, 4 not judged, a package of 60 files |
| B `examples/joint24` | 217 of 252 attacks without a trace | has relays that make brakes of its motor: 277 attacks, 240 without a trace, 34 with a recovery, 3 that nobody could judge, none that damages. Turned from outside at 120 turns/s the contacts take 53 to 76 A, and their document allows 25. `fab` refuses its files: three times for faults of the simulation (rows 254, 255 and 257 of [the table](reviews/blind/README.md)), once for a fault of the board, three signals with too low a level |
| C `examples/arm6` | falls after the button: the hand hits the table with 4 m/s, the shoulder turns with 635 degrees/s | sinks: the shoulder turns with 8 to 17 degrees/s in the scenarios `stop` and `cable-cut`; the hand meets the table with 0.27 to 0.61 m/s, reckoned again beside its author (who has 0.25 to 0.6), and with 0.87 m/s and 0.13 J if the gears lost nothing |
| C a second of it | about 200 s of one core | about 100 s |
| `examples/brain` | 6 of 349 attacks damage a part | none of 355 does; 81 need a recovery, 30 nobody could judge. Of 644 kinds of single faults one is dangerous: the two pins of its stop socket touching each other |
| seven hard boards, laid out twice | 6 of 14 complete | 14 of 14 |
| devices from a wish | 6 of 7 fit | 8 of 9: a greenhouse window and the main board of a walking duck came, both with remarks; the car is still unfit in its third version, by one fault of its firmware |
| four systems | none could simulate an Arm chip on Windows | the same 813 files on Windows, macOS and both kinds of Linux, byte for byte, Arm chips among them |
| parts | 677 numbers, 367 packages | 683 numbers, 372 packages |
| real chips | the ESP32-C3 only | an RP2040 as well, the first Arm chip: 51 of 67 short sequences took exactly the cycles of the simulation, and all 67 do since its model was corrected by what it said. Its drivers ran there at the first try without a wrong byte |
| programs of others | | four examples of ESP-IDF, TinyUSB, the SDK of the RP2350 and the firmware of the ODrive run unchanged on GitHub in every train |

## What was asked for

This is what is run at the end, on 25 December from 11:00 UTC on, by people who have written none of it: a fresh
checkout of the main line, four cores, `tools/setup.sh`, `cargo build --release --locked -p nihilo`, and then nothing
but the commands below. Whoever owns a line sees to it that the command exists under this name, ends with code 0 and
prints what is asked for. A line that cannot be kept is said now, not at the end; what is missing then stands in
docs/STATUS.md and in the report to the user.

### Who runs it

Nobody accepts what they have written. Sessions of ours run these lines that had no hand in it; whoever wrote it repairs, and only that. The commit is that of the eleventh train as it was pushed; the coordinator names it by
letter, about 12:00 UTC on 25 December. A fresh clone in a new directory, a release build, an empty `NIHILO_CACHE`, `tools/setup.sh`'s Python, and nothing but the commands of the line. The answer is a letter to the coordinator, 25 lines at
most: commit, commands, exit codes, how long, the numbers asked for, and everything that surprised you, also what the page of the example promises and does not keep. By 13:45 UTC. A whole `fab` of a large board takes one to two hours of
four cores: start it first.

| session | line |
|---|---|
| `cortex` | README.md on an empty machine; `nihilo init` for each chip there is, changed by one wish, to a draft package; `explain` for every topic and code, and forty commands typed wrongly: does each answer lead on? `redteam` and `fab` of `examples/room-climate`, `wifi-lamp`, `sentinel` |
| `parts-motion` | C `examples/arm6`: `fab` and `solids` |
| `parts-signal` | `examples/walker` and `python/nihilo_gym` by their own pages; `examples/lever`: `sim`, with the wire cut, `fab` |
| `stm32-motor` | `examples/brain`: `check`, `sim`, `redteam mad`, `fab`, KiCad over the package |
| `parts-power` | B ten minutes at 10 A; `sim` against `sim --exact` on every device of `examples/`: every number that differs by more than docs/STATUS.md says |
| `reader-sim` | C `examples/arm6`: `check`, `motion` with MuJoCo, `sim` with every scenario, the check of the stop against `plan/stop`'s list and against six machines of your own |
| `parts-base` | B `examples/joint24`: `check`, `sim`, `redteam`, `fab`, KiCad over the package; `decompile` of the factory files of `examples/sentinel` and of one board of others, the result through `check` |
| `parts-io` | B the published image of KRC turns the motor; `examples/truth`: every page followed as far as one gets without the boards; ten foreign firmware images that are free to use |
| `runtime` | A `examples/arm-driver`: `check`, `sim`, `redteam`, `redteam mad`, `fab` |
| `stm32-comms` | A its README.md step by step with an unmodified LeRobot, then the four trials without a runaway |

Parts, drivers on every chip and instructions against QEMU: GitHub. The packages for four systems, both exams, the blind devices, the same bytes twice here and once on GitHub: the coordinator.

### 1. Three machines

| command | what has to come out | whose |
|---|---|---|
| `nihilo -C examples/lever sim` | `touched` and `falls` pass; with the wire of the signal cut, `touched` fails and names what is cut | `machine`, `runtime`, `dynamics` |
| `nihilo -C examples/lever fab` | a package with both boards, the cable to cut and one list of what to buy | `machine` |
| **A** `nihilo -C examples/arm-driver check`, `sim`, `redteam`, `fab` | no error; the package has a price for the board and one for the servos | `arm` |
| **A** the steps of `examples/arm-driver/README.md`, by somebody who did not write them | an unmodified LeRobot calibrates, reads and moves the simulated arm through the USB port of the board; 1 degree from MuJoCo at most; a cut bus, a blocked servo, a low supply and the emergency stop end without a runaway | `arm` |
| **B** `nihilo -C examples/joint24 check`, `sim`, `redteam`, `fab` | no error; torque at stall within 5 % of the formula; four layers, routed by the program, KiCad without an error; every remark of `reviews/joint24.md` repaired or answered in docs/JOINT.md | `joint` |
| **B** one test with the published image of KRC | firmware of others, unchanged, turns the simulated motor | `stm32-motor` |
| **B** ten minutes at 10 A | the hottest part, from the physics stage, with the copper as it was routed | `power-physics` |
| **C** `nihilo -C examples/arm6 check` | load of the bus, sums of currents, holding torques (with six joints B in place of three it says that the shoulder cannot hold them), and the proof of the stop with what it rests on | `machine` |
| **C** `nihilo -C examples/arm6 motion` | MJCF that MuJoCo loads, with the same holding torques | `machine`, `dynamics` |
| **C** `nihilo -C examples/arm6 sim` | six axes, three joints B with their own firmware and three servos, follow a path as the hub says; one is blocked, one cable is cut, the stop is pressed. How many times slower than reality is said, whatever it is | `machine`, `runtime`, `joint`, `arm` |
| **C** `nihilo -C examples/arm6 fab` | packages of all boards, cables, bodies, one list of what to buy with its price | `machine`, `layers`, `solids` |

### 2. Parts and chips

- `cargo test --release -p nihilo --test packages` is green over the whole registry: pins, limits and scenarios, each read a
  second time by somebody else. At least 300 numbers that the assembler sells. An audit of 24 packages drawn by
  lot, against the datasheets, tells how many numbers are wrong; the figure goes into the report. (`parts-*`)
- One program for each driver runs on CH32V003, ESP32-C3, STM32G431, STM32G474 and STM32G031; what a chip lacks is
  listed by name. Instructions and exceptions as in QEMU. (`stm32-comms`, `esp32`, `cortex`, `cpu`)

### 3. It says what is wrong, and only that

- The exam of `exam.md` once more: 52 devices with one mistake each, four without. Then a second one, with motors, batteries, gate
  drivers, cables and machines, of which nobody here has seen anything. Not one correct device is rejected.
  (`power-physics` for `redteam`, `parts-base` for `check`, `reader-sim` for `sim`, `placer` for boards)
- `sim` and `sim --exact` agree on every device of the repository within what docs/STATUS.md says.
- Six devices or more, described in one or two sentences each, are designed by agents that have only the program and
  its documents. Somebody else judges them against the wish, with ngspice, KiCad and the datasheets. Where the program says that
  it is good and the judge says that it is not, that is the worst result there is. (all)

### 4. The repository

- The main line is green on GitHub, the release builds from a fresh clone, README says in ten minutes what one can do.
- docs/STATUS.md names everything that was not verified. One real ESP32-C3 on a bought board is all the hardware that has been
  tried; no board of ours has been made, and that stands at its top.
- The same source gives the same bytes: twice here, once on GitHub.
- `plan/` is gone. What stays true of it is in `docs/`.
