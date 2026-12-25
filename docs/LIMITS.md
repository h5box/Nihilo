# Limits

What the simulation leaves out, and what a source cannot say. What was tried and what was not stands in
[STATUS.md](STATUS.md), numbers that somebody had to assume in [ESTIMATES.md](ESTIMATES.md).

## Limits of a chip with another ground

The voltages at a chip whose ground pin is not on the ground of the device, such as the guard of a cell,
are known from the highest and the lowest of both nets over the whole run, not from their difference at each moment.
`sim` reports only what these prove (S003): as both begin at 0 V, 3.7 V below ground and 3.3 V above it
count as 3.7 V, and not as the 7 V that the chip has.

## Parts that break

The runtime can switch a part off, let the program of a controller hang and let a controller stand still
in the middle of a pulse, a bit of I2C or a character of a UART. Of a frame of CAN or USB and of a word of
SPI that are one event in `sim`, no bit stays on the wire: the pins rest, except in SPI the chip select. A part
that is off keeps its elements in the circuit, such as the regulator of a module.

## What the source cannot say

- An enclosure is a box of two halves with openings. It has no clear pane over a display or a
  lamp, no text, no feet, no hooks and no place for a magnet. Its holes stay open to water.
  A module such as a display is held by its soldered pins alone, so a push on it bends them.
- How loud a sounder is outside its case is not computed. A note says when it lies far below its holes (`M012`).
- A promise looks at a fixed stretch of its story, not at one that begins with an event, and it
  counts pulses, not bursts or pauses. `sim` and `fab` can differ by milliseconds, so leave
  some room at both ends.
- A board is a rectangle, a circle or a polygon, with round corners if wanted, and screw holes are
  for M2, M2.5 or M3. Rectangles with round corners, slots and circles can be cut out of it. No arcs
  in an outline but those that round off a corner, and no parts that have pads but are not fitted.
  No part reaches over a cut-out, not even one that is made for it. The enclosure around any board
  is a box, and so is the bed of the jig. Nothing says whether a narrow neck of a board is strong
  enough.
- A warning cannot be accepted with a reason. It comes with every run and is in the report.
- Nothing complains about crystals, or ceramic capacitors smaller than 1206, so close to the edge of
  the board that they can crack where boards are separated. Give them a `place`.

## What the simulation leaves out

**Circuit.** The equations are in `crates/nihilo-native/rt/analog.md`.

- A `battery` neither warms nor ages, and its voltage does not depend on which way it was charged. An
  `opamp` or `sense` has one pole, no noise and no limit to its input voltage; without a supply its
  output is held at vee by its resistance. An `npn` or `pnp` has constant capacitances, no storage
  time and the same currents at every temperature.
- A diode carries backwards the saturation current of its forward curve. What a warm Schottky diode really lets through, a
  hundred times as much at 100 °C as at 25 °C, only `check` knows, from the typical curve and by a rule of thumb (C072).
- Supplies that vary (`net VIN 8V..25V`) are checked at both ends, all of them at the lower one together and at the upper one together:
  a mistake that needs one at its lower end and another at its upper is not seen. No scenario is run at the ends by itself.
- Whether the two pins of a bootstrap or a charge pump are joined, `check` sees up to 1 ohm between them (C015); from there to where the
  pump makes nothing any more it is quiet, and so it is where a package does not ask for the capacitor (`need decoupling A to B`). A
  lowest voltage that follows another pin, such as VS - 0.3 V at the upper output of a half bridge, no package can say.
- Nets are solved to about 10 µV, and finer where a pin says how fine it reads (`resolution`,
  docs/LANGUAGE.md). A converter whose package does not say so shows wrong last digits: `S039` names it if it never measured more
  than 5 mV, and nobody is told above that, where they are less than 1 part in 500.
  What hangs on a supply that moves hears of it when that is off by 1 mV, with `--exact` 0.1 mV; the net of a
  pin with `resolution` when it is off by that, but by no less than 50 µV, and where nothing but resistors, switches and one
  capacitor hangs on that net, the pin gets the supplies as they are when it looks. `S025` tells when that is too coarse for
  the pin, as far as resistors and switches decide. A supply itself is solved to 10 µV whoever reads it; the difference
  between two supplies on both sides of a shunt is right to 0.2 µV in our tests.
- Memory never fails because it is worn. `S036` counts how often firmware writes the same place and warns if a year of that is
  too much; it sees only what goes on evenly within a scenario, and a year is fixed. `S035` warns when firmware takes the
  pins of the debugger within a second of its start: that a probe gets in within this second is an assumption.
- No resistance is below 10 µΩ, and none before the base of a transistor below 0.1 Ω: smaller values
  count as these.
- In the circuit every transistor inside a chip has its resistance of 25 °C, however hot the chip gets: a motor bridge gives a
  little more voltage than a warm one. Its heat is reckoned with the hot one (docs/PHYSICS.md, "Heat that grows"), and the
  motor drivers have the most resistance that their data sheets allow, not the typical one.
- A `bridge` has no switching losses: none from its edges, from the charge of its transistors or
  from the recovery of its diodes. Without `--exact` a bridge with a coil or a motor behind it does
  not switch at all but has the mean voltage and heat of a period; then the coil and the motor
  lack the heat of the ripple, and nothing shows its peaks. A converter and a servo
  drive agree with switches in ngspice within 2 % in current and 5 % in heat; without a load the
  heat of the converter, 36 mW, comes out a tenth too high.
- A step-down converter leaves out pulses when little is asked for. Only `--exact` has the pauses: the average goes on
  evenly, and a scenario that shows no ripple at 0.1 A shows what the model leaves out, not what the board does: there the
  output swings by some ten millivolts. What it draws is that of the pulses there would be. From 12 V to 5 V and from 1 to 300 mA
  that is within 3 % of `--exact` for the LMR16030, 5 % for the K7805 and the TPS563201 and 12 % for the LMR33630. The
  AP63205 draws 22 % less at 1 mA, 18 % at 5 mA and 6 % at 100 mA: with pulses the model empties the coil through
  the diode of the low side, which costs more than the chip itself loses (77 % at 5 mA, 94 % by the mean; its maker says 88 %).
- `fab`, `redteam` and `evolve` judge a circuit with such a bridge by its mean, too, with the tolerances of `--exact`:
  `--fine` does the same. What the mean leaves out is looked at in two stretches of 3000 pulses only, in one scenario of the
  device alone (`S026`); a machine as a whole, the attacks and the variants have no such look.
  What the mean does not know is what a converter takes while it starts into empty capacitors: on the 5 V of
  `examples/arm6/hub` 215 mA, where pulses take 376 mA, with the output 5 % off meanwhile. Nobody sizes a fuse by that: `--exact` does it.
- When a run took longer than five seconds, `sim` says which circuit of the device is most of the work, if that alone is more than
  a processor does in the time that is simulated. The work of firmware and of the models of parts is not in that.
- Power electronics is slower than life. On one core of a shared server, 25 December 2026, without building the device: `examples/arm-driver`
  runs at 0.5 to 0.7 of real time, `examples/joint24`, where every pulse of the bridges counts, and `examples/arm6/hub` at less than a
  tenth. One run and the next differ by up to 30 % there.
- Of a capacitor with a plus between two nets that both move, `S003` counts only what the extremes of both prove of a voltage the
  wrong way round; the most at one moment can have been more. One with an end on ground is judged exactly.
- A program that polls a pin does not see a pulse that comes and goes between two looks, on the real chip as here, and
  nothing says so: a wheel or a button that is read this way can count too little. An interrupt or a timer sees them all.
- A dead short is where `sim` and `sim --exact` differ most. When 0.1 ohm falls across the supply of `examples/arm-driver`
  until its protection lets go, the peak is 78 A without `--exact` and 72 A with it, and the energy that the parts take is told
  up to four times too large. In the other 17 scenarios of that board, and in all of `room-climate`, `sentinel`, `lever` and
  `wifi-lamp`, every promise is kept or broken alike; mean currents and powers above a milliampere and a milliwatt agree
  within 2 %, short peaks within 8 %.
- A converter whose diode is on the board leaves out pulses when little is asked for. Only `--exact` has the pauses: the
  average goes on evenly, without the ripple of 5 V and 12 V that comes from them, and what it draws is that of the
  pulses there would be. For the LMR16030 from 5 to 100 mA at 5 V that is within 11 % of `--exact`.
  The diode itself shows next to no current there, and no heat: its share is counted in the converter. Whether the diode
  bears what it gets says `sim --exact`: `fab` goes by the mean, so play the heaviest load that way before you order.
- A `pmsm` induces sines, has the same inductance in every direction and does not saturate; no
  motor has cogging or losses in its iron; friction and inertia are what the model of the part says of its
  shaft. Motor and shaft hear of each other every 50 us, 20 us in `exact`: what happens faster in a motor whose
  L / R is shorter than that is not right.
- Tracks are ideal while the device runs: no resistance, no inductance, no reflections, no
  coupling from one to the next. Each pin adds 2 pF for its share of the trace.
- A cable has resistance but no inductance. The moment of plugging in shows as several
  amperes for a few microseconds, while the capacitors behind the plug fill; a real cable makes
  the peak lower and longer.
- Every part has the temperature of the room. Its own heat does not change what it does; `P007`
  tells by how much a sensor for the room's temperature will be wrong. What a heater off the board warms, with the
  thermistor in it, is `world/heated-body`. Only the temperatures of the
  board count that a transistor and a coil make more heat as they get warm.
- A regulator has no thermal shutdown and no undershoot beyond its output resistance. One that its enable pin has
  switched off takes exactly nothing, where the real one takes up to a microampere or so.
- What flows from the output of a linear regulator back to its input, when the input falls first, is a diode in its package. Where the
  datasheet names it only the resistance is an estimate, elsewhere the diode is one, too; the package says which. The 78L05 and L78M05
  have none, because theirs begins to conduct at some 7 V, and for the TPS7A4700 the document says nothing.
- A fuse never blows and never trips: it is a small resistance. Carrying more than its rating is
  reported like for any other part (`S003`).
- Of a part with several elements, such as a pair of diodes, `volts` and `amps` are judged at the
  first element of its model only. Its heat is that of all.
- Light does not travel. What a lamp or a display gives off does not reach a light sensor, not
  even one beside it in the same device: the sensor sees what its stimulus says, and a scenario
  has to change that by itself. Heat and sound of the device reach no sensor either.
- `expect DISPLAY "text"` finds the letters of the package's own driver, whole and with every pixel
  where it belongs. A comma and an apostrophe look alike where nothing stands beside them. Letters
  that something else covers, those cut off at the edge and
  letters of another font are not read. The production test asks a person only whether the display
  shows anything at that time, not what stands there.
- Capacitors do not age. How a ceramic one shrinks under voltage comes from typical curves.
- `sim` uses nominal values. Tolerances are varied by `evolve`, which gives every part the
  spread of the production test, and by `redteam`, but there not those of diodes,
  light-emitting diodes and transistors, which are as typical as their package says.

**Messages.** Characters, words of SPI, frames of CAN and frames of sound over I2S are one event each; I2C has all its edges.

- In `fast` the voltage of the net stays that of the line at rest while a message goes over it. An
  oscilloscope, `volts` and `pulses` do not see the message, and the current that its bits cost is
  missing. In `exact`, and wherever a part reads the edges of its wire, serial characters are
  made bit by bit, by the last digital output in front of the reader and without the delay of the
  transceivers before it. Words of SPI become edges of clock and data in the same places, with the times of
  the chosen mode and no others: the first edge half a bit after the start. Frames of I2S become edges of the clock, the word
  select and what the controller plays; what others put on `record` stays unseen. Frames of CAN and the wires
  of an RS-485 pair stay at rest in `exact` too.
- The serial port of the CH32V003 reads edges, and makes them except in front of a transceiver, where
  it says whole characters. A port that takes messages samples what comes as edges, if nh_listen() has said
  at which rate. A transceiver does not pass edges on and says so: those of pins that firmware sets itself, and of a
  CH32V003 with a single wire, an open drain, a stop bit of a half or less than 233 baud. SPI that is made with single edges reaches no model that takes words.
  A part of the device that reads other characters than were sent, because its rate is another one, says so once, and so does a CAN controller that leaves the bus: both are notes, no findings.
- A line is judged by its levels at rest and active and by one time constant. There are no
  reflections, so a missing resistor at the end of an RS-485 line shows only where levels or
  time constants suffer from it.
- The outputs of transceivers for RS-485 and CAN have typical values which are in `rt/talk.c`, not
  those of the part. The rest voltage of a CAN bus counts for its receivers, but does not show
  on its nets.
- That a message arrives a little later than it was sent counts for its edges. What is told to
  the model comes at the end of the last bit, without the delay.
- What connects two ports is looked at again when a pin, a switch or a supply near it changes, and
  after a millisecond at the latest.
- A bipolar transistor needs 2 mV less at its base for each degree of the surroundings, at every current; a real one between
  1.4 mV and 2.2 mV. Its gain is the same at every temperature, while a real one gains about half a percent with each degree.
- `S028` sees two field-effect transistors that lie one above the other between a net that is declared as a supply and
  ground, with no more than 1 Ω on either side. While a driver tells the mean of its bridge nothing is seen, and nothing can be: it
  is only taken when the pause is long enough.
- `S037` sees outputs of digital pins on one net of one board. Two that work against each other through a resistor, over a cable from board to board
  or through a level shifter are not seen, nor is an output against a supply. Overlaps of less than 20 ns and 5 us in all are taken for
  outputs that take turns; both numbers are estimates.
- `S027` tells of a gate that nothing holds; the charge itself never leaks away in the simulation, neither through the
  transistor nor over the board. A diode does not count as a hold, the gate of a transistor inside a chip is not looked at, and
  neither is that of a part whose pins nobody describes: a part without a model and without elements holds what it touches.
- `nh_half_bridge` takes the mean of two transistors over a period: currents within 2 % and their
  heat within 5 % or 3 mW, against the same two switched edge by edge (24 V, 20 kHz, up to 20 A)
  and against ngspice. The diodes have no charge to recover, the driver's inductances and the
  ringing of the middle are missing, and so is the ripple in what feeds the bridge: a capacitor
  there has no heat from it. `volts` of the middle, of the shunt and of the gates show means, and
  so does the highest current of a shunt. Only what a rating needs, the highest current and voltage
  of a transistor, contains the ripple, and comes out up to 1 A too high where switching takes
  time. Where a digital input follows the middle, or a second coil hangs there that is not behind
  an open switch, every edge counts.
- The DRV8323 goes by that mean after three periods that are alike, until a transistor or a shunt
  comes near a limit of the chip, the supply goes or the pulses change their beat. What its
  amplifiers show in the middle of the low side is within 60 mA of the edges (24 V, 3 A). It looks
  at the current every 2 µs, and sees the mean, not the ripple on top.
- Where the voltage that a motor's model induces jumps from step to step behind its coil, the circuit
  does not begin anew: except in `exact`, what follows within 0.5 µs, or until the current of the
  coil has changed by 10 mA, is not resolved.
- While all switches at a coil or a motor are open and its current has run out, it rings with what little capacitance the
  nets at its ends have. Except in `exact`, that ends after a few swings; with the losses that a circuit names it would
  go on for thousands. The mean current of a motor that is let go between pulses is within 2 % of ngspice (12 V, 20 kHz,
  31 mA). A capacitor there, or a digital input that looks at the net, and every swing counts.
- `nh_pwm` tells the duty only through resistors. Towards the gate of a transistor there are edges.

**Shafts.** Stiff, without play. What runs into a stop stays there. Dry friction is the same at
rest and in motion. What the model of a part gives to its shaft leaves it and is not counted as its heat, its own friction is.
Power that leaves a part as light, sound or radio still counts as heat in it.

**Processor.** WCH does not publish how long an instruction takes. The simulator counts one
cycle, one more for an access to memory, two more for a jump, and the wait states of the
flash. Somebody has timed a CH32V003 at 48 MHz (github.com/CaiB/CH32V003-Architecture-Exploration):
instructions of 2 bytes in a row take one cycle each, as here; of 4 bytes 5 take 8 cycles and 9 take
16, where the simulator counts 10 and 18. So both rows are 2 cycles shorter than simulated, probably
by what the chip had fetched ahead. Loads, stores and jumps were not timed. A delay made of counted instructions will differ on the real chip, so let a timer
decide wherever time matters. A package can say what the instructions of a RISC-V core take. It cannot say everything
that a real ESP32-C3 did: a register of its RTC takes 24 cycles where others take 4, and code in RAM that reads
or writes the RAM takes a quarter of a cycle more for each access. These two are left out. Firmware can write
the flash behind itself, as for settings, if the model of the chip and its package provide for it; firmware
that replaces a part of itself, as an update does, is not supported.
Caches of the flash, for instructions and for constants, are computed line by line if the package of the
chip names them. A line that is missing costs the time for all of it, although a core goes on with the
first word it gets (a real ESP32-C3 had the word it read after 64 cycles and the line after 168), and prefetching
counts for nothing: both make the simulated chip slower than the real one. The address of a handler that a Cortex-M reads from its vector table when an interrupt comes costs no
wait states, which makes it faster. On a chip whose package names no cache, neither do constants.

**Cores by Arm.** The decoder, what each instruction does, and the model of the core exist and are
tested by themselves, and so is firmware for made-up chips with them; the package of the STM32G4 uses them. Left out:
code that a program makes at run time in RAM and that stands nowhere in its image, which is told; exceptions that floating point
collects in `FPSCR` (`IXC` and its like stay 0) and all rounding but to the nearest, with subnormals,
which firmware is told of when it asks for another mode; the memory protection unit; trace and
debugging. An exclusive store fails only if an exception came between, and not because the address is
another one than that of the load.

Of the Cortex-M33 the secure state is all there is on a chip with the Security Extension. What leads out of it or asks
for it is left out: `SG`, `BXNS`, `BLXNS`, the `TT` family and the instructions that hide floating-point registers are
illegal instructions, and firmware that switches on the security attribution unit, gives interrupts to the
other state or hides registers from it is told. The RP2354A has such a core. A core without the extension returns
from exceptions with other values; no machine of QEMU has one, so that stands on Arm's manual alone.

Cycles of these cores follow the tables of Arm's manuals and, for the M4, what they say of loads and stores
that overlap; no chip was measured. A division counts the 12 cycles it takes at the most, a jump always 2 for
filling the pipeline, and an access that is not aligned nothing extra. Arm publishes no cycles for the M33: it counts
like the M4 with a division of 11 cycles, an estimate, and leaves out that it takes some pairs of instructions at once. CoreMark, compiled with GCC 13
at -O3 and without wait states, comes to 2.1 per MHz on the M0+ and 2.6 on the M4. Arm published 1.8 to 2.5 for
the first and 3.4 for the second, with its own compiler; how much of the gap is the compiler's is not
known, so take the M4 as up to a quarter slower here than on the table.

**CH32V003.** Written from the manual, the datasheet and the example programs of WCH, its instructions compared with QEMU; never compared
with a chip. In standby (`hal_sleep.h`) it takes the 9 uA of the datasheet, and 100 uA when an input hangs between the levels: S031 names the
pin. That number is an estimate. WCH has none; the notes of the project ch32fun on standby say "Floating input pin will cause 100uA
standby current", not at which voltage nor whether two pins take twice that, so here any number of them takes the same. Whether an input hangs is asked
when the chip falls asleep and when a level changes, not when a net loses its hold without that; awake and in the light sleep of
`hal_idle()` it costs nothing here. The other chips with `hal_sleep.h` do not ask, so an input that hangs there costs nothing and is not named.
The model refuses, with a message, what it does not have: external crystal, MCO,
SPI, the operational amplifier, one timer triggering the other, timer DMA bursts, writing
flash and option bytes, and the rarer modes of the USART (LIN, IrDA, smart card, synchronous,
mute, flow control). It does not notice a source too weak for the sampling time of
the converter; the HAL's 60 us is enough up to about 2 Mohm. The speed setting of an output
does not change its edges. Address and count of a DMA channel that is written while the channel
is enabled are a fault and stay as they were, as the manual has it (RM 8.3.4). WCH's own example
SoftUART does just that, so here it sends only its first byte; whether the chip takes it is open.

**STM32F405.** Written from the manual and the datasheet and never compared with a chip. One finished image
that asks registers, both memories, floating point and nested interrupts says the same here and on the two
boards with this chip that QEMU plays; QEMU knows neither clocks nor pins. ST's own library, HAL 1.8.6, runs on the model
in a test: SPI, I2C as controller and as target, both also by DMA, CAN, converters both ways, timers, the flash and both watchdogs. The model has the supply and its reset,
NRST, BOOT0, the clock tree with its limits and wait states, pins with their interrupts, bit banding, CCM RAM,
the six serial ports, all fourteen timers, both DMA controllers, the three converters with regular and injected
groups, the two to analog, SPI as a controller, the three I2C units as controller and as target, both CAN controllers with their filters, OTG_FS as a device,
both watchdogs, erasing and programming the flash, the Stop mode, and of RTC
the calendar, the wake-up timer and the backup registers. Everything else is refused with a message:
OTG_HS, OTG_FS as a host, Standby, option bytes, the loader of the maker, and noise and triangles of the DAC. Its output wakes up after the typical
6.5 us and then follows at once, without its settling time of 3 us, and the 50 ohm behind its buffer are an estimate. Of I2C the SMBus mode is left out; how long the chip
holds SDA behind the edge of SCL no document says, the model takes some 300 ns. The flash takes the typical times of the datasheet; what
a loss of the supply leaves half erased or half programmed is made up. SPI has two data lines and no CRC, and
its frame arrives with the last edge of the clock. Of CAN it leaves out the time triggered mode with its time stamps
and a lost arbitration (ALST); a node that sleeps is woken by the end of a frame, not by its first bit, and since
nobody tells what was wrong with a frame, the code of the last error is the likeliest one. Where CAN2 begins to count
its filters the manual does not say; the model says at its own first bank. USB has
met no host but our own `world/computer`, which stands for Linux with a serial port. With
TinyUSB, a driver of others (commit 2d09fd9b, its example `cdc_msc` with start-up code of ours), it is found as a serial
port, echoes text and is found again after the plug has been out: tests/tinyusb.rs of nihilo-native, which needs a
checkout named by `NIHILO_TINYUSB` and tries nothing without one. Where the manual is silent
or stricter than that driver, the model follows the driver; soc/usb.c says where. OTG_FS leaves out the host,
isochronous endpoints, the change of roles, waking the computer, the way out of stop mode by EXTI, and the current of
its transceiver; VBUS counts from the level that a digital input takes for high. Its driver needs a crystal and stays
silent without one, and its numbers 1209:0001 are for trials only. Of the serial ports it leaves out LIN, IrDA, smart
cards, the synchronous mode and mute mode; of the timers DMA bursts, clearing an output by ETR, TIMx_OR and the
trigger TRC; of DMA the flow control by a peripheral; of the converters those that work together (MULTI) and with it
their common data register. A transfer of DMA takes five cycles, which is an estimate, and does not slow the core down. A
converter is exact: its errors, noise and the resistance of the source are left out. The manual does not say
whether channel 4 of TIM8 starts converters while the outputs are off; the model says no, and hal_motor.h therefore
takes TIM1 only. Settings (`hal_store.h`) take the last 256 KiB of the flash, because its sectors there are that large. `Stm32f405Core` of `block/stm32f405-core` is the chip with a crystal
and the capacitors that go with it. The firmware leaves the detector of brown-outs as shipped, off: when the supply falls slowly the chip runs for
a while at 168 MHz below the 2.7 V which that needs, and `redteam` warns of it. The frequency of a crystal is a number in the source, `hse: 8MHz`: whether the
chip is strong enough to start it is not computed. A crystal can break as that of a G4, `hse-lasts`, with the same limits
(see there; the clock security system of RM0090 7.2.7): the program starts anew, which lets go of a motor. The current of the chip is interpolated between typical
values with all peripherals off. How strongly it pulls NRST low is an estimate. What a miss of the caches in front of its flash
costs is not counted. Translated code does not notice that CCMDATARAMEN is off.

The firmware of a motor controller that others sell runs on this model as it was released: the file
`ODriveFirmware_v3.6-56V.elf` of ODrive's `fw-v0.5.6`
(<https://github.com/odriverobotics/ODrive/releases>, MIT licence, not in this repository). The board around it is ours,
drawn after the pins and values in ODrive's sources, with a DRV8301, six transistors, two shunts that it measures, an
encoder and a motor. It was no ODrive, and nothing was compared with one. Each phase has 100 kohm to ground of our own: the gate driver may not
start with more than 8.5 V at its SH pins (SLOS719F), and its manual names nothing that pulls them down. The model notes that the
firmware converts PA0 without analog mode, which the reference manual does not forbid. On 24 December 2026:

| What the firmware says | What is true in the circuit |
| --- | --- |
| over USB, in its own protocol: 23.987 V of supply | 24 V, in steps of 15 mV |
| axis 0 is without an error, axis 1 has a failed motor | only axis 0 has a gate driver |
| the motor has 21 uH with 24 V of supply and 20 uH with 12 V | 20 uH |
| it has 64.9 mohm with 24 V and 60.3 mohm with 12 V | 51.9 mohm: winding, transistor and shunt |
| it keeps 1.480 turns/s, told 1.5 | 1.484 and 1.488 turns/s, 0.1 s apart |

That the resistance depends on the supply is what the dead time does, which this firmware does not correct: the difference
amounts to 120 ns without voltage in each period, and it sets a dead time of 119 ns. Extrapolated to no supply 4 mohm
too much remain, and where they come from has not been found out. `crates/nihilo-native/tests/odrive.rs` does all this
again if `NIHILO_ODRIVE` names the file; it checks the SHA-256 and tries nothing without one:

    NIHILO_ODRIVE=ODriveFirmware_v3.6-56V.elf cargo test -p nihilo-native --test odrive -- --include-ignored

**RP2354A.** Written from the datasheet of 19 November 2026 and, for what the ROM leaves behind, from its published source;
never compared with a chip. The model has one of the two Cortex-M33, the RAM, the flash inside with its cache, the
regulator for the core voltage with its coil and capacitors, brown-out, RUN, the ring oscillator, the crystal, both PLLs,
the clocks with their limits and the frequency counter, the ticks, both timers, the watchdog, pins with their latches,
overrides and interrupts, SIO without its interpolators, both UARTs, both units of SPI and of I2C as
controllers, all slices of PWM, the converter, DMA, the twelve state machines of PIO and USB as a device. Everything
else is refused with a message: the second core, USB as a host, HSTX,
the direct mode and the address translation of the flash interface, OTP, the random numbers, SHA-256, the RISC-V cores, the states of low
power, and an image that the ROM would have to copy or that is not for the Arm cores. The ROM itself does not run: the model looks for the
block that it looks for, says so when there is none, and starts the program after 3 ms. That time, the lock time
of the PLLs, the current of a core that sleeps and how the regulator regulates are estimates; its ripple is left
out. Every line that the cache fetches costs a whole command to the flash, 108 cycles of clk_sys as the ROM sets the interface up; lines in a row come
sooner on the chip. Overrides (OUTOVER, OEOVER, INOVER) of a pin that UART or SPI has are refused, but for a receiver that is to hear nothing. A change of a clock's source takes no time. The pads have one resistance for all four
strengths. The converter is exact: its errors, its noise and its input resistance, 100 kohm at least, are left out. A character
reaches a UART half a bit late, when its stop bit is over.
SPI has the frames of Motorola and not those of TI and National, and takes its clock from nobody else. I2C has addresses of
seven bits and all its edges on the wires; being a target, ten bits, the general call and the START byte are refused.
How long SPI raises its select line between two words, and when I2C counts a bus as free, are estimates.
The I2C of hal.h works the pins by software and leaves the units alone: they cannot send an address without data nor free a bus that a
target holds. A program with the SDK of the maker reads a thermometer and the identity of a flash memory through the units.
hal_pulses() for lamps is a program for PIO2, written anew for each call. hal_half.h with one wire is one for PIO1, twice at most, whose
sender lets go of the line by itself; that the state machine tells again and again that it waits for data (TXSTALL) is read off a driver of the maker.
PIO executes to a cycle what the manual says, with the synchronisers of its inputs. An instruction that is reserved, or undefined for
the way its FIFO is joined, is reported and does nothing. The manual leaves open when a restarted divider ticks first (here: at once),
when a forced instruction that stalls is tried again (with the ticks of the divider), whether a stalled
instruction asserts its side-set again (no), and whether a PULL takes a word when the OSR is partly empty and autopull is on (yes). Programs of the maker's assembler, with
the driver of its SDK, write and read a register over SPI, talk to each other at 3 Mbaud and set a lamp.
The second core is missing because `rt/nh_cpu.h` gives a part one core, whose registers begin its state: another one changes the contract
between the models, the runtime and the translated code.
`Rp2354aCore` is the chip with the coil, the crystal and the capacitors of its datasheet. A board of it with a USB socket and a lamp goes through
`fab`: routed on two layers, with 132 attacks survived. Nobody has built one. Its maker wants the layout of figure 26 around the regulator to
be followed strictly; the program only keeps the distances, and what noise another layout makes is not computed. The assembler had no
stock of the coil, for which no other is allowed, on 13 December 2026.
The coprocessor for redundancy has the same salt after each start, where a chip has one by chance. What it stands for is checked with every macro of the
SDK; an assertion that fails is a fault of the scenario, the NMI comes, and the next such instruction stops the core.
DMA has its sixteen channels with chains, rings, pacing timers and the sniffer, whose checksums are compared with published ones. It moves an item in
each cycle and does not slow the core down; that the first one takes four cycles is an estimate, and those that wait for nothing
arrive up to 32 at a time. Its memory protection unit and channels that are not secure are refused.
USB has all endpoints of a device with one buffer or two, STALL, the way to take a buffer back, reset and rest of the bus, and the
resistors at its wires, which are switches in the circuit. Isochronous endpoints, waking a host and the pins as GPIO are refused. That
the pull-up waits for VBUS, that `CONNECTED` means both, and that data that come twice are acknowledged and thrown away stand in no
document; nor does the size of the resistors that pull down, which is that of USB 2.0. The unit writes its memory in no time.
Of the functions that the ROM offers `bootrom_state_reset` works, of `get_sys_info` the package, a number of the chip, which is made up, the core and the way of the last
start, and those for the flash; the others are found and refused when they are called. What a call takes is an estimate. The
flash erases and programs in the typical times of its datasheet, and what loses its supply meanwhile holds nonsense. An
interrupt whose handler stands in the flash, or a DMA channel that reads there, is a fault while it does so; that after an erase the
cache may still hold what was there is not noticed. A program can change 32 KiB of the flash behind its image, not
the image itself. The code that the ROM leaves in its RAM to make the flash fast again does what it is for and cannot be read.
The coprocessors for GPIO and doubles are there. The datasheet says what each instruction of the second one is for, not how
its numbers lie; that follows from the sequences of the maker's SDK. Its two tables of first guesses are not
published and are our own, so the last bits of the SDK's `_fast` functions may differ from the chip, and those of
the exact ones do not. A NaN becomes 0 as an integer, and the version that RXVD tells is 0; no document says either.
`cargo test --test pico` builds programs with that SDK (2.3.1), as it is, when `NIHILO_PICO_SDK` names a checkout: its start,
clocks, timers, interrupts, PWM, converter, watchdog and its library for the flash run, about a million results of double precision are bit for
bit those of the computer that runs the test, and its own two tests of its library for doubles pass. If `NIHILO_TINYUSB` names a checkout of TinyUSB its serial port
over USB says hello, sends back what it hears, sends 4 KB without a break and survives that somebody pulls the cable.

**ESP32-C3.** It has been compared with Espressif's emulator, with the manual, and in instructions, memory, SPI, one serial
port, I2C, USB and the watchdog with a real chip ([TRUTH.md](TRUTH.md)). The
radio is not there for a program on the chip itself. The maker no longer recommends the module, ESP32-C3-MINI-1-N4, for
new designs; its successor N4X has a later revision of the chip, and has not been looked at. The model has the core at 80 MHz or less, interrupts, both UARTs, the system timer,
watchdogs, pins, the PWM, single conversions of ADC1, SPI2 as a controller that exchanges whole bytes,
CAN, I2S as the controller of two channels of 32 bits with GDMA behind it, pulses for lamps from the RMT, erasing and programming the flash, the USB serial port and resets; every other unit and register it
refuses with a message: 160 MHz, the I2C unit, the select lines, commands and wide modes of SPI, every other
format, role and clock of I2S, GDMA for anything but I2S,
JTAG, the greeting of the ROM over USB, every sleep but Light-sleep with the settings of our driver, the timers of the timer groups,
user mode, drive strengths of the outputs, a reset of the core alone; of
the PWM the fading, the pause of a timer and other clocks than the 80 MHz; of the ADC its second
converter, series of conversions, thresholds and attenuations other than 12 dB; of CAN the modes to
listen only and to test itself, two filters, taking a request back, and where in a frame an error or a
lost arbitration was; of the RMT everything but one sender. After an error the wait for a quiet bus is
counted as if the others kept silent. **Of the functions in the ROM** the model does itself, with code of our own, those that a program linked against
`esp32c3.rom.ld` calls instead of the C library's and the compiler's: memory and strings, `ets_printf()`, `uart_tx_one_char()`, `ets_delay_us()`, arithmetic
of 64 bits and with floating point, checksums, `setjmp()`, the reason of the last reset. Their results are those of the true ROM in Espressif's emulator and in a real chip, to the character;
how long they take is what that chip took where it was asked, and an estimate elsewhere. The two examples of `esp32c3-direct-boot-example` run as Espressif's instructions build them. Refused by name are
those that call back into the program or need its tables (`qsort()`, `atoi()`, `strtol()`, `rand()`, a function of the program behind `ets_printf()`), complex numbers, and all that has to do with
the flash, the cache, pins, interrupts, hashes, compression and the radio. What a computer on USB does not fetch in some 5 ms is lost, as there.
Of the flash there are the commands that `hal_store.h` needs, over one
data line; the controller for them is not in the manual, its registers are those of Espressif's ESP-IDF, and
Espressif's emulator takes the same driver. What a loss of the supply leaves half erased or half programmed
is made up, and that the flash loses its supply together with the pin EN is an assumption. That a program
reads old values out of the cache behind what it has written is not noticed. The slow clocks are measured as a real chip does it, but there is no crystal of 32 kHz and nothing in the second timer group. A program finds
the interrupts as the ROM leaves them, but not the stack pointer, and of the other registers only those that the model has. The calibration of the ADC is not in the manual: places in the
eFuses, analog registers and the curve are those of Espressif's ESP-IDF, and model and driver share them,
so a misreading of that source would not show. Its conversions always take the least time that a real chip took. A source too weak for the sampling time is not noticed,
and a pin that nobody holds keeps its voltage where a real chip read 48 to 68 mV after 0 V.
Serial lines that rest at low are refused, and nothing shows that a character is on its way in. How long the ROM takes until it
speaks is an estimate; `main` begins about 7 ms after a reset, and below 10 ms on that chip. An erasure takes the 70 ms that
the datasheet calls typical, and half of that on that chip.
The chip cannot measure its supply, so `hal_supply_mv()` is missing and `hal_adc_read()` takes it for 3.3
V. The USB port has been tried with `world/computer` alone, which is written after the standard but is
ours too; what the chip says about itself is compared with a listing from a real one. The computer knows
no hubs and no suspend, and leaves a device alone after three attempts, until it is plugged in again. That it fetches two packets a
millisecond and loses a device that was reset for half a second was measured with one computer; others may differ. That one
sometimes noticed a watchdog's reset only 1 to 3 s later, and what the chip said meanwhile was lost; `world/computer` always notices at once.
`hal_sleep_deep()` is the mode Light-sleep. It was tried on one real chip, docs/TRUTH.md, with nothing but a computer at it: a charger, a hub and a pin that ends
a sleep under way have only been simulated or not tried at all. The current is the 130 uA of the datasheet and an estimate
of 15 for the flash, and 90 uA for each input that is on, has no pull and leads to no other pin, measured with one chip. An input that is wired but that nobody drives is not
charged for. What the driver writes into the regulators and the PLL is that of ESP-IDF 5.3, whose registers the manual leaves out in part, and other values are
refused. That the PLL is ready after 300 us held on that chip; that the crystal needs the time that the program gives it is an assumption.
`set pc.loader 1` brings the chip into its loader and `set pc.loader 0` out of it: that shows whether it stays there, but no
program can be loaded, since the ROM's answers are left out. A
jump into the data RAM raises an exception here and hangs a real chip. A
board that leads the wires straight to a socket does not pass `fab`: what a spark clamp leaves is still too much for
the chip, and 5 V at a data line feed the board through it. `protection/tpd2s701` holds off both, as in the
device beside the package, at 1.10 USD; whether the signal is still good behind it nobody has computed or measured. A
program has to ask `hal_usb_given_up()` now and then, and call `hal_usb_replug()` if so. The chip does not tell a program that a computer
has configured it: one that opens no port and falls asleep within 1 s of finding the device is taken once for one that has given up. One that gets no answers, begins only once or twice and sends frames for longer than 1 s after that is not noticed; Windows 11 begins four times. That `hal_half_write()` lets go of the wire within 2 us
holds as long as no interrupt comes in between. Espressif publishes no table of instructions, so what they take is what
a real chip of revision 0.4 said; the little that is missing stands in [TRUTH.md](TRUTH.md). The ROM leaves the flash at 20 MHz with one data
line, 14.6 us for every 32 bytes that the cache does not hold, as that chip took. The start-up code sets 80 MHz and two lines,
2.1 us, reads a pattern to see whether that is right, and goes back if not; both have been seen on that chip. Four lines would take 1.25 us and are not used: not every flash is ready for them. The drivers run
in RAM. `hal_store_write()` lost data on that chip because the controller of the flash forgets commands while it
waits for an erasure; the model does so now, and the driver waits. The device starts by direct boot, which
the manual describes, without a loader: no update over the air, no encrypted flash. The brown-out
detector is not set up; below 2.7 V the model is off, the true chip may do anything between 3.0 V and
there. That the housing leaves the antenna 15 mm of air on all sides, as Espressif recommends, is not checked.

**Wireless network.** `radio/esp-at` is the module with the ESP32-C3 and the firmware ESP-AT that Espressif gives away: any
controller with a serial port joins a network with it and has one TCP connection, or one to a broker of MQTT. The model
answers as the published user guide says, whose examples of a client and of MQTT over TCP pass line for line; it has been
compared neither with the firmware itself, which is not in Nihilo, nor with a module. Not in the guide are all the times (start 0.6 s, up to
5 s of search, 0.3 s for the address, 18 s without an answer, 10 s between signs of life), where its answers have empty
lines, and in which order it tells of a lost network and a lost connection: estimates or from memory, and the driver relies
on none of them. The model is a station: no access point of its own, one connection, no UDP, TLS, HTTP or Bluetooth, no
passthrough, no sleep, no flow control; each such command is a fault with its name. So what is sent goes out in the
clear. The current is that of the datasheet, 350 mA for as long as a packet takes at 1 Mbit/s and 84 mA while it listens,
and between two beacons it is taken to run at 21 mA. The network, `world/wlan`, has an access point with two names to
choose from, no distance, no neighbours and no losses, and a server that takes one connection. That its bytes are
printed is all it does: nothing leads from there to a real network. MQTT is version 3.1.1 in real packets: an independent
broker, aMQTT 0.12.2, answered the client's with the same bytes as `MqttBroker` in `world/wlan`, but for a message of quality 0
that it raised to 1, and its decoder reads all packets of both. That was done once by hand and is no test. Quality 2,
messages above 1024 bytes and sessions that outlast a connection are faults; that the client seeks the broker again after
10 s is from the source of Espressif's library, the 100 ms that `AT+MQTTCLEAN` takes an estimate. The driver needs 420 of the
2048 bytes of RAM of a CH32V003 in `examples/room-climate`, stack included, which only publishes; who subscribes adds an
inbox and has to look every 11 ms, for the model of the module does not wait for a full receive buffer of 128 bytes. The module comes from the factory
without the firmware. Nihilo says so where the parts are listed, but neither brings it nor writes it; the production test
finds a module without it only if a scenario expects what the server hears. No device with it has been built, and none has been
measured or approved for its radio.

**HAL.** I2C is made in software. On the CH32V003 it runs at 271 to 289 kHz where 400 are asked for, and at
80 to 87 kHz for 100; on the ESP32-C3 at some 345 kHz for 400. The times of the bus are kept. Pulses for addressable lamps are timed by timer
and DMA. That interrupts of up to 52 us do not spoil a frame rests on the assumed cost of
instructions: it holds up to 1.9 times that cost, and beyond it `hal_pulses()` returns
`HAL_ELATE`. No lamp has been driven by a real chip.

**STM32.** Three chips are there and run firmware, the STM32G431, the STM32G474 and the STM32G031. The two G4
have models of clocks, power scales, flash with wait states, pins,
external interrupts, DMA, all timers but HRTIM1, all converters to digital, CORDIC, FMAC, the
checksum unit, the converters to analog, serial ports, SPI1 to SPI3, I2C, FDCAN, the USB device with its clock recovery and both
watchdogs, written from RM0440; the STM32G031 has the same without the blocks it lacks, written from RM0444.
None of the three has been compared with a chip, nor has anybody built a board of ours with one: order a few first.
Most drivers are tested against the models in another way still: compiled for the computer that tests them,
their accesses to registers reach the model. That shows whether they do what `hal.h` promises, not how long
they take. In `registry/mcu/stm32/test` the real instructions convert, put out pulses, keep time, talk and
drive a bridge, and in `crates/nihilo-native/tests/drivers` they keep settings in flash over a loss of the
supply. Of the flash the program may rewrite the last two pages, which `hal_store.h` uses; an attempt at more
of it stops with a message, and so does one at the program itself. Both caches of the flash of the STM32G4 are
computed: what is missing comes with one read of 64 bits and costs the wait states, as RM0440 5.3.4
tells. The chip gives up 32 bytes in a row at once, which are 8 bytes here. The prefetch is not computed.

The converters to digital of the STM32G4 err as table 62 of DS12589 allows after a calibration: noise always, offset and
error at full scale as far as a scenario or the red team sets them, for neighbouring converters to opposite
sides, since nobody publishes how well two of them agree. Left out are errors of linearity, the
smaller errors of differential inputs and the drift with temperature and supply. `hal_supply_mv()` measures
VREF+, against which `hal_adc_read()` converts too; on a board where that is not the supply, it is not the
supply.

In the Stop modes the chip draws the typical current of its datasheet at 25 °C and 3 V, with RTC half a microampere
more; what a converter, a comparator or a DAC adds that was left on is left out, and so is what an input without a
level draws. EXTI and RTC wake it, serial ports and I2C do not. Of RTC there are the calendar and the wake-up timer;
alarms, timestamps, the correction of its rate, tamper pins and backup registers are refused. LSI has exactly its
typical rate.

The operational amplifiers are there as followers and with their own gain, in front of a converter:
`hal_motor.h` measures currents through them, and `shunts.rs` finds within 2 % and 10 mA what flows in three
windings, from 0.05 to 1.9 A through shunts of 10 mohm. What a converter gets is the voltage of the moment times the gain,
with the offset and the error of the gain that a scenario or the red team sets for the converters. That an
amplifier follows a step only with 13 MHz divided by its gain, 0.2 us at a gain of 16, is not computed, nor is what
it draws from the supply. Amplifiers that drive a pin, get their gain from parts outside, are calibrated by the
program or switched by a timer are refused.

The comparators look at their inputs instead of being called: a slope is met within 10 ns, a jump out of rest is
seen up to 1 us late. Their offset, 9 mV at the most, is left out, their delay and hysteresis are the
typical ones, and what an output does while its comparator is off, with its polarity turned round, is an assumption.

A centre-aligned timer in `fast` tells its pulses as a train if all at the wire take them so. Trains
of a pair with dead time then stand half a dead time earlier than the edges would; `exact` has the edges.
The pins of the converters to analog, PA4 to PA6, always have edges.

The converters to analog have an output resistance of 50 ohm through their buffer, an estimate. They refuse
noise and triangles, sawtooth, sample and hold, calibration by software and double requests for DMA.

A crystal of a G4 can break: `hse-lasts: 40ms` on the part stops it at that time of a simulation. The clock security
system of RM0440 7.2.9 then does what the manual says, without the time that its detector takes, for nobody
publishes it, and with one NMI where the chip repeats it until the flag is cleared. Without that system the simulation
says that nothing watches the crystal and goes on with the oscillator inside, which no chip promises. The drivers switch
it on, so the bridge of a motor goes off and the program starts anew. That `hal_store.h` tells a broken word in its
own pages from one in the program follows the manual and has not run: the models have no ECC.

A register that sets up something which is off does nothing and is no error, as ST's library and ChibiOS expect it:
the sawtooth of the DAC, the pulls and wake-up pins of PWR, and the clocks in RCC_xSMENR, which are looked at when the
core falls asleep. A block whose clock is on and would stop then is refused, whether or not it is at work.

What the models lack they refuse with a message, among it: Standby and Shutdown, MCO, fast
programming of the flash and writing its option bytes (as they leave the factory, PB8 decides whether the G4 starts
its boot loader, and the package asks for a resistor there), two converters that take turns
(interleaved, alternate trigger; at one moment they can),
LPTIM1 with a trigger, an encoder or a clock from a pin, at a pad or in a Stop mode,
retriggerable pulses, dithering, the index of an encoder, MCO or the calendar as input of a
timer, comparators as its ETR or to clear OCxREF, bursts of a
timer's DMA. Random numbers and UCPD are missing
altogether, and on the G474 HRTIM1, SPI4, FMC and QUADSPI too; firmware
that touches them is told so. Of several blocks that are missing altogether it is told the first one that it touches; the
models of the STM32F405, the ESP32-C3, the RP2354A and the CH32V003 tell only the first of all things that they lack. CORDIC counts step by step as the chip does, but with more digits, so
the last bits of its results differ, by some 2^-20; and a core that reads one too early waits up to
15 cycles in the chip, but not here. The STM32G474RB has 128 KiB of flash in two banks that lie
apart; model and linker script know the first one, and its last 4 KiB are for settings, which leaves
60 KiB for a program. The crystal is the parameter `hse`: that there is one of this frequency at PF0 and PF1, with
the right capacitors, is checked (C065, C061); whether the chip is strong enough to start it is not. The one of 32.768 kHz at
PC14 and PC15 is the parameter `lse`, of the G031 too; no driver of ours uses it. A program that puts
something out at the pins of a crystal while it runs is told so. A pin that takes 5 V bears no more than 4 V while the
chip has no supply; nobody checks that. A source too weak for the sampling time of the converter goes unnoticed. A break
takes effect after the time of its filter; what its path through the chip takes beside that is left
out.

On the STM32G031 a jump that is taken waits as long as the flash does, and code in a row does not: that is what
prefetch and cache are for, but a real cache holds only 16 bytes, so loops that jump about take
longer than here, and firmware that switches either off runs here as if it had not. LPTIM1, LPTIM2 and CRC
are missing; the converter's wait mode and oversampling, PA9 and PA10 at the pins of PA11 and
PA12, and SYSCFG_ITLINEx are refused. `hal_motor.h` is not there for it, although its TIM1
could drive a bridge. A new chip starts in its boot loader, also after a reset, until its supply has been off once after the first
programming or somebody clears EMPTY in FLASH_ACR (RM0444 2.5.4). The command of the package does that; other
programmers may not. In a scenario the flash is never empty, and while the factory test still has it so, the chip leaves all its
pins alone, where the real boot loader sets up some for its serial ports. No real chip has been programmed with the command.

SPI of the three has no pulse of NSS between two words: NSSP in SPI_CR2, which STM32CubeMX sets unless told otherwise, stops with a message.
Their serial ports, SPI and CAN send and hear whole characters, words and frames, never edges. So a
serial port has a character when its stop bit is over, half a bit later than the chip; the flags for
an idle line and for the timeout of the receiver come later by a character; the flags for noise and
for a character under way are never set; and lines that rest at low are refused. MOSI is at rest at
the last bit of the word before. On CAN, a frame that has been handed over cannot be called back or
overtaken any more, and which kind of error the chip reports is a guess: that something was wrong
is all the wire tells. I2C has its edges and is a controller only: being a target, addresses of 10
bits, SMBus and its timeouts are refused. An address of its own may be set, as ST's library always does; the
model refuses once another controller calls on the bus. Its filter for spikes always takes 70 ns. Of CAN, time
stamps, the timeout counter, internal loop-back and the restricted mode are refused, and the delay of
the transceiver is missing from what TDCV shows.

A program of others runs on these models too: ST's own library with ST's start-up code, HAL 1.2.7 on the STM32G431 at
160 MHz and HAL 1.4.7 on the STM32G031 at 64 MHz (`tests/stm32_library.rs`, where `tools/st-library.sh` has been run; the
tests on GitHub do without it). It sends and gets the right data over USART with FIFO, DMA and interrupts, one wire at
1 Mbit/s, SPI with 8 and 16 bits and I2C, on the G4 over LPUART with parity and CAN FD with a faster data phase, and both
watchdogs bite. On the G0 it also converts a pin and the reference one after the other by DMA, makes a pulse output, and
erases and programs a page that is still so after a reset.

A finished product of others runs on the STM32G474 as well: the firmware 1.2.1 that mjbots publishes for its motor controller
moteus, unchanged, in `tests/moteus.rs`, where `tools/moteus-firmware.sh` has fetched it. It answers over CAN FD, turns a free
shaft at 5 turns in a second within 0.4, and against a shaft that is held it makes the 0.3 Nm it is told to within the friction of the
motor, 0.0129 Nm and its teeth. Controller, gate driver (DRV8353S), encoder (AS5047P), motor (mj5208) and shunts are those of the
product r4.11; the chip is ours in LQFP-64 with its flash set to 512 KiB for this test. Not those of the product are transistors, CAN
transceiver and capacitors, and 3.3 V come from outside. For this
test the constants of the motor were written into it. In `crates/nihilo/tests/moteus.rs` the maker's own tool, moteus_tool 1.1.3 and unchanged too,
measures them as its user would, over CAN FD with a free shaft: 14 poles; 299.6 rpm/V, and 302.3 with `--cal-motor-power 5`, where
the constants of our motor come to 302.1 and the maker's page says 304; 0.060 and 0.064 ohm for a winding, a transistor and a shunt that come to 0.061; 33.1 and 33.3 uH, which is 17 % above the 28.6 uH that our motor has. By the
formula of its way of measuring it should read about so much too high, but that has not been checked separately. That takes half an hour and is left out unless asked for:
`NIHILO_MOTEUS=PYTHON cargo test --release --locked -p nihilo --test moteus -- --ignored`, with a Python that has
tools/moteus.txt. Not tried is its second encoder port. The simulation names eleven things and goes on as if nothing were; what
a real chip does then we have not measured. Looked up in RM0440 and DS12288: the converters run at 85 MHz where table 66 gives 60 MHz for one and
52 MHz for all of them, a slow channel is sampled for 2.5 clocks where table 67 begins with 6.5, 170 MHz with the regulator not in its boost mode, whose
register is written while its clock is off, and a converter is given its sequence after its start. After the package of
the encoder: its clock of 10.6 MHz where 10 are the most. Not certain: a master among the converters is started before its slave is ready, and the slave once more by itself, of which the manual only
says that the master starts both; a timer is stopped and made centre-aligned by one and the same write, of
which the manual does not say whether it counts as running, and the word of 0 bits at the gate driver, whose origin in the
firmware we have not traced. One more is ours: for a while the firmware runs without the caches of the
flash, where the model counts four wait states instead of eight.

FMAC cuts off what does not fit, product by product: with that it finds every reference value in ST's four
examples for the STM32G431. `stm32_library.rs` runs two of them, and two for the checksum unit, if
`tools/st-library.sh` has fetched them; the others were run once by hand. How long a result of FMAC takes is an estimate, a cycle for each tap and four more; its
flags change at once, not three cycles later. A program that reads a
checksum early waits up to 8 cycles in the chip, but not here.
PB4 and PB6 are pulled down by 5.1 kohm while PA9 or PA10 is high until UCPD1_DBDIS is set; that is reported as
a mistake of the firmware, not computed.

USB sends and hears whole packets. The serial port over it has been tried with `world/computer` alone,
which is written after the standard but is ours too. Once, by hand, a program of others ran on the
STM32G431: TinyUSB (commit 2d09fd9b, its example `cdc_dual_ports` at 170 MHz) was found as a serial port,
echoed text and was found again after the plug had been out. With the core at 16 MHz it lost a request,
because `world/computer` asks the next one some 13 µs after the last; with 1 ms between them it did not.
No test repeats this.
Isochronous and double-buffered endpoints, link power management, charger detection and waking up the
computer are refused. The manual contradicts itself on a request that comes to an endpoint which is not
ready for it: the model takes it, for TinyUSB counts on that. The manual does not say how long the transceiver
takes to start; the driver gives it 1 us. A step of the oscillator's trim is the typical one, 0.11 %.

All three STM32 have `hal.h`, `hal_spi.h`, `hal_half.h`, `hal_encoder.h`, `hal_timer.h`, `hal_store.h` and
`hal_sleep.h`; `hal_motor.h`, `hal_can.h`, `hal_usb.h` and `hal_dac.h` are there for the G4 only.
CAN needs a crystal: the oscillator inside is not exact enough, and `hal_can_init()` says HAL_ERANGE
without one. Of the driver for motors this is measured on the model: pulses with one middle for 1.4
to 100 kHz and dead times up to 5.9 us, two currents sampled at once 0.33 us behind the middle of
the period, duties that take effect all together at the next one, and all six outputs low 1 us after
a trip without help of the core. Settings have been written while the supply failed at 197 moments,
and the next start found the old block or the new one each time. Double words that such a failure
leaves behind read as bits that are neither old nor new; the error that the ECC of a real flash
raises then, for which the driver has a handler, is not modelled.

**Bus servo STS3215.** Motor and friction are those that others have measured (BAM, model M6), its stall torque that
of the datasheet: 2.94 Nm at 12 V. BAM's numbers alone would give 4 Nm out of a stand, more than anybody
promises; the difference is taken for friction that grows with the motor's torque to the power of 1.5, an estimate. At the
rated load the servo for 12 V then draws 0.69 A, where the datasheet says 0.9 A. In a test the unmodified LeRobot 0.7.1 numbers, calibrates and
moves six of them through a pseudo terminal without a board: once
straight to the servos and once through the firmware of `examples/arm-driver`, which watches them. Its shaft `out` turns
what hangs on it, such as the arm `world/so101`, with a supply or without. Settings outlast a loss of supply when
the lock was open while they were written, as the manual says. The capacitor behind its plug and the voltage at which it falls
silent are estimates. Left out: backlash (up to 0.5
degrees), the integral and the differential part of the position loop, a coarser angle, another
direction, the torque limit while braking. How it closes its loop in the speed mode is not
published and only keeps the speed. The price of the 12 V servo is that of one shop in the EU, turned into dollars.

**The arm with six joints after a stop.** The button of `examples/arm6` is meant to switch off the drives of the base, the shoulder and the
elbow by itself, whatever the firmware does. In the simulation it does, and `check` finds no way that
keeps them on while nothing is broken and no two wires touch (J021). The three servos of the wrist may keep power after the button for a time that nobody has computed in the whole arm, because the capacitors on
the boards of the joints go on feeding the hub's 12 V converter (on the hub's own bench it is below 4 V after 0.3 s): count on it that the wrist
and whatever it holds still push.
When something holds a joint and the hub says `stopped: ... is held by something`, only that joint stops pressing. Another one that is held at the
same time presses on: the shoulder with 7.7 Nm, 64 N at 120 mm. A servo of the wrist that is held less than 11 degrees before its goal presses on, too,
and the hub says `there`. Whoever is caught gets free with the button or `off`, and both let the arm fall.

**Arm driver.** `examples/arm-driver` runs whole: its firmware on the ESP32-C3, USB, switch, current monitor, bus
buffer, six servos and the bodies of an SO-101 on their shafts. In tests the unmodified LeRobot moves the
arm through the board's USB port, and the way of every joint agrees within 0.2 degrees with
MuJoCo's bodies on BAM's own servo. Without a supply it falls as there: from upright the upper arm is 20 degrees down after 0.33 s and
lies on its stop after 0.7 s. A real arm has backlash of up to 0.5 degrees beside that, and nobody has laid one beside it. Its scenarios
and tests hold for one and six blocked servos, a cut bus wire, two servos with one number, a data wire that touches 12 V, a supply that sags, is reversed or too high, a short
circuit, a supply that breaks down under the load, a hot servo, the emergency stop, a pulled USB cable and a chip that was reset. Its test
without a board adds servos for less volts, a switch that does not open, wheels and a contact that carries too much.
The emergency stop has one channel, which goes through one transistor. In every plug
the data wire lies beside 12 V: where the two touch, the board bears it in the simulation; whether the servos bear it no document says. Without USB a supply that gives up in a
short circuit takes the board's memory along, which then closes the switch again each time. Nobody has built the board yet.
With 7.6 A in the servos' supply before its switch closes the board says `short circuit` and stays off until somebody clears it; with 6 A
it starts. So two of 472 attacks fail (R004), those that pull all cables for 20 ms while such a load stays on: `fab` of 25 December, program
of commit 27e9abd4a.
`fab` made its factory files with the program of commit 00535bfa2, 25 December 01:27 UTC: 451 attacks were survived, the fuse got 140 °C hot in a
room of 40 °C if six blocked servos last, where 125 °C are allowed, and a spark into the data wire of a servo's socket ran up to 81 mm to its
clamp. The circuit of the stop has changed since, and there are no files of it: the program of the ninth merge did not come to an end with the
tracks of this board. The
plate that holds its housing to the arm fits the published drawing of the base; nobody has printed it. The hand that leads the arm
while LeRobot calibrates it is a spring with limits that were chosen, not measured. What stopped the arm last (registers 19 and 20 of the board) is forgotten without a
supply. Whether the program on the computer still lives it cannot tell: an arm whose program has crashed
holds its last goal.
When a stop is cleared while no program sends, the servos have their supply but no torque, and an arm that falls falls on.
Told to hold at full speed a joint runs on for up to 40 degrees: the ramp inside the servo, as BAM describes it, does not stop sooner.
The numbers for pressing with the gripper (40 % after a second, 20 % from 55 C on) were chosen so that the simulated servo stays below
40 C for two minutes; how much a real grip needs nobody has measured.

Of many parts at once:

- The charge pumps of A4988, DRV8825, DRV8876, DRV8313, DRV8316C, DRV8317H, DRV8301, DRV8302, DRV8323, DRV8353,
  DRV8701E, TMC2208, TMC2209, TMC2240, TMC5160A: when the chip comes on, the model looks for the capacitor between
  the two pins of the pump: without it, or with a wire in its place, the pump lifts nothing, the outputs stay open
  and S002 says why. 3 nF to 3 µF count as a capacitor, an estimate. Left out: that a small one carries less, one
  that fails after the look, and the swing of the pump at the two pins.
- Limits of gate drivers, motor drivers, encoders and motion sensors that count from another pin: the upper one is
  looked at, the lower one is not: HO of IR2104S, FD6288Q, EG2134 and UCC27211A may go 0.3 V below VS, VCP and CPH
  of the DRV8876 0.3 V below VM. The documents give no lower limit for the signals of AS5047P, MT6701, LSM6DS3TR-C
  (it prints one without a sign), CSN of the MT6816 and SDO of the DRV8301, so a voltage below ground is not told
  there. The DRV8302 has no supply for its logic, so its package cannot ask for the pull-ups that nFAULT and nOCTW
  need. CB of the DRV8323RS may stand 7 V above SW: not looked at.
- Enable, UVLO and OVLO pins of AP63205, LM5069, LM5146, LM5164, LM74502, LMR14050, LMR16030, LMR33630, TPS259474,
  TPS26600, TPS54202, TPS54331, TPS54360B, TPS54560B: they switch at the typical voltage in the simulation, and
  `check` and the proof of a stop take it for guaranteed. Real pieces lie up to 15 % beside it with the LMR14050 and
  LMR16030 (1.05 to 1.38 V), 10 % with the LM74502, 8 % with the TPS54202, TPS54331, TPS54360B and TPS54560B, 5 % or
  less with the others: a divider needs that much to spare.
- BOOT and BST of step-down converters, except the LM5146: only their limit against ground is checked. Against SW
  they bear 5.5 to 8 V.
- Every pin with `over-supply`: up to 1 V it has a diode to its supply, 0.65 V and 2 ohm, above 1 V none. The border is
  our choice.
- Inputs with one voltage for both thresholds: they go low 5 mV below where they go high. No datasheet says how far.

## Bodies and joints

**The arm on its servos.** `world/so101` puts the bodies of an SO-101 on the shafts of six servos in a device. The joints
feel each other a millisecond late, which this arm does not notice: as a machine, where its links stand in the source and the joints hear
of each other within half a millisecond, every joint takes the same way within 0.06 degrees over 5 s
(`nihilo-motion`, `tests/arm.rs`). That a servo and its joint count in the same direction is how LeRobot
calibrates an arm; no document of the arm says it. The arm touches nothing: not itself, not the table.

There is an engine for links and joints, and robot descriptions in MJCF and URDF can be read and written,
and the motors of a machine move them, see "Machines" in [STATUS.md](STATUS.md). What the servos and the electronics of an
SO-101 make of a controller that was tuned on ideal joints has been
[compared with MuJoCo](../docs/CONTROLLER.md).

- Reduced joints have been fitted to servos computed in tests, not to a board with its firmware; `nihilo fit` has, see there. They know no
  dead band, no integral part, no cogging and no shutdown by the firmware; their heat is one store. What a joint does beyond
  that shows as the distance that is reported with it.
- The bodies of a machine take a gear that gives way as damped by a twentieth of the critical value, which is an estimate. What is lost
  in a gear is taken as dry friction, so one with less than half its power left locks itself: at rest only its motor moves it, and it
  carries what hangs on it. Links of a machine pass through each other.
- `nihilo motion` writes the friction and the limit of each motor into MJCF and URDF. An arm of 1 kg with an Mj5208 behind 20:1 falls
  in MuJoCo within 0.5 degrees of our own simulation over one second (25 December 2026, by hand). Cogging and friction that follows
  the load are not in the file.
- `nihilo step` moves a device or a machine on for a program outside, and `python/nihilo_gym` makes environments of
  Gymnasium of it. It plays bytes, stimuli, voltages and the joints of a machine, and has no camera; wires
  of cables cannot be cut there. Each environment is a process of its own, and none runs on a graphics card.
- `python/nihilo_gym/limbs.py` puts bodies of MuJoCo on the servos of a device, up to fourteen joints of a tree, with
  contacts. It has been compared with our own engine on an arm that touches nothing, and tried on a biped of our own
  ([examples/walker](../examples/walker/README.md)), which nobody has built. Ten joints with their bus run at a third of real time.
- `nihilo compare` lays what a real device wrote to its terminal beside what the simulated one writes and names what differs by more than
  `tolerances.txt` allows. It has been tried on simulated chips whose tables were bent on purpose and on the records of a real
  ESP32-C3 in `examples/truth`. It reads a file; `board.py` there fetches one from an ESP32-C3 on its USB, and for other chips nothing does.
- `nihilo firmware` writes the image for a board that is there already and the command of the package that flashes it. It does not run
  that command. Of these commands only that of the ESP32-C3 has ever flashed a real chip. The core of the CH32V003 wakes up between two edges of the clock of its
  units, so a number of cycles that its program measures is one more or less from time to time, which a real chip does not do.
- `nihilo diff` calls a promise looser or stricter only where that follows from the two texts alone: a range within the other,
  a time within the other. A mean over another time, a colour and everything else is `different`. A part that changed its name
  counts as one that went and one that came; of firmware it tells how many lines, not what they do, for which there is `--measured`.
  It compares sources, not layouts: where parts and copper finally lie is not looked at.
- `nihilo fit` finds the joints of a robot from a record of commands and angles. It has only been tried on records of simulated
  machines, one of them with its board, its firmware and models of real servos. It believes the masses of the description, and its
  uncertainty is that of the scatter: what the model leaves out comes on top. That arm's servos set their voltage once in a
  millisecond, and their rotors came out 14 to 20 % too light, their torques 2 to 13 % too small. In a test with motors that give out one
  value was 0.7 % off and claimed to be five times better. A joint that carries nothing shows neither what its gear loses nor how
  strong it is. A search takes two to four minutes on four cores.
- The films of a machine show each link as the solids of its `body`, no farther than 0.2 mm from them, and without the screws of its assemblies. A
  link without a `body` is the box or cylinder of its source, or nothing; `view` and `sim --frames` name them. A board on a link is a bare
  plate: neither its parts nor its case are drawn, nor cables.
- Links pass through each other, the table and the floor (`sim` of a machine tells it afterwards, J026), except where pads and blocks were given: balls and corners
  against boxes and the ground, at most 32 contacts at a time. Edges do not meet edges, two round things do not meet, and a
  corner beside a block does not see it. No robot description brings pads along, and none is written out with them.
  The force of a blow depends on the step, and friction begins one step after the first touch.
- A pad takes the way out through the nearest side of a block. One that presses at its very edge can slip off to the other side.
- Which links would touch in a pose can be asked, but only of the simple solids of the description, not of its
  meshes, and neighbours on one joint are left out. How far a joint can turn is looked at every degree or
  millimetre: something thinner can be missed.
- The hardest pose to hold, the reach and the angles for a place are searched from 65 starts. A better one that none
  of them leads to stays unknown. The hardest pose and the reach do not care whether links touch there.
- Trees only. No closed chains, no ball joints, no cables that pull, no soft bodies, no resistance of
  the air. At most 64 links.
- A stop is as good as rigid and does not bounce, so the force of a blow is not the real one.
- Friction of a gear follows the torque of the step before. Friction does not depend on temperature, and is
  the same at rest as in motion.
- The rotor counts as inertia about the axis of its joint; that it also turns with the link which
  carries it, like a gyroscope, is left out, as MuJoCo does.
- Something that tumbles freely loses energy with the step: 0.4 % in half a second at 8 rad/s and
  0.1 ms.
- The numbers of the SO-101 are those of its published description. Nobody here has weighed one.

## When a part breaks

`nihilo faults` breaks every part of a device once in a running simulation and judges by the `safety` block what becomes of
it and whether anybody was told. What it does not do:

- In the list are no shorts between tracks of different parts, which only a layout knows, and of a chip or a module
  only what happens at its pins. That a resistor halves or doubles and that a regulator is off by a tenth
  are assumptions.
- A part breaks at eight moments at most (a controller that stands still at up to four more); `faults.md` lists them. What is dangerous only at another moment is not found.
- A clock of a controller that runs too slow or too fast is in the list, but not played (H010); neither are scenarios with several devices.
- What a broken part overloads breaks next, three parts in a row and 16 runs at most, each beginning at the moment at which the
  first was put in. An overloaded pin breaks alone and not the rest of its chip.
- What is overloaded only on the average of a longer time than the fault is played, but bears it for the moment, is
  neither broken nor named: a resistor at three times its watts behind a shorted capacitor, for instance.
- Of the wires to something outside, such as a button, two that touch or one that breaks are played. Wires of different things in one cable are not, nor a
  wire that touches metal that is not ground, and of more than four wires to one thing only neighbours touch.
- Second faults are looked for only in parts one or two signals away, 16 for each fault of which nobody is told,
  and at two moments that differ in what is switched on. The next start is one after which everything had lost its charge; what a chip has written into its memory before is
  not there. Two faults at the same moment are not assumed.
- Whether somebody is told is judged by what the sound device does in the same scenario: a line of text that
  is new when numbers are left aside, a lamp or a sounder that was silent, a picture where there was only one,
  or an `expect` about what one can perceive that fails. A meaning it does not know.
- The heat of a part that tells no temperature is the mean of the last second times `theta-ja`, with nothing of its neighbours.
- `world/bench-supply` gives any current: a short across it leaves half of its voltage, and what needs the
  supply goes on, while a real one gives up and everything behind it stops.
- A machine cannot say `safety` yet.
- It is no certificate, and knows no failure rates and no common cause.

`redteam mad` on a device (R021) replaces its firmware by one that holds its pins in 6 ways together and 3 ways each. A device that says neither `safety` nor
what a part of its harness must never tell is not tried; with a motor or a part that tells its temperature R025 says so, with any other heater nothing does. Not tried are pairs of pins against the rest, any beat but
1 kHz, firmware that goes mad in the midst of its work, several devices together, and pins that `hal.h` does not know. `limits`
is not judged by it. The temperature of a part without a model of its own is what its worst second would make of it on the hottest day.
