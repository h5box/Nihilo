# Limits

What the simulation, the checks and a source leave out, and what that means for a device. What was tried, and what came of it, stands in
[STATUS.md](STATUS.md), assumed numbers in [ESTIMATES.md](ESTIMATES.md).

As a rule a model refuses with a message what it lacks, and a command names what it did not judge. This page is mostly about what is different without
a word.

## What can go wrong with a board that passed

No factory has made a board from these files. The ten most important things, and what to do about each.

1. **A part sits turned on its pads.** Its angle for the assembler is calculated from drawings, and only a few parts were seen in a preview. One wrong
   angle spoils the batch. Order five pieces, and compare each part that has a pin 1 or a polarity with the factory's preview, first those that
   `order.md` names.
2. **The chip is not its model.** Only the ESP32-C3 was held against a real one ([TRUTH.md](TRUTH.md)). Try your firmware on a board from a shop with
   the same chip, and keep its programming contacts within reach.
3. **A datasheet asks for something that the package does not name**, such as the diodes at the cells of a BQ76940, or 15 mm of air around the antenna
   of an ESP32-C3. Lay your circuit beside the typical one in the datasheet of each chip.
4. **Diode, switch and coil of a converter get more than they bear for a moment.** `sim` and `fab` see the mean of its pulses, so the mean current and the
   heat of a diode beside it, but not its peaks. Run `nihilo sim --exact` once before you order a board with one.
5. **What switches fast gets hotter than the report says.** Losses at the edges are left out, and coils do not saturate. Take a coil that bears the
   peak current, stay well below the limits of heat, and measure the first piece.
6. **A transistor that opens slowly dies.** It is judged by its highest current and the heat of its worst second, not by the volts and amps that its
   datasheet allows at once: one in a SOT-23 that turns up to 75 W into heat for 2 ms passes. A note (S051) names those that turn ten times as much into heat
   within 20 ms as they get rid of for good; whether they bear it nobody judges. `strains` in what `nihilo sim --json` prints has, for windows
   of 0.1, 0.2, 0.4 .. 102.4 ms, the volts and amps of the worst one of each transistor that turned more than 1 W into heat at more than 1 V, but not of one in a bridge that is
   computed by its mean, nor in the small form of a machine. Hold these, soft starts and load switches against the diagram "safe operating area".
7. **The worst case was never played.** Parts, contacts and copper are judged by what the scenarios reach. State `amps` and `volts` at the nets, and
   write scenarios for the full load, a stalled motor, and an alarm that does not end.
8. **A measured voltage is wrong.** No analog input notices that a source is too weak for its sampling time: a divider of large resistors reads right
   here. Stay below the resistance that the datasheet allows, or put a capacitor at the pin.
9. **The world does what no attack does**, such as a charger that gives 9 to 20 V unasked, a surge on a long wire, or a spark through the air. Take
   parts that bear what your device can meet.
10. **A bad board passes its test.** `report.md` names the mistakes that the test does not find. Use one finished device for a day as its owner will,
    before you order more.

## What the simulation leaves out

### Power

- **Losses at the edges.** A bridge or a converter loses nothing when it switches: not in its transistors, not for the charge of their gates, not by
  the recovery of a diode. How far the voltage overshoots (P009) is judged only where a resistor at the gate or the package of the driver says how
  fast it turns off.
- **Fuses** never blow and never trip: too much current is reported as for any other part (S003). Whether one acts before a wire burns nobody
  computes.
- **Transistors inside of a chip** are a resistance: in a short circuit they let through what the supply and that resistance allow, 33 A in a
  DRV8825 at 24 V, where real ones saturate at a few times their limit, until the chip ends it. The microseconds up to then are too hot and too
  strong in the simulation.
- **A coil that swings on** after both switches of a converter have stopped pulls their node below ground for some nanoseconds, until the
  diode of the lower switch carries it. How far and how long hangs on the capacitance and the losses of the switches, which are estimates.
  With `battery/ip2326` that is S003 when its plug is pulled while it charges, by 0.5 V for 11 ns where its sheet allows 0.3 V without a time;
  the sheet of a similar chip, the TPS61023, allows 0.7 V for 10 ns. A Schottky diode ends it. Converters whose coil pin is `analog` in their
  package are not judged there at all, however long it lasts (row 317 of plan/reviews/blind).
- **The port of a computer** (`world/usb-host`) goes off when the mean of 7.5 ms is too high, or three times too high for 5 ms; too much for less than 5 ms, and then calm,
  is forgiven, so pulses slower than that may be, too. That it holds the current at a limit
  meanwhile is left out, and pulses above what it offers are only told in the log, though USB 2.0 (7.2.1) counts the highest current.
- **Limits that no run judges**: what a `passive` pin has for less than 10 ns, for the inductance of the tracks is in no model, and less than 5 us where a chip measures the current of its own transistors and ends it (`ISENA`, `LSS`), or 1 % beyond what that pin bears; how far a `passive` pin goes below ground if it bears no more than a volt there, as the low side of a gate
  driver, for the diode that it has is in no model; how far one lies above its `supply` beyond what the extremes of both nets show for
  certain; an `over-supply` of up to a volt there; what a converter that steps up, or up and down, and a charger give: their `amps` are held
  against what they take; the `max` of a supply input, of a ground pin and of an analog pin (`max 1.6A` at VDD of a MAX98357A), and more than the
  40 V of a B5819W or an MMBT3906, at which their models break down. Write the volts at each net: those `check` compares (C004). What leaves a
  supply that a chip makes for others (P012) is what the parts on it are known to take: not what the chip itself draws from it, nor a second
  current that a model takes.
- **The volts in a source are believed** by `check`. A run holds `net V3V3 3.3V` against what the net has at its end, and tells if it is more than a
  fifth away in every run (S040). For less, promise it with `expect volts`.
- **A lithium cell in the frost.** `check` sees whether a thermistor is there (C070), not whether it stops the charger, and no simulation says that a
  cell is charged below 0 °C.
- **Ripple.** Without `--exact` a converter and the bridge of a motor are the mean of their pulses, also in `fab`, `redteam` and `evolve`: without
  ripple, peaks and the heat of both in capacitors, copper and supply. `fab` judges the pulses of two stretches of the scenario that takes most
  from the supply, where the supplies come up and at the heaviest load; what only another scenario overloads, such as a diode at a short
  output, it does not find. The heat of a second it takes as the least that it can be, up to a sixth less in a trial with 24 V and 2 A.
  `S026` looks at stretches of 3000 pulses, of a device alone. Of 104 test devices none gets another verdict with `--exact`.
- **Widths that jump.** The gate drivers DRV8323 and DRV8353 take the mean of a phase while its pulses are alike. When a width jumps, or changes in the middle of a pulse, by more than the
  rest of the period makes up for, they go back to edges, which make up for it within the next periods. Until then the current is off: on the stand of the driver by 0.5 A at the first
  reading, by less than 0.1 A from the second on, and nothing can be said of a reading for which the low side is on for 2.5 us alone. With a load that changes its widths all the time (`examples/blower/drive`, at 200 ms) a supply stays within 0.1 V of the run with `--exact`. A peak that such a jump makes may be 5 % off, and where the firmware
  switches off at a current that lies between, the two runs end differently: of `examples/joint24` with its firmware of 26 December, whose duties came a period late, `--fine` says in `nobody-takes-it-back` that
  the joint lets go, and `--exact` that it brakes and lifts VBUS to 30 V. For firmware whose duties miss the period that they were meant for, only `--exact` counts.
  Drivers with a bootstrap capacitor (`gate-driver/half-bridge` and the packages with a high side on `model/gate-driver`) do the same if the diode of the capacitor is all that charges it and the bridge has a coil behind it.
  On the bench of a DRV8300D with three phases and jumps by up to 40 % of a period the current is off by up to 0.45 A at the first two readings, by 0.13 A at the third and by less than 0.1 A from the fifth on. The capacitor stands within 0.1 V, at those two within 0.25 V, of the
  run with `--exact`; the peak of the current that charges it is not known to the mean.
  Where another part than the driver measures at the shunt below a bridge, through whatever resistors, there is no mean, and such a run is as slow as with
  every pulse: a controller looks there while the lower transistor conducts, and the mean of the whole period has 0.29 A where 0.64 A flow.
- **A step-down converter whose diode is a part of its own.** Without `--exact` the diode has the mean of its current and its heat. In the
  scenarios of nine such converters its heat is within 2 % of that of `--exact` at full load, and that of the chip between 10 % less (an LMR16030
  from 24 and 48 V, 0.54 W for 0.59 W) and 3 % more. In a short circuit the diode has up to 7 % more, and the chip between 7 % less (TPS5430) and 40 %
  more (LMR14050, 0.15 W for 0.11 W). At some milliamperes, where the pulses come in groups, the diode has up to 10 % less, and the chip between
  25 % less (TPS54331) and 45 % more (TPS54360B), of 0.02 W. A diode behind more than 1 ohm or behind
  a contact, as in the runs in which its pins come off, is not seen, nor is the
  body diode of a transistor in its place: there the chip stands for it, and its heat is missing. P017 names it where a package is made; behind
  more than 1 ohm `check` refuses it (C074).
- **Shorts.** A dead short is where plain `sim` is least exact: up to four times the energy that `--exact` finds in the parts. No attack shorts a
  supply inside the device for good; `nihilo faults` does.
- **Two grounds.** A part may stand on two (`against` in its package), as `isolator/iso1540` does, and a device may have two (`over FGND`). `check` and
  `sim` know them; `layout`, `fab`, `redteam` and `faults` refuse such a device by name (E085). In `sim` both lie at 0 V as long as only
  resistors and capacitors lead from one to the other: what a steep edge between them does is left out then, and a short from one side to the
  other draws a current that it would not draw on a bench where the sides float. `check` finds
  what joins the sides and is not made for it (C086); whether the distance over the gap is enough for the voltage, and whether an isolator, a
  resistor or a capacitor over it bears that, nothing checks. No ground bounces between two boards. A chip whose ground pin lies elsewhere, such as
  the guard of a cell, is judged by the highest and the lowest voltage of both nets over the whole run: it can have 7 V where S003 counts 3.7 V.
- **Tracks** are ideal while the device runs: no resistance, no inductance, nothing from one to the next. Their loss and heat are computed after the
  run (P002, P003), so a device that would stumble over the drop runs on.
- **Cables.** The wires of a `harness` have no inductance; the cables of `world/adapter` and `world/battery-pack` do, and `TwoWires` of
  `world/cable` puts one anywhere, with a short at its far end. At `world/bench-supply` and the
  USB hosts nothing rings when a plug goes in. `redteam` takes 1 uH there, an estimate.
- **Starting.** A converter that starts into empty capacitors takes more than its mean, 376 mA and not 215 mA in `examples/arm6/hub`. Size fuses with
  `--exact`.
- **Little load.** A real converter then leaves out pulses: only `--exact` shows that ripple, and the mean draws up to 22 % too little (AP63205 at
  1 mA) and is far off at the chargers IP2326 and IP5306. A battery may last less long than said.
- **Hot chips.** A transistor inside a chip keeps its resistance of 25 °C: a hot motor bridge gives a little less voltage than simulated. A regulator
  has no thermal shutdown. A chip whose package does not say what it takes while it is switched off takes nothing then, and S041 names the promises that count on such ones.
- **Enable, UVLO and OVLO pins** switch at their typical voltage, which `check` takes for guaranteed. Real pieces lie up to 15 % beside it
  ([ESTIMATES.md](ESTIMATES.md)): give a divider that much to spare.
- **Limits that count from another pin** than ground, such as those of a bootstrap pin over SW, stand in the packages (`over-supply`): `check`
  looks at them where both nets have a stated voltage, S003 at what a run has shown. Nobody looks how far a pin lies below another one. A pin has one such
  limit: of a cell's pin of the BQ76930 and BQ76940 it is that against the cell below. The TSC2046 wants IOVDD, and the DAC8552 VREF, no higher
  than VCC and VDD, and TS1 to TS3 of the BQ76952 as thermistor inputs no more than 0.3 V above REG18: not looked at.
- **A capacitor with a plus** between two nets that both move can have had more volts the wrong way round than S003 counts from their extremes.
- **A load that comes and goes** less than three times in a row of seconds warms a capacitor as well, and S003 does not count it as ripple.
- **The ripple of a capacitor** is held against one number, that of its datasheet for 100 kHz. Below that most bear less, that of
  `examples/joint24` 0.75 of it at 10 kHz.
- **Warm diodes.** A Schottky diode lets a hundred times as much back at 100 °C as at 25 °C. The circuit does not have that; `check` warns of it by a
  rule of thumb (C072).
- **Lamps in a chain** take the mean of their current. A real WS2812B-V6 switches 12 mA for each colour, all lamps nearly at once: behind a current
  limit it may go dark where the simulated one shines. C024 adds up the peaks.
- **Batteries** neither warm nor age. **Capacitors** do not age, and how a ceramic one shrinks under voltage comes from typical curves.
- **Bipolar transistors** have the same gain at every temperature and no storage time. **Operational amplifiers** have one pole, no noise and no limit
  to their input.
- **Small voltages.** Nets are solved to about 10 uV, and finer only where a pin says how fine it reads (`resolution`). A converter without that shows
  wrong last digits; S039 names it if it never measured more than 5 mV.
- **Nominal values.** `sim` uses nothing else. `evolve` and `redteam` vary them, `redteam` not those of diodes, lamps and transistors.
- **Ranges.** `net VIN 8V..25V` is checked with all supplies at their lower ends and with all at their upper ends, never with one low and one high. No
  scenario runs at the ends by itself.
- **Two outputs on one net** are named (S037), but not through a resistor, a cable or a level shifter, nor an output against a supply. That a supply
  fights the regulator inside a chip, such as 5VOUT of a TMC2209, says only `sim`. **Two transistors in a row** are seen (S028) only between a
  declared supply and ground with at most 1 ohm on either side.
- **A gate that nobody holds** keeps its charge for ever, which S027 names, but not for a transistor inside a chip.

### Firmware and chips

All models but that of the ESP32-C3 follow manuals and datasheets alone, and their instructions were compared with QEMU. Driver and model of a chip
were written from the same documents: where both misread one, no test shows it.

| | refused with a message, among others | different without a word |
|---|---|---|
| CH32V003 | external crystal, MCO, SPI, the amplifier, timers that trigger each other, DMA bursts, writing flash and option bytes, LIN, IrDA, synchronous and mute mode | the speed setting of an output does not change its edges; an input that hangs in standby costs 100 uA (S031), an estimate |
| ESP32-C3 | the radio, the I2C unit, commands and wide modes of SPI, GDMA but for I2S, the second converter, attenuations but 12 dB, conversions that the digital controller of the ADC starts, sleeps but Light-sleep as our driver sets it, four lines to the flash, encrypted flash, writing where the program lies in its image, and more than 32 KiB of the flash that differ from the image (so an update over the air), and of the 537 functions of the ROM that ESP-IDF names 348, each by its name: most of the drivers of the flash, unpacking, AES, RSA, eFuses | an erase takes 70 ms, half of that on a real chip; old values that the cache holds after a write to flash are not noticed; its ROM does not compare the SHA-256 behind a loader, where a real one says that it is wrong and goes on; below 2.7 V it is off, a real one may do anything from 3.0 V down; its random numbers are the same in each run; its ROM copies a program to RAM in no time |
| STM32G431, STM32G474 | Standby, Shutdown, the detectors of VDDA (PVM1 and PVM2), pins that TAMP watches (its backup registers are there), LSCO, MCO above 100 MHz, timestamps, summer time and corrections of the calendar, option bytes, UCPD, an amplifier with a pin at its inverting input while its output stays inside, its calibration, converters that take turns, I2C as a target, SMBus, SPI with a single data line, receiving only or with a CRC; HRTIM1, SPI4, FMC and QUADSPI of the G474 | an amplifier whose output stays inside follows at once, where a real one takes 0.2 us at a gain of 16; the offset of comparators, up to 9 mV, and the linearity and drift of the converters are missing; a comparator sees a voltage that has rested and jumps up to 1 us late; asleep an input that hangs costs nothing; random numbers are the same in each run, and in two chips of one device |
| STM32G031 | LPTIM1, LPTIM2, oversampling, pins that TAMP watches, PA9 and PA10 at the pins of PA11 and PA12; it has no `hal_motor.h` | loops that jump about take longer on the chip; one that was never programmed starts its boot loader until its supply has been off once |
| STM32F405 | USB as a host, OTG_HS, Standby, what a battery at VBAT holds up, option bytes, SMBus, the break that a master of LIN sends, SPI with a single data line, receiving only or with a CRC, converters that take turns (interleaved, or by alternate triggers) | the converters are exact; a miss of the flash caches, DMA and the 4 cycles for each word of the CRC unit cost the core no time; our firmware leaves the brown-out detector off: with a supply that falls slowly the chip runs on below the 2.7 V that 168 MHz need (`redteam` warns), and it uses no crystal for the calendar; its random numbers are the same in each run |
| STM32F103 | USB, CAN, the calendar and the registers that VBAT holds up, Stop and Standby, programming and erasing the flash and its option bytes, MCO, EVENTOUT, two converters that work together, SMBus, the break that a master of LIN sends, SPI with a single data line, receiving only or with a CRC; it has no `hal_motor.h`, `hal_pulses.h`, `hal_can.h`, `hal_store.h` and `hal_sleep.h`, since nobody has written these drivers | the converters are exact; what the errata sheet ES096 says of I2C does not happen here, and our driver goes round it; a jump costs the same with and without the buffer that reads ahead; DMA costs the core no time |
| AT32M412, AT32M416 | of CAN: communication by a time table (TTCAN), time stamps, receiving frames with errors (RBALL), the bit that a node of CAN FD in trouble sends (ESI), the draft of CAN FD before ISO 11898-1, a transmission that is lost to another node (ALIF); of the amplifiers: inputs that a timer switches (TMR1EN), a pin at the inverting input while the output stays inside, a calibration voltage without CALEN; Standby, the voltage monitor (so also the false event of ES 1.1.1), CLKOUT (ES 1.2.3), alarms and corrections of the calendar, the user system data, the protected library and the checksum of the flash, the generator and the synchronisation of the DMA, start from the RAM or the boot loader, RS485, swapped pins and the time-out of USART, modes 8 to 13 of the timers, converters that work together in other ways than one after the other, SMBus | the converters are exact; what a clock at HEXT costs in Deepsleep (ES 1.2.1) stands without a number in the errata sheet and is missing; that a wake-up within three periods of LICK blocks the clocks while a debugger holds DEEPSLEEP_DEBUG (ES 1.1.3) does not happen here, and our driver waits those periods; DMA costs the core no time; an amplifier that has its output at a pin is there only with `amplifiers: 1`; the comparators have no offset, up to 15 mV, and see a voltage that has rested and jumps up to 1 us late; a value of the DAC is there at once; a frame of CAN FD on the bus of an AT32M412 is destroyed, where a real one ignores it, and the log says so; hal_dac.h is missing, for the DAC has 6 bits behind 68 kohm |
| RP2040 | the second core, the interpolators, the RTC, USB as a host, the counters and the streaming of XIP and the flash without its cache, interrupts and DMA of the SSI and DDR, commands to the flash but those that read, SLEEP and DORMANT, the reference of SysTick, the tables of the ROM for floating point and whatever else stands in it but its functions; its `hal.h` has no `hal_motor.h`, no sleep, no supply voltage | the flash beside the chip is part of its model: what stands there comes from the firmware, and the wires to it are shown at rest, so a fault in them is not found by a run; two that want the same bank of RAM do not wait, so a block that the DMA moves while the core polls comes up to 15% too soon; an LDM from SIO is a cycle too quick for each of its words; units take a word some 5 to 10 cycles sooner than a real chip; which of two lines of the cache of the flash goes for a new one differs on a real chip from run to run, and here it is always the one that was used least recently; TIME of the watchdog reads 1000000 for ever after a start from the RAM, as on a real chip, though the watchdog bites in time, and for a program in the flash it counts as the datasheet says, which nobody has compared; a PIO that listens at the pin of the chip's own serial port or SPI hears nothing of it; DMA, PIO and the other units draw no current of their own; where the ROM shows itself as a drive to take a program the chip only says so and stands; the converter is exact and takes no current, where a real one shows 77 of 4096 at a pin that only its own resistor holds low, and 172 less than all at one that it holds high; an open pin that nothing holds falls to low within microseconds, by the greatest leakage of the datasheet, and a real one kept its level for 10 ms. Its second stage has not run on a real chip yet |
| RP2354A | the second core, USB as a host, HSTX, OTP, random numbers, SHA-256, the RISC-V cores, states of low power, programs that run from RAM, images that name their entry (ENTRY_POINT) | the converter is exact; the ripple of the core supply is missing; a change of clock takes no time, and DMA costs the core none; an old line of the cache after an erase is not noticed; the two cycles until the core sees what a pad does are left out |

- **A program in the RAM of an STM32G431** begins in the simulation right at the end of the reset, with stack, first address and VTOR from its own vectors. The milliseconds of the debugger that puts
  it there, its breakpoints and the bits that it sets in DBGMCU are left out, and what lay in the flash is not known. After another reset the simulated chip stands still. The command that `nihilo firmware` prints for it was
  never run on a chip.
- **A program in the RAM of an STM32F103** begins in the simulation as the boot loader of the chip leaves it by the command Go: what AN3155 and AN2606 say of that, and VTOR at 0. The boot loader itself is not there,
  so a reset ends such a program for good. `nihilo dev --load` was tried with one that was written after the same two notes; no real chip has taken a program from it yet.
- **Processor.** Time is counted, not measured, on every chip but the ESP32-C3. On the CH32V003 what the chip has fetched ahead is not counted: 5 and
  9 instructions of 4 bytes take 10 and 18 cycles here, 8 and 16 on a real one (github.com/CaiB/CH32V003-Architecture-Exploration). The Arm cores
  follow Arm's manuals; by CoreMark the M4 is up to a quarter slower here than Arm says. Let a timer decide wherever time matters.
- **Firmware of others that sets up a whole chip** may end a scenario with S002 though it runs. What was tried, on 25 December 2026, built from its
  sources and played for 0.3 s with nothing around the chip: Klipper starts without a word on the STM32G431, the STM32G474 and the RP2354A. On the
  STM32F405 it is told of two things that the manual forbids: clocks of blocks that the chip does not have, and an endpoint of USB with less room
  than it says. Examples of Embassy start without a word on the RP2354A; on the STM32 they are told that they read the timer of the clock while it
  is off or in reset, and that they choose another clock for the RTC than the one that stands: the manual forbids both, the chip bears it. `expect
  fault mcu "TIM2 is used"` in a scenario takes such a thing as known. An example of esp-hal runs on the ESP32-C3 and is told one thing, that it
  uses the second timer group without a clock. Two things that it sets do nothing here, which a note says: no access is compared with the protection
  of memory (PMP) or with the triggers of the core. Of the general timers of the ESP32-C3 (`TIMG_T0`) three things are assumptions: copying the
  count takes no time, a timer that stands gives no alarm, and its divider goes on where it stood. No real chip was asked. Examples of Zephyr 4.3
  write to their serial port and blink on the STM32G031, the STM32G431, the STM32G474 and the RP2354A without a complaint. On the STM32F405 one is
  told that it sets the dividers of the buses after the clock of 168 MHz, and its converters on the RP2354A choose the function 15 of their pins,
  which that chip does not have: its pin driver cuts the 31 that it means to four bits. On the STM32 Zephyr switches the memory protection unit on:
  its registers hold what is written, but no access is compared with them, which a note says, so a stack that runs over is not stopped by it. Where
  Zephyr is told of a crystal that the board does not have it waits for it forever, and only the log says so.
- **ESP-IDF on the ESP32-C3.** `hello_world`, `blink`, `uart_echo` and `nvs_rw_value` of ESP-IDF v5.5.7 run as Espressif's tools build them, the one file of
  `idf.py merge-bin`, from the reset through the loader of the ROM, theirs, and FreeRTOS. What they write until their own work begins is what
  Espressif's emulator writes, but for the times, the revision of the chip and the mode of its flash. The last
  one keeps its settings (NVS) when the supply goes, and finds them as it does in the emulator. Nothing else of ESP-IDF was tried, nor were
  programs of Zephyr for this chip, and no real chip was asked. Three notes tell what is set and does nothing here: the protection of memory (PMP),
  that of memory and units (`SENSITIVE_..._PMS_...`), and the watch over the stack (`ASSIST_DEBUG`), so a stack that runs over is not found.

- **Flash without supply.** What a loss of the supply leaves half erased or half written is made up, and the error that the ECC of an STM32 raises
  then is not modelled.
- **A program that replaces itself** cannot run. `firmware/bus-loader` has never run on a chip, and takes a program from whoever can write to the bus.
- **A chip without supply.** That a sensor lives on through the pull-up of its bus is not told, nor that a pin of an STM32 that takes 5 V bears only
  4 V then.
- **Of several things that a model lacks** all but the STM32G0 and G4 tell a program only the first that it touches. Repair it and run again.
- **Crystals.** Their load is checked (C061, C065). Whether the chip is strong enough to start one is not.
- **Worn memory** never fails. S036 counts only what is written at an even pace within a scenario.
- **I2C of `hal.h`** is made in software: 271 to 289 kHz on the CH32V003 and some 345 kHz on the ESP32-C3 where 400 are asked for.
- **A pin that a program polls** misses a pulse between two looks, on the board as here, and nothing says so. An interrupt or a timer sees them all.
- **Displays.** `expect DISPLAY "text"` reads the letters of the package's own driver only, whole, and where nothing covers them.
  `expect DISPLAY shows "file.png"` compares the points that the program has written, as the model of the display has them: what ink, a slow glass or an old
  picture shining through makes of them nobody computes. A file of another size than the display is refused by the run, not by `check`.
- **Messages.** A character, a word of SPI, a frame of CAN and one of I2S are one event each; I2C has all its edges. In plain `sim` the net stays at
  rest meanwhile: `expect volts`, `expect pulses` and an oscilloscope see nothing, and the current of its bits is missing. `--exact` makes edges for
  serial lines, SPI and I2S. CAN and the pair of RS-485 stay at rest even there.
  In plain `sim` a clock at a pin with nothing else on its net rests as well, unless an `expect`, a promise or `--wave` names the net.
- **SPI as a target.** An STM32 that answers another chip follows each edge of the clock, also in plain `sim`: its bytes cost sixteen events each.
  Its registers are there; `hal_spi.h` is for controllers only, and the ESP32-C3, the RP2040 and the RP2354A cannot be targets here.
- **Two that talk at once on RS-485** are heard as one: where both say the same at the same time the character is good, where they differ it is broken.
  A chip that reads the edges of its input, as the CH32V003 does, gets those that a receiver makes of both: low where both say a space, and as it was
  where they differ.
  On a real pair it may then also be a wrong one that looks right, for nobody asks here which of the two drivers is the stronger.
  A controller whose serial port is simulated bit by bit, the CH32V003, hears nothing at all of the two.
- **Lines** are judged by their levels and one time constant. Nothing is reflected: a missing resistor at the end of an RS-485 line shows only if the
  levels suffer. Transceivers have typical values.
- **USB** was tried with `world/computer`, which follows the standard but is ours too, and with one real computer on an ESP32-C3. The simulated one
  knows no hubs, and notices every reset at once, which the real one did not. A device that it cannot understand it tries four times in 2 s, as Linux does,
  and then leaves it alone; how long Windows and macOS go on nobody has measured. The firmware of the STM32G4, the STM32F405, the RP2040
  and the RP2354A gives the computer a number for trials unless `usb-vendor` names another. To sell a device you need your own.

**Wireless network.** `radio/esp-at` is the module with the ESP32-C3 and Espressif's firmware ESP-AT. The model follows the published guide and was
compared neither with that firmware nor with a module. TLS, UDP, HTTP, Bluetooth and sleep are faults with their name, so what is sent goes out in the
clear. The network, `world/wlan`, is our own: no distance, no neighbours, no losses, and no way to a real one but a port of this computer (`WlanDoor`), through which `nihilo dev --device` looks at a simulated device.
What a radio does to it, `delay` and `held`, somebody has to say; how often a real one does nobody has measured. As a server the module lets in one computer; what the firmware itself gives a second one with
`AT+CIPSERVERMAXCONN=1` its guide does not say, nor whether `AT+CIPRECVTYPE` holds for connections that come later, as the driver expects. The module comes without that firmware,
and Nihilo neither brings nor writes it; the test of finished boards notices only if a scenario expects what the server hears. No
module of the kind that is ordered, ESP32-C3-MINI-1-N4X, has been compared with it: what was measured on an ESP32-C3 was measured on revision 0.4 of the
chip, and this one has 1.1. Espressif calls the hardware the same; the functions in the ROM have other addresses. The simulated chip says that it is
0.4, so programs of others that are built for 1.1 only do not start in it.

### Motors and mechanics

- **Contact.** Links pass through each other, the table and the floor. `sim` of a machine tells afterwards which links would have hit each other or what stands in the `scene`
  (J026). Only the pads of links push, and the corners of what is `loose` in the `scene`: against the `ground`, which is flat, and against boxes and cylinders, and never edge against edge. A cup
  that lies across the edge of a table, or a plank across two rails, goes through, and J026 says so.
- **A cylinder stands on eight points of each rim.** It tips over a little sooner than a round one, by 8 % of its radius in the worst direction, and rolls as an octagon.
- **Friction of a pair** is one number, the same in all directions and at all speeds. Nothing holds against turning on the spot but the distance between points: one ball finger on each side lets a cup swing.
  Nothing soft, no cloth, no water in a cup. Whether a real hand holds a real cup is not told by that.
- **Of a large machine**, played with joints of a few numbers, a cup moves as in full, and what presses by newtons is judged with a tenth to spare, an estimate. The bench that plays a joint alone in full
  knows the cup only as the load at its shaft. The page shows a cup where it begins, and in the page's own simulation links pass through it.
- **How stiff a pad is**, is an estimate unless the source says it. `check` does not count what a leg has to bear when a loose machine
  stands on it: only a scenario shows that.
- **Rods.** A `rod` is a spring without play between two points. It goes through everything, and its balls tilt as far as they like. Pictures and solids show it as a round bar from ball to ball
  without its ends, 2 mm thick where nobody says how thick it is, and the solids leave such a one out. Its ends are not among the parts that `fab` orders. In `redteam` a rod counts as broken
  only where the scenario without an attack has not broken it already. `watch` and `sim --quick` do not
  calculate a machine with rods or with a belt `over` a joint, and say so.
- **Blows.** The end of a joint is as good as rigid and does not bounce, and the force of a blow depends on the step of time: take none for a design.
- **Friction** is the same at rest and in motion, and at every temperature. A gear that passes on less than half its power locks itself, which a real
  one need not do.
- **Motors** induce sines and have the same inductance in every direction. Only `motor/brushless` knows cogging, an estimate, and a torque that grows
  more slowly at high current. Motor and circuit hear of each other every 50 us, 20 us with `--exact`: one whose L/R is shorter is not right.
  Stepping motors, `model/stepper`, pull with the same torque for each ampere at any current and speed: a real one loses torque at high speed earlier.
- **Loads on solids** are those that you write, at rest and at room temperature. Buckling, fatigue, creep of plastics, blows, the solid's own weight
  and prints that are hollow inside are left out: a printed bracket that holds a load for months can break though `check` is content.
- **Printing** (`print.md`): hours and grams are estimates for one slicer at its usual speeds, fitted to it and not to a printer. How a piece
  lies is chosen by time alone, among some forty ways, unless its source says `down`: which side shall look good, how strong it is across its layers without a `load`, and
  where supports cannot be taken out again, nobody asked. For 63 pieces of `examples/duck` the slicer itself takes 142 h as they are laid and
  194 h as they are drawn; six of them would be faster as drawn, one of these by a quarter. What is of rubber (TPU) was held against nothing,
  and the sheet says so. The beds (`print/bed-1.3mf`) keep 12 mm between two pieces: PrusaSlicer 2.7.2 with supports as a grid found no paths in
  each other on the 17 beds of `examples/duck`, and 145 h for all of them where the sheet says 140; nothing looks for fewer beds than the first way finds,
  and other slicers were not asked.
- **Shapes from files** (`file` in a `solid`) are taken as full. What they bear is not looked at, and
  where closed bodies in one file overlap, their weight counts twice. Two of neighbouring links may lie in each other around their joint: `check` tells
  where they do so farther from the axis than at rest, not whether the opening that this needs can be cut without a hole in the skin.
- **Skins** of triangles (STL) do not go into the STEP file of the machine. A free form of a STEP file is measured by triangles within 0.005 mm of
  it; one free form within another, as a curved shell has it, is refused: bring that as STL. Screws and cables behind a skin are not looked at. An
  opening is judged for parts of which the source says where they stand, and only that the way is free, not that a plug or a finger gets there.
- **Screws** are computed as EN 1993-1-8 does, without its safety factors, but not whether they come loose or what a threaded insert holds.
- **Making it.** Walls, sizes and corners are held against what two makers publish, but not the reach of a tool, clamping, warping, fits, or whether a
  press gets between two flanges.
- **The page of the steps in another language** comes from `solids --words`; `fab` packs the English one only.
- **Pictures of steps** show what an assembly says. Cables and what `do` tells are not drawn, only what it is done to; what comes tilted is drawn in its place, with the
  arrow of `from`. Which side is shown is chosen by how much of the new part is seen; nobody has built a device by them yet.
- **`out`** does not ask what still holds the parts of an assembly that was put in, once its screws are out; for the screws of the same assembly `M011` does.
- **Assemblies** are tried with one straight movement for each step, in one pose, without hands, cables, gravity and the screws of the device.
- **Gears.** `gear` makes cycloidal ones only. Its strength is for one load at room temperature, its efficiency a mean from the friction in the
  source, its life that of the bearings alone (ISO 281). Wear and the errors of a printer are left out.
- **`gear/reducer`** begins with its input at 0, whatever `pose` says of the joint behind it. Away from 0 a scenario begins with a torque that no gear
  bears.
- **`servo/sg90`** is made of what two makers and a seller print, and no one has measured it. Copies of it differ in travel, in the pulse for it and
  in torque: `low`, `high`, `travel` and `stops` are to be set to what yours does. Its currents are estimates. That it burns when it stays blocked
  is said in a note and not simulated; a servo that turns on and on is not in the registry.
- **`servo/sts3215`** has the friction that others have measured and a part that grows with the torque, an estimate. Backlash of up to 0.5 degrees, a
  part of its position loop and its torque limit while braking are missing. At the rated load it draws 0.69 A; its datasheet says 0.9 A. While
  something holds its shaft the goal inside it runs on: told to open again, a gripper presses until that goal has come back, in one device for two
  seconds. Nobody knows whether a real one does so.
- **`firmware/foc`** has run on no real chip and with no motor. It has no field weakening, and an encoder that repeats one valid angle looks like a
  blocked rotor. **`firmware/motion`** plans joints, not a line in space, and knows no limit of place or torque. After a fault each joint of
  **`firmware/joint-group`** brakes for itself, so an arm leaves its way. **`firmware/joint-buses`** has moved 32 played joints, and with motors
  only two, one on each bus of a chip on a bench (`examples/joint24/pair`). When the first of its two chips fails, the second says that it is alone, but nobody takes over the first one's joints. **`firmware/arm-weight`** knows links in a chain on a base that stands level, by
  the numbers of a table that somebody types off the source: not what the hand carries, and nothing that speeding up takes.
- **`nihilo fit`** finds its uncertainty too small, and the rotors of one simulated arm 14 to 20 % too light.
- **Bodies** know no cables that pull, nothing soft and no air. The hardest pose is searched from 65 starts, and a worse one may remain.

### Heat, light and sound

- **Heat is an average over the scenario.** An alarm that sounds for one second out of five gives only a warning (P001, P003), even if it sounds in
  the field until somebody comes.
- **How seldom something happens** nobody checks: `once in 10min` in a scenario is what its designer says, and `check` and the report list it. Within
  such a scenario its average heat is judged, and its worst second gives a warning only. P002, P003 and P012 take it for something that goes on.
- **Moving air** (`air 5m/s` in a scenario) is the word of its author: no fan, inlet or duct is computed, and nobody asks whether the air gets there. It goes
  along both faces of a bare board from an unknown side, and what parts do to it is left out. An `enclosure` and the scenario of a machine refuse it, so
  the boards of a machine are judged in still air. So are `expect temperature`, tracks (P003), attacks and faults.
- **What a part bears inside** is judged where its package names `junction`. With `ambient` alone only what surrounds it is, and P015 tells of it
  when its own heat goes beyond that. Of coils (`Inductor`) some makers mean the air as well, Murata does; `fab` counts their own heat, on the
  safe side.
- **In `sim` every part is as warm as the room.** What gets hot goes on working as if cool. `P007` tells by how much a sensor will feel its own
  device.
- **Heat from a part of the `harness`** warms neither board nor case. What will sit inside the device has to be a part of its board.
- **Parts store no heat** unless their package says what they weigh, nor do heat sinks. They get warm later than said, never sooner. The tip of an iron, or whatever
  else is hot beside the board, is not looked at.
- **A `body` over the board** is a box: it carries no heat and holds none back, screens no aerial, and nobody says what holds it. A `door` or an ear of the enclosure in its way is not told of. It is in no STEP file.
- **A `heatsink`** is in no drawing, list of parts or enclosure, and nobody asks whether its pad insulates. The placer does not keep hot parts apart.
- **P005 is an estimate** of what radiates, without supplies, converters, clocks inside chips and plugs. Passing it is no proof of passing a
  laboratory.
- **Light, sound and heat reach no sensor of the device**, nor does the field of a magnet in its case. A scenario has to set what a sensor sees.
- **The magnet of a shaft** is judged (C076) where the package says which field its chip needs: those of the MT6701 and of the KTH7812 say nothing
  of it, and `check` stays silent there.

How far each number can be trusted stands in [PHYSICS.md](PHYSICS.md).

## Attacks and faults

`redteam` does to a device what its connectors, supplies, buses, tolerances and stimuli allow. What is not in its list was not survived but not tried:

- **No attack** is a charger that gives 9 to 20 V unasked, a surge or a burst after IEC 61000-4, lightning, mains, water, dust, a fall, vibration, a
  radio nearby, or age.
- **Sparks** jump into the contacts of connectors only, not through the air, and not into buttons, screws, ground or the enclosure. A pin counts as
  damaged by the current and charge that its rating for handling (HBM) stands for. Latch-up and the field of a spark are not modelled.
- **A spark across a capacitor or a resistor** is told (R020) but not judged: what they bear for nanoseconds hardly a maker says.
- **Tolerances.** Two of the corners and two random devices are played through the scenarios of up to a minute, each from the moment the supply comes,
  until that takes as long as all other attacks; R026 names what was left out. What one scenario leaves behind for the next is not tried on them. The other corners and devices are judged by one scenario only: the one with the word `judge`, or
  else the one whose promises are about most things.
- **What a device says by itself now and then** is listened for at least a minute, but no longer than about five minutes of a processor beyond
  the length of the scenario: a motor whose every pulse is computed is heard for seconds only. R031 says for how long.
- **The device that is struck has nominal values.** Where no package says how much pieces differ, 20 % for capacitors and 5 % for supplies are
  assumed.
- **One thing at a time**, or two out of heat, a supply away and back, a USB plug away and back, and a button. Cells are turned round all together.
- **Few promises.** A device whose scenarios promise little survives nearly everything: R008, R022 and R023 say where nobody could tell.
- **`clock wrap`** lets the clock begin again once. What a program adds up or runs out of over days is not looked for.

`nihilo faults` breaks every part of a device once and judges by its `safety` block.

- **At most eight moments** for each fault. What is dangerous only at another one is not found.
- **Second faults** are looked for among parts one or two signals away, 16 for each fault that nobody is told of. Two at the same moment are not
  tried.
- **Somebody was told**, it says, as soon as a line, a lamp, a sound or a picture differs from those without the fault. What it means nobody checks.
- **Pins at the bridge of a switching converter** that open after another fault or beside it are left out where the circuit with the switches of both is
  too slow, for each pulse has to be played then, and any two faults whose switches alone break a promise. H010 names them.
  Alone such a pin is tried, but a story of more than half a second is hardly ever decided (H008): `buck.SW open` in `examples/joint24` gave up after 52 minutes of
  a processor, at 0.56 s of `stop-brakes`. In `faults` with nothing named, this holds up all others in its row: name them, and `buck` in a run of its own.
- **What is overloaded only on the average** of a longer time than the fault is played is neither broken nor named.
- **A quantity counts as at rest** when it comes nearer to its limit by less than a hundredth of the way in 10 s. One that is faster counts as well if the sound device
  creeps the same way and was watched until it came to rest, no net and no temperature on the board goes another way than there, and the limit is more than ten minutes away at that
  speed. What such a fault does only later is not seen if nothing but a counter in a chip announces it.
- **Not played** are shorts between tracks of different parts, what happens inside a chip, a clock that runs too slow or too fast, scenarios with
  several devices (H010 says so), a coupling or a magnet that comes loose from its shaft, wires of different things in one cable, and a wire that touches metal other than ground.
- `world/bench-supply` gives any current, so a short across it leaves half its voltage and the rest works on. Take `world/adapter`.
- It is no certificate, and knows no failure rates and no common cause.

`redteam mad` replaces the firmware of a device by one that holds its pins in the worst ways, and judges by the `safety` block (R021). It tries 6
patterns of all pins and 3 of each, at rest or at 1 kHz, but no pairs of pins, no other beats, and no firmware that goes mad in the midst of its work.
A device without `safety` is not tried: R025 says so if it has a motor or a part that tells its temperature, and nothing does for any other heater.

## Emergency stop

- **It is a search and no proof.** `check` looks in the drawing for a way that keeps a net of `cuts` alive after the button is pressed, and J021 says
  that it found none. It does not replace a person who knows safety. There are surely gaps.
- **J020 names the first way that it finds.** Close it and ask again: there may be another. It also refuses circuits that are right: many with a part
  of zero ohms at a pin; the block `block/stop-two-channels` with one channel connected; and a gate that the button pulls low through a diode.
- **Only what `cuts` names is looked at**: not what falls, what still turns, or another supply. In `examples/arm6` the stop is about the drives of base,
  shoulder and elbow alone. Relays on the boards of the joints make the arm sink and not fall. They hold nothing, a joint tells that a contact at rest has become bad only after a release with its supply on and at least 1 Nm on it, and with one relay stuck about half the brake is left. The three servos of its wrist may go on pushing: the capacitors on the boards of the joints feed them.
  For how long nobody has computed.
- **An arm that stops by itself stops pressing, and stays held.** It gives way only to whoever pushes a joint by more than 2 degrees against its spring:
  some 4 Nm in `examples/arm6`, 35 N at 120 mm from the axis. Whoever is pinned and cannot push needs the button or `off`, and then the arm sinks.
  `clear` does not let go. Until the hub notices, a joint presses with all it may. Nobody belongs within reach of an arm that is switched on.
- **J024 says that the search could not tell**, and it can meet a sound machine: a converter whose output net has no stated volts counts as one that
  may give any. Write the volts at that net and ask again.
- **Not looked at**: contacts that weld, parts that age, two failures at once, water, solder where it does not belong. J021 lists all of it, each
  single part that the stop hangs on, and pins between which solder would end it.
- **Time.** How long a net takes to fall is measured only where a scenario presses the button (J023), with the parts as drawn.
- **Firmware gone mad** (J025) tries so much: pins open, high, low, pulled up or at 25 kHz, all alike, every other one or one against the rest. No
  other combination is tried, no analog output, no bus, no other beat. What a resting pin brings about only after more than 0.5 s, or a toggling one
  after more than 50 ms, it misses. A chip without a model does nothing there, one with too little supply works on, and a board without firmware of
  ours is not tried.
- **Neither sees** a beat that comes from outside through a capacitor, or a ground wire so thin that a load lifts the ground of the button.
- **What starts again** when the button is let go of is told, but is no fault.
- `stop` belongs to machines. A device alone can say with `safety` what has to hold, and nobody searches its circuit for a way around its button.

## Board and factory

- **The production test** counts missing and turned parts, open joints and bridges between neighbours, and apart from them what no instrument shows,
  such as a small capacitor beside a large one. For that the factory needs a camera; what JLCPCB publishes does not say whether it looks at every
  order. A part of a wrong value, a damaged one and a poor joint that conducts are not counted. Of a display a person is asked only whether it shows
  something. Plug a finished device into its real cable once: an open wire of RS-485 may stay unseen.
- **No jig has held a board**, and `test.py` was tried with simulated boards only. Its limits come from assumed tolerances, and the diodes in all
  chips are held against one model: a step that fails at every board may be a wrong limit. Its contacts suit a jig, not a machine with flying probes.
- **`NIHILO_FEW_BOARDS=1`** starts only a few good boards and their opposites when a test is planned (22 of 512), which takes a fraction of the
  time, and asks for twice what they lie apart. Use it to look at a plan, not to order by: its limits let pass a sensor that is 5 degrees off, a
  good board beyond a threshold of the firmware that none of the few gets to is refused, `Q013` and `Q014` are told less often.
  `NIHILO_EVERY_BOARD=1` has all start and tells where the few would refuse one (`Q016`). Without either all start.
- **CAN FD in the production test** through an adapter that is a serial port (slcan) has 2 or 5 Mbit/s for the data and no other rate; `test.py` says
  so when it begins. An adapter that Linux shows as a network has all.
- **Pairs** get their impedance from a computed field, within 1 % of published solutions; no test strip was measured.
- **Converters.** Which capacitor belongs to the switch inside a chip the placer does not know: say it with `place .. near`. The maker of the RP2354A
  asks for one exact layout around its regulator; the program keeps distances only.
- **Pads 0.2 mm wide**, as at a pitch of 0.4 mm, follow from two numbers of the factory, which does not say so itself. Ask before you order many.
- **Where boards bend** only ceramic capacitors of 1206 and larger are watched (F028), not smaller ones, crystals or a narrow neck.
- **Enclosures and jigs** were never printed. Gaps and holes come from datasheets. Print one of each first. A display hangs on its soldered pins
  alone.
- **Prices** are those of the day that a package names, and nobody asks a supplier for stock. Those of boards with four and six layers are estimates,
  and thicker copper is not priced.
- **Parts that are given up** `check` knows only where their package says so (C040). Look at the maker's page of all others.
- **Law.** The compiler does not know the rules for selling a device: safety, radio, waste, batteries.

`decompile` reads the files that a factory gets, and is exact about nets.

- Tracks, areas and the source of the firmware do not come back. It reads no photographs and no project files of other programs.
- Without names in the files (Gerber X2) a part of a crowded board can be given to the wrong pads: of 189 parts beside each other 135 were found, at
  least 12 of them wrong. A warning says where.
- A pin whose name holds a slash, as in `imu/icm45686`, is written without quotes, and `check` says L010: write `u1."AP_SDO/AP_AD0"`.
- An empty file for the paste of one side counts as a missing one: the bare pads of that side come back with paste.
- Damage that nothing else contradicts, such as a wrong digit in a drill file, goes unnoticed.

## Machines

- **What the source says is believed**: that a cable is long enough, that a link has room for its unit, that a motor gives the `torque` of its joint,
  that `bus` lists the frames that the firmware sends.
- **Not looked at on the way of the joints**: cables, boards and cases on the links, what the arm carries, and how far anything bends. `check` turns
  each joint alone and two at their limits (J028).
- **One circuit, one ground point.** What the ground wires lose is taken from the supply wires. A signal that does not bear the difference is reported
  (S019), but no transfer fails by it.
- **`redteam`** cuts each cable and wire, loosens each cable, holds each joint and presses each stop, once, at the moment of the fastest motion.
  Shorts between wires, a joint that somebody throws, and tolerances are not tried. All other attacks are made on each device alone.
- **A machine that stands still** after a cut cable counts as well behaved, also if only a person gets it going again.
- **Temperature.** Parts on boards are judged as if the scenario went on for good, a winding only by what it reaches within it: one that takes minutes
  to get hot passes.
- A machine has no `safety` and no `limits { cost }`, and does not hold its devices to their `supply-current`. Links, bearings, screws and cables have
  no price: `check` and `fab` add up the boards.
- **A machine in a machine** is checked as one whole, and scenarios of the inner one are not played. What a level takes from
  outside is the sum of the `supply-current` of its units, as if all took it at once; losses in cables are not in it. A large machine without joints is played with
  its boards in their small form (S055): `examples/busbars` with its 62 in all four scenarios in 4 min 52 s on four cores from nothing on 1 January 2027, and nobody has waited
  for it in full. What the small form leaves out there stands at S055: what flows in single parts, their heat, a chip kept half alive by another board, the grounds of two boards.
  That it says the same as the boards in full was held against the full run for two pairs of boards, whole and with a wire cut
  (`tests/between.rs`; by hand also with the other wires cut, at -40 and at 85 °C), and for four of the modules (`boards_on_one_line_answer_as_in_full` in nihilo-native).
- **Shapes in the page of a machine** have at most 25,000 triangles each. A finer one, such as a skin from a scanner, is drawn with fewer, and `nihilo view` says which and by how
  much it is beside the full shape at most; a closed shell stays closed. Only the picture is that rough: files for the factory, weights and what touches what come from the full shape.
- **The page of a machine, `nihilo view --page`,** shows how it moves and says nothing of whether anything passes. In it no firmware runs, no message is lost, nothing gets in the way of a joint, what falls lies on two balls within each longer
  link and not on its real shape, and links go through each
  other. A drive is awake when a plan begins, and after an emergency stop its windings brake at once: how long its relays take
  is left out. In a servo without supply only its gears rub. Volts at a cable follow the currents of the
  step before; what a board turns into another voltage, such as the 12 V of the servos of `examples/arm6`, stays as it is. Where a cable cannot carry what its joints ask for, the volts jump about; that
  joint is then told as beyond its numbers. The air has 25 °C.
- **What a camera sees** is where its picture would be, by the angles that its maker gives, as through a pinhole. No picture is made: whether it is sharp, bright enough or large enough to know a cup by is left
  out, and so is a thing of which only the middle is hidden or only the middle is seen. Scenarios are looked at each millisecond. `redteam` does not judge `sees`, and a machine too large to be computed in full
  leaves it open.
- **`nihilo sim` of a machine that is too large for minutes** moves it as that page does, with all that is said there, and judges by the hardest seconds of a few joints. Of joints with the same numbers, gear,
  limits and orders it plays the one whose motor, the one whose gear and the one whose speed came closest to the end, each for a second. Of the others it says that they were pressed less in each of the three; that none of them had less
  volts at the same moment, or a torque and a speed that are worse together, nobody has computed. Whoever leads the joints is played in full, but against joints of a few numbers, which answer no question about parameters but what was written before, cannot be calibrated and have no fault but silence, stop and lost supply. What hits what is looked at each millisecond.
  How far a link stands from where the full machine has it is taken as 10 mm and 2 degrees at most, an estimate from the hand of `examples/arm6`; a body on two feet has not been held against a run in full.
  Each joint begins at rest 0.4 s before that second. All of its motor is as warm as the few numbers had its winding by then, in air of 25 °C, so that the firmware, which begins with the thermistor, knows that;
  the housing is some K warmer than it was. The motor of a servo, boards and transistors begin cold. An integral or a fault from before is lost. The volts of its supply are given and do not answer to what it draws; the current of its regulator and of the other joints
  is in them only as the watched machine had it. The other joints do not answer to it either: what acts at its shaft is what the watched machine had there, on a disc of 0.05 kg m² for a drive and 0.0025 for a servo, so that
  a joint that goes another way than the watched one meets the load of the old way. It hears its orders alone on the bus, with none lost. What it learned in its calibration
  is that of `examples/arm6`. `examples/joint24` and the servo STS3215 can be judged so far; the servo hears a goal in one packet of its own and not in one for three. A joint behind another gear is played as
  the same way of its shaft: the firmware there still believes in 15:1, and neither play nor the wear of that gear is in it.

## What the commands leave out

- `nihilo sim --live` keeps pace with the clock as well as the computer allows. Its ports have no DTR and RTS, and on Windows every program of that
  computer can connect to them.
- The page of a machine that `nihilo dev` serves has a simple simulation of its own beside the full one. When that is another one and shown, it goes through all that was done since it was opened, if that takes no more than a second. Otherwise it
  begins at 0 and says so: what was moved stands where it stood, but what the device had learnt or counted is gone, the curves begin anew, and text that was sent is not sent again.
- `nihilo dev` says once a second how well it keeps pace, and a large machine in full does not: what it falls behind is lost to the clock,
  never to the device. By steps the answers are those of `nihilo step` as long as one guest alone does things; what another does to the device takes
  effect when it arrives, and that is another moment each time. Nothing on the wire is encrypted, and the word in the address is all that keeps others out
  with `--lan`. If the program is interrupted, `build/dev/wire` stays behind with an address at which nobody is. It looks at the files ten times a second and does not see a change that
  leaves the size and the time of a file as they were. A guest that acts on the device while the new one catches up waits until that has taken over, some 4 s by the clock and longer by steps. A board that
  is being laid out for the page when something is saved is not dropped at once; except on Linux it takes processors from the new round until it is.
- What a camera sees over the wire of `nihilo dev` is the scene of the page through a pinhole: straight lines stay straight, everything is sharp, and there is no shutter that goes line
  by line. Noise and exposure are those of `light` in its package, if that has it: a camera settles at once at the exposure that libcamera would reach after some pictures, by the plain mean of the picture; a pixel scatters
  alone, with the light it got, where a real one shares its noise with those beside it, for each of them sees one colour. What the dark itself draws, hot pixels, flickering lamps and the gain of single colours under a yellow lamp are left out. `examples/fetch/looks.py` brings its cup in 200 of 200
  trials with such pictures, in 20 to 2000 lx; that says nothing of blur, of a lamp at one side or of a camera that hangs a little crooked. The time that it takes to the computer is what `late` says in the source, the same for each one, and 0 if it says nothing. Shadows and colours are those of the page, one lamp and an even room; `light` only says how much of it there is. Displays and lamps are dark. Its pixels are square: across
  it sees the angle that its maker says, up and down as much as its rows give, which can be a few degrees less or more than its maker says (66 x 41 degrees become 66 x 40.1). `expect eye sees ..` takes both angles of the maker. A picture of 1280 x 720 of a
  lever with four boards takes about a seventh of a second on four cores, so a camera of 50 pictures a second is far from the pace of the clock.
- `nihilo small` has no rule for a bridge without a coil or a motor behind it (S042), and makes no small form of a machine; `sim`, `view` and `fab` make one of a large machine without joints (S055). `--play` plays single devices
  with it. What is tried of a supply is its voltage and what is taken from it on the average of a millisecond; shorter peaks are not held against the form. A current that flows
  evenly from its last change to the end of a run is missing from what is taken, and so a board that leaves its range by such a one alone is not told (S045).
  The range is that of all scenarios together: 5 V in the cold and 4 V in the heat count as 4 V in the cold, too. Not looked at at all are the speed of what turns
  and what a sensor feels. A form that leaves its range is not repaired, the whole scenario is played again in full.
  On 27 December the small form was equal, by the comparison at S043, in all scenarios of `examples/sentinel` (8), `room-climate` (4), `wifi-lamp` (2) and of the blind boards
  `hand-warmer` (13), `freezer-door` (11), `busbar-thermometer` (15) and `light-bar` (10). Of `honey-scale` it was not, see below.
  How many times as fast as the clock it plays, one scenario each, twice or more, on one core of a shared server on 2 January 2027: `sentinel` 16 to 22 (`boot`), `wifi-lamp` 21 to 26 (`switched`),
  `hand-warmer` 19 to 23 (`touch`), `honey-scale` 7 to 8 (`first-jar`), `light-bar` 4 (`told-colours`), `busbar-thermometer` 3 to 4 (`reads`, `hot`). With other work on the same computer it was half of that.
  Boards with a motor stay far below the clock, `joint24` at a fifth at most, `blower/drive` below a twentieth, and so does `brain` at a fifth. The numbers that stood here from 27 December were up to four times higher;
  the program of 29 December no longer reached them either.
  Before the comparison `nihilo small` says how many times the clock the form reaches. A step-up converter with a load of some mA, and one with a diode in place of its high side at any
  load, stay below 5: their bursts are computed pulse by pulse. So does a transistor that firmware switches some thousand times a second for a lamp.
  Of `examples/joint24`, the board with a motor, the small form is not proven. It takes four to seven seconds there for one of the device. On 27 December it was equal in 16 of its 23
  scenarios (`wakes`, `unplugged`, `pushed-in`, `silence`, `stall`, `stop`, `strong`, `ten-amps`, `falls`, `contact-welded`, `asked-by-a-jig`, `magnet-lost`, `magnet-slips`,
  `brakes-without-supply`, `phase-to-ground`, `too-hot`) and not in `stop-brakes`, `supply-gone-brakes`, `spun-by-hand`, `stop-pin-held`, `wrong-angle`, `nobody-takes-it-back` and `remembers`. Later that
  day the converters below were changed, and since then only `wakes` and `silence` have been compared again.
  Where the comparison refuses the small form it says so (S043), and what counts there is the full run: look at that. On 28 December these were known to be refused. None of them says that it is equal.
  - An edge that a millivolt decides: `power/lmr16030` in `into-load`, where the output creeps up to 1 % below the voltage at which the chip goes faster (in full it gets past, in the small form it stays there);
    `power/tps61023` in `little` and `fed-back`; `examples/blind/honey-scale` in `fill`, where one step of 24 bits lights the lamp one reading later, in `strong-bar` and in `leaning`; `block/load-cell` in `other-supply` and `examples/blocks/scale` in `broken`, two and three steps of 24 bits.
  - Meters that tell 1 to 3 uV of a shunt apart, beside a converter whose bursts fall at other moments: `examples/blocks/stop-valve`; `block/current-both-ways`, which reads 9 us after 19 A have jumped. `examples/blocks/two-supplies` in `hand-over` reads the ripple of such bursts, 924 in place of 921 steps. The chips for cells of the bq series differ by up to 24 of
    several thousand edges of their bus, by two steps of a converter or by 7 ms of a timer: `bq24074`, `bq76930`, `bq76940`, `bq79616`. `bq27220` in `counts` and `learns` looks at its shunt within microseconds of a jump by 1 A,
    so the mean of that one second is 393 mA in place of 359 mA.
  - Nets that nothing holds, and charge in junctions that have no capacitor beside them: `display/tsc2046` and `model/spi` with their reference open, `diode/schottky` in `blocks`, `diode/smbj` in `stands`, `analog/multiplexer` in `below-ground`.
  - Differences of microvolts and nanoamperes around 0, against which 5 % is no measure: `block/thermistor` in `shorted`, `battery/bq24074` in `short`, `motor-driver/stepper` in `asleep`, `motor-driver/drv8838` in `drives`, `motor-driver/tmc2240` in `over-one-wire`, `motor-driver/tmc5160` in `stops-at-a-switch` and `encoder-runs-away`, `motor-driver/three-phase` in `three-currents`, `limits-the-current` and `regulates-and-compares`, `transistor/bipolar` in `the-least-gain`.
  - `gate-driver/ucc27201a` and `gate-driver/half-bridge` in `delays`: gates that are pulled down at 0.0171 V in place of 0.0176 V on the average.
  - A step-up converter that pulses now and then under a small load: `battery/ip5306` in `counted` and `fed-back`. In the small form it is woken in the middle of a period, where the whole one waits for the
    next, so its bursts hold up to half a period more: the cell gives 72.7 mA in place of 63.3 mA, and the charge that the chip counts is 9 % to 19 % larger. What it feeds is as in full.
  - What a transistor keeps in its base when it goes off: the couplers `isolator/ltv817s`, `isolator/el817s`, `isolator/el357n` and `model/optocoupler` take some 30 us at 10 kohm, and in the small form
    what is over within 20 us is over at once.
  - A program that prints the microseconds of its own clock: `firmware/black-box` in `tells-what-was` says 16760 in place of 16759, and `firmware/joint-buses` in `in-step` 1340 in place of 1342; a letter that a program sends is not forgiven.
    In its `torn-cable` and `torn-wire` a line is at 0.3 to 0.8 V on the average, in full too, as the moments fall. `world/watched-joint` in `stopped` has one byte of a frame that is 1 less.
  - A warning that names a voltage while the supply still rises: `analog/lm2903` and `analog/tlv1701` in `compares` say -0.11 V in place of -0.10 V.
  Of `power/mt3608l`, `power/lm27313` and of the test board of `gate-driver/drv8301`, whose outputs lead to no coil, it makes none (S042).
  Each of seven errors put in on purpose is refused in one scenario at least. A current that is measured 2 % too small changes no reading, because the control makes up for it; it shows in
  the torque.
  That a supply gives as much charge as is taken from it is computed so in the small form, but no run checks it by itself: only tests do.
  Of the outputs of a controller the number of edges is compared (by 2 they may differ, for the last pulse), not their order. Of the frames of a bus nobody knows
  which bytes are numbers: a state that a program tells as a number may be off by 1 behind a reading that is another one, and nobody says so.
- `nihilo view --page` simulates in its page whatever device has a small form, one at a time. It says when a supply, a plug, the
  air or anything that one sets leaves the range in which its simplified circuit was held against the whole one, when that differs in a scenario,
  and when nobody has held it, as in a scenario longer than 60 s. Each is watched on its own: values that were all tried, but never together, are not told. The light, the ground and the timbre of a
  sounder are for show, and so is how bright a lamp looks, and that a pale piece up to 3 mm thick that lies before it shines in its place; whether it shines, in what colour, and how high a tone is are computed. A tone is heard
  at the pins of a controller that drive the sounder; what an amplifier with a chip of its own plays is not heard yet. What a package or a design
  says about itself stands on the page in its own words, also where the page speaks Chinese. The pace is that of the machine that shows the page:
  below that of the clock the page says so and names what takes the time.
- `nh_watched`, a joint for watching, is a motor with its board in 20 numbers and says nothing about whether something holds. For `examples/joint24` they come from four full runs of 1.2 to 1.5 s with a lever of 1 kg.
  In a run of 1.5 s that they were not made from, at 21 V, with other stiffness and hands that push, the angle was 0.27 degrees off at the worst moment, the torque of the gear 3 % and the current of the supply 8 % (root of the
  mean square over 10 ms). With a gear of 0.5 degrees of play it was 0.45 degrees, 6 % and 7 %. In air of 72 °C it was 2.2 degrees, 16 % and 34 %: the firmware reads its thermometers through a filter and pushes as if it were cold for some 30 ms,
  and this joint knows them at once. While the supply falls until the board gives up, and its brake holds the lever, it was 0.3 degrees. That brake comes 12 ms after the bridge has let go, out of the runs; the sheet of its relays says 10 ms. Left out are the ripple of the current, the cogging of the motor, the heat of the board, what a
  supply above 27 V does, calibration, limits of the angle, and every fault but silence and too little voltage. Between which volts, speeds, torques and temperatures it was that near stands in `examples/joint24/watched.json`,
  and `believable` says no while it is warm, asleep or without enough supply.
  Such numbers exist for `joint24` alone, and a test makes them, not yet a command.
- `nh_servo`, the bus servo STS3215 for watching, has the motor, the position loop and the protection of its package and leaves out its wire: a goal acts from the moment at which its
  packet has come. As the hub of `examples/arm6` orders it, with a third of its supply, from 11 V to 12.6 V, up to 1.2 N m and 40 °C, it was 0.07 degrees off the whole servo at the worst moment
  of three runs, less than a step of its encoder; with all of its supply 0.7 degrees. That is how near it is to our model of the servo, not to one on a table: what that leaves out is
  left out here too. `examples/arm6/hub/servo.json` says between what it was tried, and `nh_servo_believable` says no before its first goal, since its supply was gone and while it is hot.
- `nihilo replay` explains a difference by one number, one bad joint or one bridge, not by two defects at once or a damaged part. What the firmware
  does not note it cannot see.
- `nihilo diff` compares sources, not layouts, and of firmware only the number of lines unless told `--measured`.
- `nihilo firmware` names the command that flashes a chip. Only that for the ESP32-C3 has flashed a real one.

## What a source cannot say

- A board with two grounds, mains voltage, an FPGA, a radio of one's own.
- Different devices in one scenario, but in a machine: `nodes` are copies of one, on one serial line.
- That a warning is accepted, and why. It comes with every run and stands in the report.
- A promise that begins with an event: a promise looks at a fixed stretch of its scenario. It counts pulses, not bursts or pauses. Leave room at both
  ends, for `sim` and `fab` can differ by milliseconds.
- Parts whose pads are there and which are not fitted; a part that reaches over a cut-out; an outline with other arcs than round corners.
- An enclosure with a clear pane, feet, clips, hooks, hinges or a seal, or one that is no box. A foot can be a `solid` in an `assembly`.
- How wide the copper of a `module` has to be, but in its brief.
- One cable that ends in more than two connectors.
- For a package: a lowest voltage that follows another pin, such as 0.3 V below VS at the upper output of a gate driver.
- A closed chain of links, a planetary gear or a belt but as a `ratio`.
