# Is the simulation true? Programs that ask a real chip

Each directory here is a device: a bare ESP32-C3 on its USB cable, or in `stm32g4` an STM32G431, with firmware that measures its own chip and says
`name value`. The same image runs in the simulation and on a board from a shop, and `nihilo compare` lays the two beside
each other. `records/` holds what real chips have answered: ESP32-C3 of revision 0.4 on 24 December 2026, and an RP2040 of silicon B2 on 26 December (`rp2040-silicon-b2.txt`, `rp2040-exact-*`, `rp2040-drivers-*`, `rp2040-dog-*` and `rp2040-current-*`, all but the last twice), whose programs follow.

## Ask your own chip

You need a board with an ESP32-C3 whose USB socket leads to the chip itself, a cable that carries data, and Python with
`pip install esptool pyserial`. **Connect nothing else**: the programs drive the pins.

    cd examples/truth/more
    nihilo firmware                                           # writes the image and says where it lies
    python ../board.py flash build/firmware/esp32c3-more.bin
    python ../board.py play steps.json log.json       # sends the letters, takes some seconds
    python ../show.py --said log.json > record.txt
    nihilo compare record.txt

`nihilo compare` lists every value that is off by more than `tolerances.txt` beside the program allows; without that file nothing
may differ. What it lists is a mistake of ours or something about your chip, and either is worth a report: with the record,
the revision that `esptool chip-id` tells, and the name of the board. If the chip stays silent after flashing, it has not left its loader:
unplug it and plug it in again.

On Windows `esptool` 5.7 ends with "Cannot configure port" and exit code 1 each time, because the reset at the end takes the port away. "Hash of data verified"
is what counts.

| Program | What it asks | Record |
|---|---|---|
| `measure` | cycles of instructions from RAM and through the cache, way into an interrupt, delays, converter, UART, SPI, PWM, sleep, watchdog. `analog` switches both pulls of a pin on to compare them, and **the simulation reports that** as S002 for each of the four pins | `esp32c3-*` |
| `more` | which line the cache gives up, what a division takes, how even a beat of 20 kHz is, I2C with nobody there, data across words | `more-*` |
| `third` | a CAN controller alone on its bus, the signal for lamps | `third-*` |
| `fourth` | jumps by where they lead, levels of pins against their pulls, serial line, SPI, I2C and PWM heard by the chip itself, settings | `fourth-*` |
| `boot` | what a reset leaves of the RAM and the RTC, what the ROM has not yet sent when `main` begins, how late the system timer is | `boot-*` |
| `cost`, `cost-more` | what short sequences of instructions take | `cost-*` |
| `fifth` | when a UART begins to listen: a start bit that is already there, an answer that follows at once | `fifth-*` |
| `asleep` | what the computer does with the port while it has the device disabled or sleeps, and whether the driver takes that for giving up; one record is of a port that is opened and closed, one of a computer that switches the device off, no computer has slept yet | `asleep-*` |
| `sleeps` | how long `hal_sleep_deep()` really sleeps, and whether clocks, pins and the converter are all right afterwards (`steps.json`); three sleeps of 10 s for a meter in the cable (`long.json`); whether the port stays when a program wants to sleep with the plug in (`port.json`) | `sleeps-*` |
| `found` | what the unit of the port shows while a computer finds the device (`steps.json`), and what the computer does with one that never answers (`mute.json`: a computer with a screen says that it does not know the device). **The simulation refuses it**: it does not know the words of the endpoints | `found-*` |
| `crash` | what the core says when a program loads, stores or jumps where nothing is, and whether the driver starts it anew. **The simulation reports each of them as a mistake** and then does what the chip did, but for a jump into the data RAM, which hangs the chip | `crash-*` |
| `store` | what the controller of the flash does while a sector is erased or a page written | `store-*` |
| `store-many` | whether 80 blocks written one after the other are all kept | `store-*` |
| `box` | what a black box keeps over a hung program, a watchdog and a reset, and what noting costs. `nihilo replay ../records/box-2-revision-0.4.txt` in `box` plays the chip's own record | `box-*` |
| `box-flash` | whether a box that was put into the flash comes back whole after the watchdog, and how long that keeps the program. In `box-flash`, `nihilo replay` plays the chip's own record, without the times before its lines | `box-flash-*` |
| `rom` | functions of the ROM: what they give, which Espressif's emulator says as well, and how many cycles they take. It repeats itself every 3 s; `begin` to `done` is one round | `rom-*` |
| `handover` | what the ROM leaves to a program at its first instruction, registers and all; what the system timer, the calibration of the slow oscillator and the converter do as Espressif's software sets them. Every 3 s it says all of it. **The simulation reports a few mistakes**: registers that it does not have, a comparator that hangs, a divider of 0 | `handover-*`, after the button, a watchdog's reset and one by the computer |
| `speed` | every way to read the flash, and how fast it is. **The simulation refuses most of them**: it knows those that our own start-up code uses | `flash-reading-*` |
| `stm32g4` | **an STM32G431**: cycles of instructions, the flash with and without its caches, a step of motor control from flash and from RAM, into an interrupt, the converter's scatter, the slow oscillator | none yet |
| `rp2040` | **an RP2040**, with nothing to install: a file is copied onto the board, and its answers come back as a file. Cycles of a Cortex-M0+ by instruction and bus, interrupts, clocks, and the units that an RP2350 has as well; its own README says how | none yet |
| `rp2040-live` | **an RP2040** that joins `nihilo dev --device` over its USB: it says how warm it is, and its light obeys while somebody holds the button. In its RAM only; its own README says how | none yet |
| `rp2040-servo` | **an RP2040** with a ring of eight lights, and then a small servo, that obey while somebody holds the button of `nihilo dev --device`. In its RAM only; its own README says which wire goes where, and what the supply bears | none yet |
| `stm32f103-live` | **an STM32F103** that joins `nihilo dev --device` over a serial module: it says its supply, and its light obeys while somebody holds the button. `--load` puts it into the RAM through the boot loader of the chip; its own README says how | none yet |
| `stm32g431-live` | **an STM32G431** on a NUCLEO-G431RB that joins `nihilo dev --device` over the serial port of its debugger: it says its reference voltage, and its light obeys while somebody holds the button. In its RAM only; its own README says how | none yet |
| `soak` | hours of work: clock, beat, flash, settings, port; `PYTHONPATH=.. python soak.py LOG HOURS` listens | - |
| `loader` | not a device: `watch.py` shows how long a chip stays in its loader over USB, `calm.py` stops its watchdogs in time (`PYTHONPATH=..`) | - |
| `stairs` | what the chip draws in ten kinds of work, three seconds each, with a meter in the cable; `steps.py` averages the meter's file | `current-*` |
| `arm-bare` | the firmware of `examples/arm-driver` on a chip with nothing at its pins; its own README says how | `arm-bare-*` |

A record whose name says `simulated` is what the simulation of that commit answered. `fourth-revision-0.4.txt` holds two runs one after the
other, so in a comparison everything of the second is "not said".

A chip whose port has died can be started anew without a hand at the board: `esptool` resets it into its loader, which hears what it is told even when its answers
are lost. Four writes to registers then let the watchdog of the RTC restart it (TRM chapter 12): 0x50d83aa1 to RTC_CNTL_WDTWPROTECT_REG, 2000 to WDTCONFIG1, and
`1<<31 | 5<<28 | 1<<8 | 2` to WDTCONFIG0. It was done so after the first try of `sleeps`.

`board.py` resets the chip through the two control lines of its USB port. The driver of Windows passes RTS on only when
DTR is set as well, and a write to a quiet port needs a time limit there: `lines.py`.

## Ask an STM32G431

The image of `stm32g4` runs on a NUCLEO-G431RB as it comes: the chip clocks itself, and PA2 and PA3 lead to the computer
through the ST-LINK. No real chip has been asked yet, so the first record is worth the most.

    cd examples/truth/stm32g4
    nihilo firmware                                           # and the command that writes it, by st-flash of stlink-org
    python ../board.py play steps.json log.json
    python ../show.py --said log.json > record.txt
    nihilo compare record.txt

Differences to expect: the simulation counts no prefetch, so code that is not in the cache yet takes longer there (`all_code_2k_*`),
and none of what a register behind the bridge to a slower bus costs (`ldr_tim6`); divisions always take their longest time (`udiv_*`).

## Which board to buy

By what their makers write; the ESP32-C3 is the only one of these chips that has been asked. Prices and stock change.

| Board | Good for | Loaded by | Mind |
|---|---|---|---|
| [Waveshare ESP32-C3-Zero](https://docs.waveshare.com/ESP32-C3-Zero) | all programs here; its schematic is published | its own USB | the pin 5V **is** the 5 V of the socket: never feed both. Lamp (WS2812) at IO10. To load a chip that does not answer, hold BOOT while you plug it in |
| [WeAct ESP32-C3 core board](https://github.com/WeActStudio/WeActStudio.ESP32C3CoreBoard) | the same | its own USB | IO2, IO8 and IO9 have 10 kΩ to 3.3 V: read levels there so. Lamp at IO8, low = lit |
| ESP32-C3-DevKitM-1 | not these programs as they are | CP2102N at UART0 | its socket does **not** lead to the USB of the chip, which is at J3-13 (D-) and J3-14 (D+) |
| "SuperMini" | - | its own USB | a shape that many copy: whether two of them are the same circuit, nobody says |
| [NUCLEO-G431RB](https://www.st.com/resource/en/user_manual/um2505-stm32g4-nucleo64-boards-mb1367-stmicroelectronics.pdf) | an STM32G431, and as a stopwatch of 5.9 ns for other 3.3 V boards | ST-LINK on the board | VREF+ is 3.25 V as delivered, not the supply. Crystal 24 MHz. The serial line to the computer is PA2 and PA3, which are on no header |
| [WeAct STM32G431CBU6](https://github.com/WeActStudio/WeActStudio.STM32G431CoreBoard) | the same chip for less | an SWD probe, or its ROM over USB | crystal 8 MHz, no serial chip, reference = supply |
| Waveshare RP2040-Zero | `rp2040` | its own USB, as a drive while BOOT is held | crystal 12 MHz, flash 2 MiB, lamp (WS2812) at GPIO16 |
| [CH32V003F4P6-EVT-R0](https://github.com/openwch/ch32v003) | a CH32V003 | a WCH-LinkE and nothing else | lamps, serial line and button are wired to nothing: it needs wires. A cable from C to C should give it no power |

No pin of an ESP32-C3 stands 5 V.

## What to ask next

In the order of how much a wrong number would hurt. Where it says "alone" the chip needs no instrument and no wire.

1. **STM32G431 at 170 MHz: how long a control step from flash takes**, alone, with the counter of cycles: loops, tables, calls, with the caches on,
   off and just emptied, and the same from RAM. A loop that is slower than simulated misses its period.
2. **Its converter**: 4096 readings of the inner reference, alone; then two resistors and a meter at VREF+. The datasheet allows an error of 6.9
   steps, the simulated one is ideal once calibrated.
3. **Into an interrupt and out of it**, alone: the handler reads first the counter of the timer that has called it. The scatter counts more than
   the mean.
4. **CH32V003: cycles of loads, stores and jumps, and into an interrupt**, alone, at 24 and 48 MHz.
   [Somebody has timed](https://github.com/CaiB/CH32V003-Architecture-Exploration) its plain instructions; ours are an estimate where docs/LIMITS.md says so.
5. **Current**, awake and asleep, with a meter: on the Nucleo over JP6, with JP8 at [2-3]. An awake ESP32-C3 can only be measured with its board.
6. **Dead time and trip of the PWM** of the STM32G431: two wires back to a timer that captures both edges, to 5.9 ns.
7. **A servo**: a step and a sine, its position read back as fast as the wire allows.
   [BAM](https://github.com/Rhoban/bam) publishes recordings of real ones.

Rules that have proved good: one line for each number, with its name. Measure a hundred times and say the smallest, the median and the largest. The
first pass and the second are two numbers, since a cache lies between them. Interrupts are off for all that counts cycles. Leave serial numbers out.
