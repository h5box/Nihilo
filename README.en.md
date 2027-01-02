<p align="center"><img src="docs/pictures/hero.webp" width="100%" alt="nihilo, the hardware compiler for AI agents. A biped walks in the simulation, its shell transparent, beside it the angles of hip, knee and ankle"></p>

<h3 align="center">The hardware compiler for AI agents</h3>

<p align="center">
  Circuit, PCB, mechanics, firmware and acceptance criteria in one text source.<br>
  Compiled into a device that runs in simulation and a complete manufacturing package.
</p>

<p align="center">
  <a href="https://github.com/h5box/nihilo/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/h5box/nihilo/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="LICENSE"><img alt="Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-ee8423"></a>
  <img alt="Linux, macOS, Windows" src="https://img.shields.io/badge/Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-22272e">
  <img alt="Rust 1.89" src="https://img.shields.io/badge/Rust-1.89%2B-5b8db8">
</p>

<p align="center">
  <a href="#quick-start"><b>Quick start</b></a> ·
  <a href="docs/LANGUAGE.md">Language</a> ·
  <a href="examples/README.en.md">Reference designs</a> ·
  <a href="docs/ARCHITECTURE.md">Architecture</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="README.md">中文</a>
</p>

## Overview

<img src="docs/pictures/flow.webp" width="100%" alt="Left: the source hw/main.nhl. Middle: nihilo sim with traffic on the I²C bus and every requirement passed. Right: nihilo fab with the copper of a board of four layers">

```text
hw/main.nhl ─┐             ┌─► check                    static rules, in milliseconds
fw/*.c      ─┼─► netlist ──┼─► sim · redteam · faults   real firmware on the solved circuit
registry/   ─┘             ├─► fab                      Gerber, BOM, STEP, STL, firmware, test jig
                           ├─► motion                   MJCF, URDF
                           └─► dev · step · mcp         browser, controllers, agents
```

## Features

| Feature | Description |
|---|---|
| **Firmware in the loop** | Unmodified C firmware on a circuit solved part by part. Eleven microcontrollers, several in one simulation |
| **Executable specification** | Requirements are `expect` lines, versioned with the source. Each one is a test that can fail |
| **Static checks** | Logic levels, currents, pin functions, bus conflicts, emergency stops: a code, a location and a fix, in milliseconds |
| **Fault injection** | Brown-outs, ESD, temperature, power loss, wrong wiring, single-part failures, tried and judged automatically |
| **Physical back end** | Own placer, router and DRC, heat and voltage drop, enclosure and test jig as STEP and STL |
| **Robotics** | Brushless motors, bus servos, links and cables simulated as one machine; works with MuJoCo, LeRobot and Gymnasium |
| **Deterministic builds** | The same input gives the same bytes, with any number of threads |
| **No EDA dependencies** | Only clang at run time. ngspice, QEMU, KiCad, MuJoCo and OpenCASCADE serve as references in the tests |

## Reference designs

<table>
<tr>
<td width="33%" align="center" valign="top"><a href="examples/duck"><img src="docs/pictures/examples/duck.webp" alt="duck"></a><br><a href="examples/duck"><code>duck</code></a><br><sub>Biped · 14 DoF · bus servos</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/arm6"><img src="docs/pictures/examples/arm.webp" alt="arm6"></a><br><a href="examples/arm6"><code>arm6</code></a><br><sub>Six-axis arm · CAN FD · four controller boards</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/blower"><img src="docs/pictures/examples/blower.webp" alt="blower"></a><br><a href="examples/blower"><code>blower</code></a><br><sub>Brushless hand blower · sensorless · 3S</sub></td>
</tr>
<tr>
<td width="33%" align="center" valign="top"><a href="examples/blind/gripper-board"><img src="docs/pictures/examples/gripper.webp" alt="gripper-board"></a><br><a href="examples/blind/gripper-board"><code>gripper-board</code></a><br><sub>Gripper controller · two bus servos</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/blind/turtle-car"><img src="docs/pictures/examples/car.webp" alt="turtle-car"></a><br><a href="examples/blind/turtle-car"><code>turtle-car</code></a><br><sub>Differential-drive car · STM32G4 · USB-C</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/blind/busbar-thermometer"><img src="docs/pictures/examples/thermo.webp" alt="busbar-thermometer"></a><br><a href="examples/blind/busbar-thermometer"><code>busbar-thermometer</code></a><br><sub>Busbar temperature node · CH32V003 · Modbus RTU</sub></td>
</tr>
<tr>
<td width="33%" align="center" valign="top"><a href="examples/sentinel"><img src="docs/pictures/examples/sentinel.webp" alt="sentinel"></a><br><a href="examples/sentinel"><code>sentinel</code></a><br><sub>Climate monitor · CH32V003 · OLED</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/blind/window-reminder"><img src="docs/pictures/examples/reminder.webp" alt="window-reminder"></a><br><a href="examples/blind/window-reminder"><code>window-reminder</code></a><br><sub>CO₂ monitor · STM32G0 · OLED</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/blind/light-bar"><img src="docs/pictures/examples/lightbar.webp" alt="light-bar"></a><br><a href="examples/blind/light-bar"><code>light-bar</code></a><br><sub>USB light bar · ESP32-C3 · 12 × WS2812B</sub></td>
</tr>
</table>

<p align="center"><sub>Rendered by Nihilo from the sources; none has been built yet. <a href="examples/README.en.md">Verification status of each design →</a></sub></p>

## Quick start

Install clang and lld, take the archive for your system from the [releases](../../releases), and put the program `nihilo` in it into a directory of your `PATH`. “Installation” below has the commands, and how to compile it yourself.

Create a project from the `sentinel` template:

```bash
nihilo init monitor --from sentinel
cd monitor
nihilo dev     # live preview in the browser, rebuilt on save
nihilo sim     # runs every scenario against its requirements
nihilo fab     # verifies everything, then writes build/fab
```

```text
$ nihilo sim boot
boot         passed   2.5 s simulated, 23 times real time
  ok    expect volts V3V3 3.2V..3.4V from 400ms  3.301V
  ok    expect term "sentinel 0.1.0" by 1s       at 170.07ms
  ok    expect term "T=23.0" by 2s               at 260.112ms
  ok    expect lit oled 200..                    1084 pixels
  ok    expect term never "ERR"                  not received
  firmware  9016 of 16384 bytes flash, 728 of 2048 bytes RAM (448 of them stack)
```

Wire the sensor to 5 V by mistake, and the compiler sees that it lifts the bus above what the display survives:

```text
error[C009]: these cannot share the bus bus: env.SDA needs 3.5V for a high level, oled.SDA survives 3.6V
  --> hw/main.nhl:47:9
    |
 47 |     mcu.i2c(bus) -- env.i2c
    |         ^^^
  help: supply them alike, or give one of them a bus of its own
```

<details>
<summary><b>Installation</b></summary>

Firmware and simulator are compiled with clang. Install clang and lld, version 18 or later:

| System | Command |
|---|---|
| Ubuntu 24.04 | `sudo apt install clang lld` |
| Windows 10, 11 | `winget install LLVM.LLVM` |
| macOS | `brew install llvm lld`; the clang of Xcode cannot compile for microcontrollers |

If it is somewhere else, name it in the environment variable `NIHILO_CLANG`.

Then `nihilo` itself. If the [releases](../../releases) have an archive for your system, unpack it: the program in it is all there is. Put it into a directory of your `PATH`, on Linux and macOS for example `sudo install nihilo /usr/local/bin/`. The links of this page to `docs/` and `examples/` lead nowhere in an unpacked archive; `nihilo explain` has those documents. Otherwise clone this repository and compile it there, with Rust 1.89 or later, on Windows also with the C++ part of the build tools of Visual Studio, which the installer of Rust offers:

```bash
cargo install --locked --path crates/nihilo
```

That takes some minutes. `nihilo` is one program with all parts and all documents inside.

</details>

<details>
<summary><b>Complete walkthrough</b></summary>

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
monitor 0.1.0: 9 scenarios passed, 32 promises kept
attacks   303 survived, 2 not judged
          judged by scenario `boot`, 2.5 s long, unless a finding names another
          ...
heat      usb.ldo at 62 C inside, with 50 C around the device
test      finds 81 % of 220 assembly mistakes in 92 s, with 9 contacts and 2 plugs
          94 % of the 190 that an instrument can show; only looking finds 26
          a board passes even without buzzer.dfly, drx, dtx, usb.tvs
outside   54.8 x 42.8 x 14.9 mm, and 1.0 mm stand out of the lid, no lower because of oled; ...
weight    21 to 50 g
cost      5.73 USD per device at 100 pieces, the work of printing, shipping and taxes not included
          parts 3.70, bare boards 0.33, set-up and stencil 0.34, feeders 0.34, surface joints 0.48, joints by hand 0.17, printed plastic 0.35, screws 0.03

build/fab: 49 files; order.md says how to order, `nihilo deploy` prepares it
```

For a first look take `nihilo fab --draft`. A small board has its pictures, size and price in less than a minute; then it computes how many assembly mistakes the test would find, unless it expects more than a minute for that: `nihilo fab` does it in any case.

Look at the result. This writes `build/view.html`, a page with board and enclosure in 3D, waveforms, cost, and what nobody has verified:

```bash
nihilo view
```

Other beginnings: without `--from` a light that blinks, `battery` a thermometer with a display and a lithium cell (it keeps its promises in `sim`, but `fab` writes no files for the factory yet: 9 V or 12 V in the place of its cell destroy the regulator), `wifi` a lamp on the network, `lever` a small machine of two boards, a cable and a joint.

</details>

<details>
<summary><b>Command reference</b></summary>

**Every day**, stable from the first preview on ([what stays](docs/PROMISES.md)):

| Command | What it does |
|---|---|
| `init` | Start a project: a small device that works, and instructions for the agent |
| `add` | Bring a part in; supply and buses are wired by their electrical types |
| `update` | Take the packages of a newer version into `nihilo.lock`; `--show` only lists what is different |
| `dev` | Work on a device while it runs: whatever is saved is checked, compiled and running again where it was, and pages and other programs look at one and the same device and operate it |
| `check` | Static checks: voltages, currents, buses, pins, sizes, and whether anything can stay alive after the emergency stop |
| `sim` | Run the real firmware on the simulated circuit, scenario by scenario. `--live` keeps pace with the clock, and other programs can talk to its serial ports |
| `view` | The page for people. `view --page` is one to try things on: the real firmware on the simplified circuit, or a machine whose joints one pulls and moves, with its buttons, plugs, knobs, screens, lamps and sounds found in the source. One file, no network, on a phone too |
| `fab` | From the layout to the test jig: make it, check it, write the files for the factory |
| `deploy` | Make sure that the files are those that were checked, and prepare the order; a person places it |
| `explain` | Look up a diagnostic code, a part, a word of the language, a header for firmware, a command or a document |

**More**, and these may still change:

| Command | What it does |
|---|---|
| `parts` | Find parts by what they can do: `nihilo parts "transistor volts>=60V amps>=20A"` |
| `small` | Make a small model out of a board that has been simulated: the firmware stays as it is, only its circuit is solved more coarsely, so that it runs many times faster. Plays every scenario in full and small, and says what differs |
| `evolve` | Try other parts and values where the source allows it; list the variants that no other beats |
| `redteam` | Attack the simulated device: supply, sparks, heat and cold, power cuts, disturbed buses, wrong wiring, the clock that begins anew after 49.7 days; for a machine also cut cables, loose joints, blocked joints and the emergency stop |
| `faults` | Break every part once: does a promise of `safety` break, and is anybody told? |
| `firmware` | Compile the firmware alone and say which command writes it into the chip, for a board that you have |
| `diff` | What changed between two states of a project: promises, price, size, parts, connections, firmware. `--measured` simulates both and compares the numbers |
| `solids` | Write brackets, links and housings as STEP and STL |
| `motion` | What every joint has to hold, and the machine as a file for MuJoCo and as URDF |
| `step` | Let another program move the simulation on, step by step, to train or to control; `python/nihilo_gym` makes an environment of Gymnasium of it |
| `fit` | Find stiffness, friction, inertia and delay of the joints of a robot from a record, with their uncertainty |
| `compare` | Lay what a real device wrote to its serial port beside what the simulated one writes |
| `replay` | Play the record of a real black box to the simulated device: when the two part, in what, and which number of the design explains it best |
| `decompile` | Turn the factory files of an existing board into a project |
| `mcp` | Serve the commands to an agent |

Every command has `--help`, and `--json` prints one JSON object instead of text.

</details>

<details>
<summary><b>Specifications and limits</b></summary>

- Eleven microcontrollers: CH32V003, ESP32-C3, STM32G031, STM32G431, STM32G474, STM32F103, STM32F405, AT32M412, AT32M416, RP2040, RP2354A. A device may have several, each with its own firmware. The radio of the ESP32-C3 is not used; a module that brings its firmware along does WLAN. No mains voltage.
- Boards with two, four or six layers; enclosures and brackets printed or milled. The files follow the rules of JLCPCB. Prices for four and six layers are estimates, and nobody has ordered with these files.
- 1594 order numbers that you can buy, each with its datasheet and a price with a date, and things that exist only in the simulation: USB host, terminal, router, load. Common circuits (RS-485, CAN, a supply of 3.3 V) take one line. What is missing you write in the project: `nihilo explain packages`, and for its model in C `nihilo explain model`.
- Emergency stop: Nihilo searches for a way in which something stays alive after the button is pressed, and says if it found none. That does not replace a person who knows safety. When you switch on a machine that moves, stand back and keep a hand on the switch of the supply.
- A whole machine runs slower than reality: one second of the arm with six joints takes a core about 100 s, of one joint 15 s, of the servo board 2 s.
- It asks no supplier. Prices and stock are those of the day that each package names. Nothing is ordered by itself.
- A project is a program: the models it brings along are C, compiled and run on your computer. Read a project of somebody else before you run it.

Where this is going: [CHARTER.md](CHARTER.md).

</details>

<details>
<summary><b>Repository layout and tests</b></summary>

| Directory | |
|---|---|
| `crates/` | The compiler; [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) says how it is divided |
| `registry/` | Packages of parts: electrical types, footprints, prices, models, drivers |
| `examples/` | The machines above; `sentinel` (the device of the walk), `wifi-lamp` (a server switches it) and `room-climate` (reports over MQTT), `lever` (two boards, one joint), `fetch` (an arm with a gripper takes a cup to a shelf), `so101` (LeRobot, untouched, takes a block to a tray); `blocks` (small devices made of finished circuits); `truth` (programs that measure their own chip, and what a real one answered); [`blind`](examples/blind) (devices that agents made from one paragraph without having seen Nihilo before, and that others judged) |
| `python/` | The interface for training |
| `docs/` | [Language](docs/LANGUAGE.md), [packages](docs/PACKAGES.md), architecture, [rules of the factory](docs/FAB.md), [physics](docs/PHYSICS.md), [diagnostics](docs/DIAGNOSTICS.md), status, limits, estimates, what a real chip said |

Who only wants to use Nihilo does not need the tests. Who changes it:

```bash
cargo test --workspace
```

That is about eight minutes of compiling on four cores and hours of tests; day by day name the one you need with `-p` and `--test`. ngspice, QEMU, KiCad, MuJoCo, gerbv and OpenCASCADE are referees in tests only. `tools/setup.sh` installs them on Ubuntu; a test whose referee is missing says so and is skipped (`-- --show-output` shows it).

</details>

## For agents

Every command prints JSON with `--json`, and an MCP server is built in:

```json
{ "mcpServers": { "nihilo": { "command": "nihilo", "args": ["mcp"] } } }
```

`nihilo init` writes an `AGENTS.md` that leads from a requirement to the manufacturing package. Start with `nihilo explain workflow`, `nihilo explain example`, a whole device to copy from, and `nihilo explain language`; `nihilo explain packages` shows how to add a part.

## Documentation

| Document | Content |
|---|---|
| [Reference designs](examples/README.en.md) | Specifications and verification status; [nine devices made from one paragraph each](examples/blind) |
| [Language](docs/LANGUAGE.md) · [Packages](docs/PACKAGES.md) · [Diagnostics](docs/DIAGNOSTICS.md) | Syntax, part packages, every diagnostic code |
| [Live preview](docs/DEV.md) · [Step interface](docs/STEP.md) · [Controllers](docs/CONTROLLER.md) | Browser UI, external controllers, real devices, training |
| [Factory rules](docs/FAB.md) · [Physics](docs/PHYSICS.md) · [Architecture](docs/ARCHITECTURE.md) | Design rules, thermal and electrical methods, internals |
| [Status](docs/STATUS.md) · [Limits](docs/LIMITS.md) · [Measured on real chips](docs/TRUTH.md) · [What stays](docs/PROMISES.md) | What is verified and what is not. **Read before ordering or powering anything** |
| [Charter](CHARTER.md) | Goals of the project |

## Licence

[Apache License 2.0](LICENSE): anybody may use, change and sell it. Pass on the licence and [NOTICE](NOTICE), and mark the files that you changed. There is no warranty. NOTICE names the parts that come from others and their licences.

What you make with it is yours: nothing obliges you to publish the sources or the factory files of your device. Firmware contains drivers from `registry/`, which are under Apache-2.0 as well: pass on the licence and NOTICE with it.
