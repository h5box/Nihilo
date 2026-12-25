# Acceptance

This is what is run at the end, on 25 December from 11:00 UTC on, by people who have written none of it: a fresh
checkout of the main line, four cores, `tools/setup.sh`, `cargo build --release --locked -p nihilo`, and then nothing
but the commands below. Whoever owns a line sees to it that the command exists under this name, ends with code 0 and
prints what is asked for. A line that cannot be kept is said now, not at the end; what is missing then stands in
docs/STATUS.md and in the report to the user.

## Who runs it

Nobody accepts what they have written. Each of you has four cores of your own, so on 25 December, from the train that arrives after
11:00 UTC on (the coordinator names its commit), every session takes the line beside its name: a fresh clone in a new directory, a release
build, an empty `NIHILO_CACHE`, `tools/setup.sh`'s Python, and nothing but the commands of the line. The answer is one letter of 15 lines at
most: commit, commands, exit codes, how long, the numbers asked for, and everything that surprised you, also what the page of the example
promises and does not keep. You repair nothing; the owner does. By 13:30 UTC.

| line | run by |
|---|---|
| `examples/lever`: `sim`, with the wire cut, `fab` | `parts-signal` |
| A `examples/arm-driver`: `check`, `sim`, `redteam`, `fab` | `parts-power` |
| A its README.md step by step with an unmodified LeRobot, then the four trials without a runaway | `esp32` |
| B `examples/joint24`: `check`, `sim`, `redteam`, `fab`, KiCad over the package | `reader-sim` |
| B the published image of KRC turns the motor | `cortex` |
| B ten minutes at 10 A | `parts-base` |
| C `examples/arm6`: `check`, `motion` with MuJoCo, the proof of the stop against `plan/stop`'s list | `router` |
| C `examples/arm6`: `sim`, every scenario | `parts-io` |
| C `examples/arm6`: `fab` and `solids` | `stm32-motor` |
| `examples/walker` and `python/nihilo_gym` by their own pages | `parts-motion` |
| `examples/brain`: `check`, `sim`, `fab`, KiCad over the package | `joint` |
| `examples/truth`: every page followed as far as one gets without the boards | `stm32-comms` |
| `sim` against `sim --exact` on every device of `examples/`, every number that differs by more than docs/STATUS.md says | `power-physics` |
| `decompile` of the factory files of `examples/sentinel` and of one board of others, the result through `check` | `layers` |
| `redteam` and `fab` of `examples/room-climate`, `wifi-lamp`, `sentinel` | `machine` |
| `nihilo init` for each chip there is, changed by one wish, to a draft package | `placer` |
| `explain` for every topic and code, and forty commands typed wrongly: does each answer lead on? | `arm` |
| the packages for four systems: each unpacked and `init`, `sim`, `fab --draft` in a path with Chinese signs | `solids` runs, the coordinator repeats Windows on a real computer |
| parts, drivers on every chip, instructions against QEMU | GitHub |
| both exams, the blind devices, a newcomer with README.md alone, the same bytes twice here and once on GitHub | the coordinator and assistants |

## 1. Three machines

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

## 2. Parts and chips

- `cargo test --release -p nihilo --test packages` is green over the whole registry: pins, limits and scenarios, each read a
  second time by somebody else. At least 300 numbers that the assembler sells. An audit of 24 packages drawn by
  lot, against the datasheets, tells how many numbers are wrong; the figure goes into the report. (`parts-*`)
- One program for each driver runs on CH32V003, ESP32-C3, STM32G431, STM32G474 and STM32G031; what a chip lacks is
  listed by name. Instructions and exceptions as in QEMU. (`stm32-comms`, `esp32`, `cortex`, `cpu`)

## 3. It says what is wrong, and only that

- The exam of `exam.md` once more: 52 devices with one mistake each, four without. Then a second one, with motors, batteries, gate
  drivers, cables and machines, of which nobody here has seen anything. Not one correct device is rejected.
  (`power-physics` for `redteam`, `parts-base` for `check`, `reader-sim` for `sim`, `placer` for boards)
- `sim` and `sim --exact` agree on every device of the repository within what docs/STATUS.md says.
- Six devices or more, described in one or two sentences each, are designed by agents that have only the program and
  its documents. Somebody else judges them against the wish, with ngspice, KiCad and the datasheets. Where the program says that
  it is good and the judge says that it is not, that is the worst result there is. (all)

## 4. The repository

- The main line is green on GitHub, the release builds from a fresh clone, README says in ten minutes what one can do.
- docs/STATUS.md names everything that was not verified. One real ESP32-C3 on a bought board is all the hardware that has been
  tried; no board of ours has been made, and that stands at its top.
- The same source gives the same bytes: twice here, once on GitHub.
- `plan/` is gone. What stays true of it is in `docs/`.
