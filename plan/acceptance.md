# Acceptance

This is what is run at the end, on 25 December from 11:00 UTC on, by people who have written none of it: a fresh
checkout of the main line, four cores, `tools/setup.sh`, `cargo build --release --locked -p nihilo`, and then nothing
but the commands below. Whoever owns a line sees to it that the command exists under this name, ends with code 0 and
prints what is asked for. A line that cannot be kept is said now, not at the end; what is missing then stands in
docs/STATUS.md and in the report to the user.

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
