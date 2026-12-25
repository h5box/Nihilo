# Nihilo

A compiler for hardware, made for AI agents. You write a device, or a machine of several boards, motors and joints, as text: circuit, board, enclosure, links, cables, firmware, and what it has to do. `nihilo` makes two things of it:

- **A program that behaves like the finished device.** The real firmware runs on the simulated circuit, motors turn, arms move. Every demand is a test that can fail.
- **A folder for the factory**: board files, lists of parts and places, enclosure and brackets, firmware, a test jig and a report.

There is no editor to draw in. The agent changes the text, reads the diagnostics and compiles again. A person looks at the result and decides whether to spend money on it.

[中文](README.md)

## What is real and what is not

| | |
|---|---|
| Ran on a real chip | Only the ESP32-C3, on a board from a shop: {CHIP_RECORDS} records, and long runs of {CHIP_HOURS} hours in all. The firmware of the arm board answered 27 questions there with the same bytes as in the simulation. The chip also found a driver that was right in the simulation and lost data in reality: [docs/TRUTH.md](docs/TRUTH.md) |
| Ran on real computers | Linux on x86-64 and one with Windows 11. macOS and Linux on ARM only on the machines of GitHub |
| Compared with the work of others | The circuit with ngspice, instructions with QEMU, boards with KiCad, solid parts with OpenCASCADE, arms with MuJoCo, and measurements that others have published. The published firmware of three motor controllers, ODrive, moteus and KRC, turns simulated motors without a byte changed. LeRobot, unchanged too, moves the simulated arm |
| **Not yet** | **No board of ours has been through a factory.** Firmware for the other six microcontrollers has never run on a real chip. Motors, arms and machines have moved in the simulation only |

[docs/LIMITS.md](docs/LIMITS.md) says what is not modelled, [docs/ESTIMATES.md](docs/ESTIMATES.md) which numbers are estimates, [docs/STATUS.md](docs/STATUS.md) what was tried. Read them before you order anything.

## Install

Firmware and simulator are compiled with clang. Install clang and lld, version 18 or later:

| System | Command |
|---|---|
| Ubuntu 24.04 | `sudo apt install clang lld` |
| Windows 10, 11 | `winget install LLVM.LLVM` |
| macOS | `brew install llvm lld`; the clang of Xcode cannot compile for microcontrollers |

If it is somewhere else, name it in the environment variable `NIHILO_CLANG`.

Then `nihilo` itself. If the [releases](../../releases) have an archive for your system, unpack it and use it. Otherwise clone this repository and compile it there, with Rust 1.89 or later, on Windows also with the C++ part of the build tools of Visual Studio, which the installer of Rust offers:

```bash
cargo install --locked --path crates/nihilo
```

That takes some minutes. `nihilo` is one program with all parts and all documents inside.

## A walk

Start a project from an example that works: a climate monitor on USB-C, with a display, a buzzer, a button and a serial port.

```bash
nihilo init monitor --from sentinel
```

```bash
cd monitor
```

The static checks take some hundredths of a second:

```bash
nihilo check
```

Run the real firmware on the simulated circuit and hold it to its promises. The first time the simulator has to be compiled, about half a minute:

```bash
nihilo sim
```

```text
{SIM_OUTPUT}
```

Lay out the board, build the enclosure, attack the device, plan the production test. The files for the factory are written only if everything passes. That takes minutes for a small board and hours for one of a robot:

```bash
nihilo fab
```

```text
{FAB_OUTPUT}
```

For a first look take `nihilo fab --draft`. A small board has its pictures, size and price in less than a minute; then it computes how many assembly mistakes the test would find, unless it expects more than a minute for that: `nihilo fab` does it in any case.

Look at the result. This writes `build/view.html`, a page with board and enclosure in 3D, waveforms, cost, and what nobody has verified:

```bash
nihilo view
```

Other beginnings: without `--from` a light that blinks, `battery` a thermometer with a display and a lithium cell, `wifi` a lamp on the network, `lever` a small machine of two boards, a cable and a joint.

## Commands

| Command | What it does |
|---|---|
| `init` | Start a project: a small device that works, and instructions for the agent |
| `parts` | Find parts by what they can do: `nihilo parts "transistor volts>=60V amps>=20A"` |
| `add` | Bring a part in; supply and buses are wired by their electrical types |
| `check` | Static checks: voltages, currents, buses, pins, sizes, and whether anything can stay alive after the emergency stop |
| `sim` | Run the real firmware on the simulated circuit, scenario by scenario. `--live` keeps pace with the clock, and other programs can talk to its serial ports |
| `evolve` | Try other parts and values where the source allows it; list the variants that no other beats |
| `redteam` | Attack the simulated device: supply, sparks, heat and cold, power cuts, disturbed buses, wrong wiring, the clock that begins anew after 49.7 days; for a machine also cut cables, loose joints, blocked joints and the emergency stop |
| `faults` | Break every part once: does a promise of `safety` break, and is anybody told? |
| `firmware` | Compile the firmware alone and say which command writes it into the chip, for a board that you have |
| `fab` | From the layout to the test jig: make it, check it, write the files for the factory |
| `deploy` | Make sure that the files are those that were checked, and prepare the order; a person places it |
| `view` | The page for people |
| `diff` | What changed between two states of a project: promises, price, size, parts, connections, firmware. `--measured` simulates both and compares the numbers |
| `solids` | Write brackets, links and housings as STEP and STL |
| `motion` | What every joint has to hold, and the machine as a file for MuJoCo and as URDF |
| `step` | Let another program move the simulation on, step by step, to train or to control; `python/nihilo_gym` makes an environment of Gymnasium of it |
| `fit` | Find stiffness, friction, inertia and delay of the joints of a robot from a record, with their uncertainty |
| `compare` | Lay what a real device wrote to its serial port beside what the simulated one writes |
| `replay` | Play the record of a real black box to the simulated device: when the two part, in what, and which number of the design explains it best |
| `decompile` | Turn the factory files of an existing board into a project |
| `explain` | Look up a diagnostic code, a part, a word of the language or a document |
| `mcp` | Serve the commands to an agent |

Every command has `--help`, and `--json` prints one JSON object instead of text.

## For agents

`nihilo init` writes an `AGENTS.md` into the project: the way from one sentence to the files for the factory. An agent uses the command line, or MCP, which offers every command but `step` as a tool:

```json
{ "mcpServers": { "nihilo": { "command": "nihilo", "args": ["mcp"] } } }
```

Read `nihilo explain workflow` first, then `nihilo explain language`; for a part of your own `nihilo explain packages`.

## Robots

None of these has been built. When somebody presses the emergency stop, an arm falls.

| | What it is | How far it is |
|---|---|---|
| [arm-driver](examples/arm-driver) | Board for the desktop arm SO-101: six bus servos, USB, an emergency stop that needs no firmware | {STATE_ARM_DRIVER} |
| [joint24](examples/joint24) | A joint for 24 V: brushless motor, magnetic encoder, CAN FD, 10 A for good, four layers | {STATE_JOINT24} |
| [arm6](examples/arm6) | Arm with six joints: three of those above, three servos, and a hub | {STATE_ARM6} |
| [brain](examples/brain) | Carrier for a Raspberry Pi CM5: two CAN FD buses, USB, inertial sensor, emergency stop, 24 V | {STATE_BRAIN} |
| [walker](examples/walker) | Biped of ten bus servos: MuJoCo has the bodies and the ground; servos, bus, board and firmware run here | {STATE_WALKER} |

How a controller does on the whole arm: [docs/CONTROLLER.md](docs/CONTROLLER.md).

## What it can do and what it cannot

- Seven microcontrollers: CH32V003, ESP32-C3, STM32G031, STM32G431, STM32G474, STM32F405, RP2354A. A device may have several, each with its own firmware. The radio of the ESP32-C3 is not used; a module that brings its firmware along does WLAN. No mains voltage.
- Boards with two, four or six layers; enclosures and brackets printed or milled. The files follow the rules of JLCPCB. Prices for four and six layers are estimates, and nobody has ordered with these files.
- {PARTS} order numbers that you can buy, each with its datasheet and a price with a date, and things that exist only in the simulation: USB host, terminal, router, load. Common circuits (RS-485, CAN, a supply of 3.3 V) take one line. What is missing you write in the project: `nihilo explain model`.
- Emergency stop: Nihilo searches for a way in which something stays alive after the button is pressed, and says if it found none. That does not replace a person who knows safety. When you switch on a machine that moves, stand back and keep a hand on the switch of the supply.
- A whole machine runs slower than reality: one second of the arm with six joints takes a core about {ARM6_SECONDS} s, of one joint {JOINT24_SECONDS} s, of the servo board {ARM_DRIVER_SECONDS} s.
- It asks no supplier. Prices and stock are those of the day that each package names. Nothing is ordered by itself.
- A project is a program: the models it brings along are C, compiled and run on your computer. Read a project of somebody else before you run it.

Where this is going: [CHARTER.md](CHARTER.md).

## What is in the repository

| Directory | |
|---|---|
| `crates/` | The compiler; [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) says how it is divided |
| `registry/` | Packages of parts: electrical types, footprints, prices, models, drivers |
| `examples/` | The machines above; `sentinel` (the device of the walk), `wifi-lamp` (a server switches it) and `room-climate` (reports over MQTT), `lever` (two boards, one joint); `blocks` (small devices made of finished circuits); `truth` (programs that measure their own chip, and what a real one answered); [`blind`](examples/blind) (devices that agents made from one paragraph without having seen Nihilo before, and that others judged) |
| `python/` | The interface for training |
| `docs/` | [Language](docs/LANGUAGE.md), [packages](docs/PACKAGES.md), architecture, [rules of the factory](docs/FAB.md), [physics](docs/PHYSICS.md), [diagnostics](docs/DIAGNOSTICS.md), status, limits, estimates, what a real chip said |

Who only wants to use Nihilo does not need the tests. Who changes it:

```bash
cargo test --workspace
```

That is about eight minutes of compiling on four cores and hours of tests; day by day name the one you need with `-p` and `--test`. ngspice, QEMU, KiCad, MuJoCo, gerbv and OpenCASCADE are referees in tests only. `tools/setup.sh` installs them on Ubuntu; a test whose referee is missing says so and is skipped (`-- --show-output` shows it).

## Licence

[Apache License 2.0](LICENSE): anybody may use, change and sell it. Pass on the licence and [NOTICE](NOTICE), and mark the files that you changed. There is no warranty. NOTICE names the parts that come from others and their licences.

What you make with it is yours: nothing obliges you to publish the sources or the factory files of your device. Firmware contains drivers from `registry/`, which are under Apache-2.0 as well: pass on the licence and NOTICE with it.
