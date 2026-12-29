# Nihilo

A compiler for hardware, made for AI agents. You write a device, or a machine of several boards, motors and joints, as text: circuit, board, enclosure, links, cables, firmware, and what it has to do. `nihilo` makes two things of it:

- **A program that behaves like the finished device.** The real firmware runs on the simulated circuit, motors turn, arms move. Every demand is a test that can fail.
- **A folder for the factory**: board files, lists of parts and places, enclosure and brackets, firmware, a test jig and a report.

There is no editor to draw in. The agent changes the text, reads the diagnostics and compiles again. A person looks at the result and decides whether to spend money on it.

![A climate monitor, the board of a robot's joint, an arm with six joints](docs/pictures/front.jpg)

From left to right a climate monitor, the board that drives a robot's joint, and an arm with six joints. `nihilo view` and `nihilo motion` drew them from the text. They are no photographs: none of the three has been built.

[中文](README.md)

## What is real and what is not

| | |
|---|---|
| Ran on a real chip | The ESP32-C3, on a board from a shop: 32 records, and six long runs of 14.1 hours together, not all with the same firmware. And an RP2040 on a small board (26 December, from its RAM only): 51 of 67 short sequences took exactly the cycles of the simulation, and all 67 do since its model was corrected by what it said. Its drivers (delays, PWM, UART, half duplex, SPI, the serial port over USB) ran there at the first try without one wrong byte. The firmware of the arm board answered 27 questions there with the same bytes as in the simulation. The chip also found a driver that was right in the simulation and lost data in reality: [docs/TRUTH.md](docs/TRUTH.md) |
| Ran on real computers | Linux on x86-64, and one with Windows 11: 13 steps, among them a whole `fab`, a live run and folder names with blanks and Chinese, made the same 201 files as on Linux, byte for byte (the last digits of 3 reports differed then; the reason is gone since). No device with an Arm chip (STM32, RP2350) was among them. On machines of GitHub eight of the examples were played with Windows, macOS on ARM and two kinds of Linux (x86-64 and ARM), the boards with Arm chips and the six-axis arm among them: 668 files, the same byte for byte on all four. macOS has run on the machines of GitHub only |
| Compared with the work of others | The circuit with ngspice, instructions with QEMU, boards with KiCad, solid parts with OpenCASCADE, arms with MuJoCo, and measurements that others have published. The published firmware of three motor controllers, ODrive, moteus and KRC, turns simulated motors without a byte changed, and so does the motor program that Artery publishes for its AT32M412. LeRobot, unchanged too, moves the simulated arm |
| **Not yet** | **No board of ours has been through a factory.** Firmware for the CH32V003, the RP2354A, the four STM32 and the two AT32 has never run on a real chip. Motors, arms and machines have moved in the simulation only |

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
boot         passed   2.5 s simulated, 18 times real time
  ok    expect volts V3V3 3.2V..3.4V from 400ms  3.301V
  ok    expect term "monitor 0.1.0" by 1s        at 169.983ms
  ok    expect term "T=23.0" by 2s               at 259.111ms
  ok    expect lit oled 200..                    1066 pixels
  ok    expect term never "ERR"                  not received
  ok    expect frequency tone ..1Hz              0Hz
too-hot      passed   5 s simulated, 5.4 times real time
  ok    expect term "ALARM" by 2.8s          at 2.231607s
  ok    expect term "MUTED" by 3.8s          at 3.521268s
  ...
```

To see it while you change it, take the next one. It prints an address of this computer for your browser. Whatever you save from then on is checked, compiled and running again where it was; the page needs no reload, and the
temperature that you set and the switch that you pressed are as you left them. After a mistake the last version that worked goes on, and the page shows what is wrong:

```bash
nihilo dev
```

Other programs take the same address, such as the brain of a robot: [docs/DEV.md](docs/DEV.md). For those that know only serial ports, such as LeRobot, `nihilo dev --ports` opens those of the simulated device on this computer. It judges nothing; `sim` and `fab` do.

Lay out the board, build the enclosure, attack the device, plan the production test. The files for the factory are written only if everything passes; an attack whose effect no scenario looks at counts as `not judged`, not as a failure. That takes minutes for a small board and hours for one of a robot:

```bash
nihilo fab
```

```text
...
monitor 0.1.0: 8 scenarios passed, 25 promises kept
attacks   303 survived, 2 not judged
          judged by scenario `boot`, 2.5 s long, unless a finding names another
          ...
heat      usb.ldo at 62 C inside, with 50 C around the device
test      finds 81 % of 220 assembly mistakes in 91 s, with 8 contacts and 2 plugs
          94 % of the 190 that an instrument can show; only looking finds 26
          a board passes even without buzzer.dfly, drx, dtx, usb.tvs
outside   54.8 x 42.8 x 14.9 mm, and 1.0 mm stand out of the lid, no lower because of oled; ...
weight    21 to 50 g
cost      5.73 USD per device at 100 pieces, the work of printing, shipping and taxes not included
          parts 3.70, bare boards 0.33, set-up and stencil 0.34, feeders 0.34, surface joints 0.48, joints by hand 0.17, printed plastic 0.35, screws 0.03

build/fab: 48 files; order.md says how to order, `nihilo deploy` prepares it
```

For a first look take `nihilo fab --draft`. A small board has its pictures, size and price in less than a minute; then it computes how many assembly mistakes the test would find, unless it expects more than a minute for that: `nihilo fab` does it in any case.

Look at the result. This writes `build/view.html`, a page with board and enclosure in 3D, waveforms, cost, and what nobody has verified:

```bash
nihilo view
```

Other beginnings: without `--from` a light that blinks, `battery` a thermometer with a display and a lithium cell (it keeps its promises in `sim`, but `fab` writes no files for the factory yet: 9 V or 12 V in the place of its cell destroy the regulator), `wifi` a lamp on the network (`check` warns that the maker of its radio module no longer recommends it for new designs), `lever` a small machine of two boards, a cable and a joint.

## Commands

| Command | What it does |
|---|---|
| `init` | Start a project: a small device that works, and instructions for the agent |
| `parts` | Find parts by what they can do: `nihilo parts "transistor volts>=60V amps>=20A"` |
| `add` | Bring a part in; supply and buses are wired by their electrical types |
| `check` | Static checks: voltages, currents, buses, pins, sizes, and whether anything can stay alive after the emergency stop |
| `sim` | Run the real firmware on the simulated circuit, scenario by scenario. `--live` keeps pace with the clock, and other programs can talk to its serial ports |
| `dev` | Work on a device while it runs: whatever is saved is checked, compiled and running again where it was, and pages and other programs look at one and the same device and operate it |
| `small` | Make a small model out of a board that has been simulated: the firmware stays as it is, only its circuit is solved more coarsely, so that it runs many times faster. Plays every scenario in full and small, and says what differs |
| `evolve` | Try other parts and values where the source allows it; list the variants that no other beats |
| `redteam` | Attack the simulated device: supply, sparks, heat and cold, power cuts, disturbed buses, wrong wiring, the clock that begins anew after 49.7 days; for a machine also cut cables, loose joints, blocked joints and the emergency stop |
| `faults` | Break every part once: does a promise of `safety` break, and is anybody told? |
| `firmware` | Compile the firmware alone and say which command writes it into the chip, for a board that you have |
| `fab` | From the layout to the test jig: make it, check it, write the files for the factory |
| `deploy` | Make sure that the files are those that were checked, and prepare the order; a person places it |
| `view` | The page for people. `view --page` is one to try things on: the real firmware on the simplified circuit, or a machine whose joints one pulls and moves, with its buttons, plugs, knobs, screens, lamps and sounds found in the source. One file, no network, on a phone too |
| `diff` | What changed between two states of a project: promises, price, size, parts, connections, firmware. `--measured` simulates both and compares the numbers |
| `solids` | Write brackets, links and housings as STEP and STL |
| `motion` | What every joint has to hold, and the machine as a file for MuJoCo and as URDF |
| `step` | Let another program move the simulation on, step by step, to train or to control; `python/nihilo_gym` makes an environment of Gymnasium of it |
| `fit` | Find stiffness, friction, inertia and delay of the joints of a robot from a record, with their uncertainty |
| `compare` | Lay what a real device wrote to its serial port beside what the simulated one writes |
| `replay` | Play the record of a real black box to the simulated device: when the two part, in what, and which number of the design explains it best |
| `decompile` | Turn the factory files of an existing board into a project |
| `explain` | Look up a diagnostic code, a part, a word of the language, a header for firmware, a command or a document |
| `mcp` | Serve the commands to an agent |

Every command has `--help`, and `--json` prints one JSON object instead of text.

## For agents

`nihilo init` writes an `AGENTS.md` into the project: the way from one sentence to the files for the factory. An agent uses the command line, or MCP, which offers every command but `step` as a tool:

```json
{ "mcpServers": { "nihilo": { "command": "nihilo", "args": ["mcp"] } } }
```

Read `nihilo explain workflow` first, then `nihilo explain language`; for a part of your own `nihilo explain packages`.

## Robots and other machines

None of these has been built. When somebody presses the emergency stop, nothing holds an arm: relays make brakes of the motors of the one with six joints, and it sinks; the one on the desk falls.

| | What it is | How far it is |
|---|---|---|
| [arm-driver](examples/arm-driver) | Board for the desktop arm SO-101: six bus servos, USB, an emergency stop that needs no firmware | The whole of `fab` ended on 27 December, and the files for the factory are there: 572 of 576 attacks do no harm, 4 nobody could judge. The stop has two ways, each with its own contact, driver and transistor: of the 596 ways in which one part can break none keeps the servos on; 153 of them no story shows, and 2 were left out. The production test finds 56 % of the mistakes of an assembly line. Its button needs two contacts that open, and four wires |
| [joint24](examples/joint24) | A joint for 24 V: brushless motor, magnetic encoder, CAN FD, 10 A for good, four layers | `check` and `sim` pass. Without a supply, and whenever it may not move, two relays join the three wires of the motor, so the joint sinks and does not fall. Of 277 attacks 240 leave the joint as it was, after 34 it works again, 3 nobody could judge, none does damage. Before it had the relays, `fab` wrote the files for the factory; with them it has refused it once, for three faults of the simulation (contacts that opened without an arc brought 1100 V) and one of the board (three signals reached their chips with too low a level). All four are repaired, and the whole run has not been repeated yet: do not order it. Its test of finished boards lets good ones pass and finds 56 % of 888 mistakes in the assembly, but it never moves the motor and never opens the stop: try the motor, the bus and the stop of every board by hand |
| [arm6](examples/arm6) | Arm with six joints: three of those above, three servos, and a hub | `check` passes, and `sim` runs the whole arm: four boards with their firmware, motors, links and cables. After the button the base stands within 0.1 s and the arm sinks: the hand meets the table with 0.25 to 0.6 m/s, and with 4 m/s without the relays. Whether anything can keep base, shoulder or elbow powered then `check` cannot tell any more (J024); the wrist may go on pushing for a while. `fab` of the hub has not been run to the end |
| [brain](examples/brain) | Carrier for a Raspberry Pi CM5: two CAN FD buses, USB, inertial sensor, emergency stop, 24 V | `check` and `sim` pass; the CM5 itself is only played. None of 355 attacks damages a part; 30 nobody could judge, for no scenario looks at what the inertial sensor says. With every part broken once, one fault defeats the stop: the two pins of its socket joined. `fab` has not been run to the end yet: do not order it |
| [walker](examples/walker) | Biped of ten bus servos: MuJoCo has the bodies and the ground; servos, bus, board and firmware run here | In the simulation it walks 0.42 m in 8 s and does not fall. There are no files to build it from |
| [duck](examples/duck) | A duck that walks: fourteen bus servos in the printed frame of the public project Open Duck Mini v2, a main board of its own and 49 printed shells | `check` passes: every part gets to its place, and no joint, turned alone through its range, brings two of them together. In its shells and led by its own board it walks for a minute of simulation, 5.6 m, turns on the spot and does not fall. Let go while it stands it falls on its bill: let it lie down first. `fab` of the board ran to the end on 27 December and its files are there, so it can be ordered: 674 attacks broke nothing that has to stay whole, 61 of them without a scenario that could judge; how many assembly mistakes the test of finished boards finds is still being computed. The shells have never been printed, and nobody has put one together |
| [busbars](examples/busbars) | Machines inside a machine: sixty modules that measure the temperature of busbars, in three rows on one cable of 60 m, and a display in the door that reads them in turn | `check` takes the 62 boards as one machine, and passes. Only four of the modules, on a cable of the same kind, have been simulated together; the sixty have not |
| [blower](examples/blower) | A blower for the hand: a brushless motor 2306 with a wheel of 52 mm, a round board behind it that turns it without a sensor, and in the handle a board for three cells, USB-C, a button and five lights | Both boards are routed, and `check` passes for the whole machine. Of its scenarios only one has been played: a press on the button, and 0.6 s later the wheel does some 8000 rpm. The 53 scenarios of the board in the handle have all passed (charging, short circuits, loose wires, a cell the wrong way round, half a transistor broken on the motor board); those of the motor board have not all been played yet. `fab` has not been run for either board: do not order them yet. Nobody has measured how hard it blows |

How a controller does on the whole arm: [docs/CONTROLLER.md](docs/CONTROLLER.md).

## What it can do and what it cannot

- Ten microcontrollers: CH32V003, ESP32-C3, STM32G031, STM32G431, STM32G474, STM32F405, AT32M412, AT32M416, RP2040, RP2354A. A device may have several, each with its own firmware. The radio of the ESP32-C3 is not used; a module that brings its firmware along does WLAN. No mains voltage.
- Boards with two, four or six layers; enclosures and brackets printed or milled. The files follow the rules of JLCPCB. Prices for four and six layers are estimates, and nobody has ordered with these files.
- 971 order numbers that you can buy, each with its datasheet and a price with a date, and things that exist only in the simulation: USB host, terminal, router, load. Common circuits (RS-485, CAN, a supply of 3.3 V) take one line. What is missing you write in the project: `nihilo explain packages`, and for its model in C `nihilo explain model`.
- Emergency stop: Nihilo searches for a way in which something stays alive after the button is pressed, and says if it found none. That does not replace a person who knows safety. When you switch on a machine that moves, stand back and keep a hand on the switch of the supply.
- A whole machine runs slower than reality: one second of the arm with six joints takes a core about 100 s, of one joint 15 s, of the servo board 2 s.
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
