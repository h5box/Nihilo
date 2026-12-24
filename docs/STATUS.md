# Status

A green run means that the source keeps its promises in the model. This page says what
the model leaves out and which of its numbers nobody has published. Read it before you
tell anybody that a device is finished, and pass on what concerns yours.

## Nothing has been built yet

No board made by this compiler has been through a factory, and no firmware built by it
has run on a real chip. What stands behind the results are referees on a computer:
ngspice for the circuit, QEMU for the instructions, the manual, the datasheet and the
example programs of the manufacturer for the microcontroller. Order a few pieces
first, whatever the simulation says.

## Outside of this version

The charter in the repository of Nihilo describes where this is going. What is missing on the
way there:

- One microcontroller per device, and one type of it: the CH32V003. No FPGA, no logic of one's
  own, no radio, no mains voltage.
- Two copper layers on a flat board. No tracks within the enclosure.
- Boards of a few dozen parts. The largest one laid out was a chain of lamps with 300 parts and
  room to spare, in two minutes on four cores. That as many do not fit took five to find out.
- No field solver: heat, edges and emissions are estimates with their basis, see below.
- Several devices talk to each other over a serial line and run the same firmware.
- Stock and prices are those of the day that each package states. Nothing asks a supplier.
- `deploy` prepares an order and checks that it is what was verified. No factory is told.
- Nothing comes back from devices in the field. What happened there has to be written down as
  a scenario by whoever looks at the measurements.
- Nihilo has run on Linux with an x86-64 processor only. It does not compile on Windows, and
  nobody has tried macOS or ARM. `test.py`, which tests finished boards, should run wherever
  Python does, but has not been tried elsewhere either.

## A project is a program

The models in a project's own packages are C. Whatever simulates a device compiles them and runs
them on this machine, with the rights of whoever calls `nihilo`. Read a project of somebody else
before you run it, like any other program. `check` runs nothing of it.

## What the source cannot say

- An enclosure is a box of two halves with openings. It has no clear pane over a display or a
  lamp, no text, no feet, no hooks and no place for a magnet. Its holes stay open to water.
  A module such as a display is held by its soldered pins alone, so a push on it bends them.
- A promise looks at a fixed stretch of its story, not at one that begins with an event, and it
  counts pulses, not bursts or pauses. `sim` and `fab` can differ by milliseconds, so leave
  some room at both ends.
- A board is a rectangle, with round corners if wanted, and screw holes for M2, M2.5 or M3. No
  other outline, no slots and cut-outs of one's own, and no parts that have pads but are not
  fitted.
- A warning cannot be accepted with a reason. It comes with every run and is in the report.
- Nothing complains about ceramic capacitors or crystals so close to the edge of the board that
  they can crack where boards are separated. Give them a `place`.

## What the simulation leaves out

**Circuit.** The equations are in `crates/nihilo-native/rt/analog.md`.

- Tracks are ideal while the device runs: no resistance, no inductance, no reflections, no
  coupling from one to the next. Each pin adds 2 pF for its share of the trace.
- A cable has resistance but no inductance. The moment of plugging in shows as several
  amperes for a few microseconds, while the capacitors behind the plug fill; a real cable makes
  the peak lower and longer.
- Every part has the temperature of the room. Its own heat does not change what it does; `P007`
  tells by how much a sensor for the room's temperature will be wrong.
- A regulator has no thermal shutdown and no undershoot beyond its output resistance.
- A fuse never blows and never trips: it is a small resistance. Carrying more than its rating is
  reported like for any other part (`S003`).
- Light does not travel. What a lamp or a display gives off does not reach a light sensor, not
  even one beside it in the same device: the sensor sees what its stimulus says, and a scenario
  has to change that by itself. Heat and sound of the device reach no sensor either.
- Capacitors do not age. How a ceramic one shrinks under voltage comes from typical curves.
- `sim` uses nominal values. Tolerances are varied by `evolve`, which gives every part the
  spread of the production test, and by `redteam`, but there not those of diodes,
  light-emitting diodes and transistors, which are as typical as their package says.

**Messages.** Characters, words of SPI and frames of CAN are one event each, in `exact` as in
`fast`; I2C has all its edges.

- The voltage of the net stays that of the line at rest while a message goes over it. An
  oscilloscope, `volts` and `pulses` do not see the message, and neither does an input that
  belongs to no port. The current that the bits cost is missing too.
- A model that sends messages is not understood by one that reads the edges of its wire, nor the
  other way round. That is a fault in the name of the one that should have heard it. The serial
  port of the CH32V003 and `world/terminal` read and make edges.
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
- `nh_pwm` tells the duty only through resistors. Towards the gate of a transistor there are edges.

**Shafts.** Stiff, without play. What runs into a stop stays there. Dry friction is the same at
rest and in motion.

**Processor.** WCH does not publish how long an instruction takes. The simulator counts one
cycle, one more for an access to memory, two more for a jump, and the wait states of the
flash. A delay made of counted instructions will differ on the real chip, so let a timer
decide wherever time matters. Firmware that rewrites its own flash is not supported.

**CH32V003.** The model refuses, with a message, what it does not have: external crystal, MCO,
SPI, the operational amplifier, one timer triggering the other, timer DMA bursts, writing
flash and option bytes, and the rarer modes of the USART (LIN, IrDA, smart card, synchronous,
mute, flow control). It does not notice a source too weak for the sampling time of
the converter; the HAL's 60 us is enough up to about 2 Mohm. The speed setting of an output
does not change its edges. Address and count of a DMA channel that is written while the channel
is enabled are a fault and stay as they were, as the manual has it (RM 8.3.4). WCH's own example
SoftUART does just that, so here it sends only its first byte; whether the chip takes it is open.

**HAL.** I2C is made in software and runs at 271 to 289 kHz where 400 are asked for, and at 80 to
87 kHz for 100. The times of the bus are kept. Pulses for addressable lamps are timed by timer
and DMA. That interrupts of up to 52 us do not spoil a frame rests on the assumed cost of
instructions: it holds up to 1.9 times that cost, and beyond it `hal_pulses()` returns
`HAL_ELATE`. No lamp has been driven by a real chip.

## Bodies and joints

There is an engine for links and joints and a reader for robot descriptions in MJCF, but no command, no
source and no scenario uses them yet.

- Nothing touches anything: links pass through each other, the table and the floor. A joint only knows its own
  stops.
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

**Bus servo STS3215.** Its motor is the one that others have measured (BAM), its stall torque that
of the datasheet: 2.94 Nm at 12 V. The measured motor alone would give 6 Nm, more than anybody
promises; the difference is taken for losses in the gearbox. At the rated load it then draws some
20 % more than the datasheet says. In a test the unmodified LeRobot 0.7.1 numbers, calibrates and
moves six of them through a pseudo terminal, without a board so far: once
straight to the servos and once through the firmware of `examples/arm-driver`, which watches them. Left out: backlash (up to 0.5
degrees), the integral and the differential part of the position loop, a coarser angle, another
direction, the torque limit while braking. How it closes its loop in the speed mode is not
published and only keeps the speed. What is written into its registers is gone when the supply is,
also what the real one keeps. As a part it belongs to the harness so far: it is in no parts list.

**Arm driver.** Of `examples/arm-driver` there is the part of the firmware that needs no chip: it passes on
what a computer and the servos say to each other and stops the arm in steps when a servo is blocked, hot,
silent or reports a fault, when the supply sags, when USB is pulled in motion and when the emergency stop
opens. It runs on the host against simulated servos. The board itself is still missing. Whether the
program on the computer still lives it cannot tell: an arm whose program has crashed holds its last goal.

## Attacks and production test

`redteam` does to a device what its connectors, supplies, buses, tolerances and stimuli allow.
What it does not do:

- Sparks jump into the contacts of connectors only: not through the air, not into buttons,
  screws or the enclosure, not into ground or contacts that lead nowhere. Whether a pin is
  damaged is judged by the current and the charge its rating for handling (HBM) stands for.
  Latch-up is not modelled, nor what the field of a spark does to a chip nearby.
- Water, dust, falls, vibration, radio, lightning, ageing and parts that fail by themselves are
  no attacks yet.
- One thing at a time, to a device with nominal values. Devices at the edges of their
  tolerance have to work, but nobody strikes them as well.
- Cables have resistance and no inductance. What rings when a live cable is plugged in has to be
  taken out by the package of the supply; `power/usb-c-3v3` does, held against ngspice. With 5.5 V
  and capacitors at the unlucky ends of their tolerance its regulator may still see 6.7 V for a
  moment, 0.2 V more than it stands. What pulses its damping resistor stands is not verified.
- Where no package says how much pieces differ, it takes 20 % for capacitors, 4.75 V to 5.5 V for
  USB and 5 % for other supplies.

No jig has held a board yet. The limits of the test come from simulated boards whose parts
differ by assumed shares and from the errors of a cheap meter; expect to move some after the
first hundred. The coverage counts single faults: a part missing or turned, an open joint, a
bridge between neighbours. It does not count parts of a wrong value, damaged ones, or a poor
joint that still conducts. About a third of the faults it counts are not found within the time
that a board gets, and the report names them: of the `sentinel` even one without its button passes.
Press every button of a finished device once.

What a sensor says is held against what somebody measures beside the jig. How far the two may
be apart, 2 C and 8 % of humidity for the SHT40, is an assumption about cheap instruments and the
air there. A board that has been on for a while warms its own sensor, and the simulation leaves
that out: see on the first boards by how much.

## Board and order

- No file has ever been uploaded to a factory. Programs of others (gerbv, gerbonara, KiCad)
  read them without complaint and draw the same picture.
- The assembler places its own drawing of a part. Whether that lies right at our angle is
  known for the parts that somebody has seen in its preview, and calculated for the others.
  `order.md` lists them, those that nobody has seen first. Look at them before you pay.
- Prices come from published lists and from quotes for bare boards. No quote for an assembled
  board of ours exists.
- Nothing tells the worker what must be kept from a part while others are soldered by hand,
  such as flux and cleaner from a humidity sensor. Its data sheet does.
- No one has printed an enclosure or a jig, or put a board into one. Gaps, and the holes for
  screws and contacts, come from data sheets and geometry. Print the base, the lid, a plunger
  and the bed of the jig once before you print more.
- A board that is turned by half may go into the bed of the jig if its outline and its screw
  holes look the same then. The clamp does not go down on it: do not force it.
- Heat, voltage drop, edges and emissions are steady-state estimates. Only copper is followed
  through the worst second of a scenario (`P003`).
  docs/PHYSICS.md says how far each of them can be trusted; where a model is coarse it
  warns too early. Passing P005 is no proof of passing a test laboratory.
- Heat is judged by the average over a scenario. An alarm that sounds for one second out of
  five, and in the field until somebody comes, is only a warning of `P001` or `P003`: too hot
  if its worst second lasted. Write a scenario in which it sounds from start to end; then it
  is an error. Lost volts (`P002`) count in every second. Seconds are counted from the start
  of the scenario, so a load that is on for less than two may be seen in part only.
- Shunts are judged (`P008`) by the average of their current. One in the phase of a motor has none
  and is passed over.
- What a switching power stage loses at its edges is known as a formula for whoever calls
  `nihilo_physics::losses`; no command prints it. It knows neither the inductance of the
  board nor how a real driver sags. Recovery of the body diode counts only if somebody states
  its charge: no package can yet.
- The compiler does not know the laws for selling a device: safety, radio, waste, batteries.

## Parts that carry load

- A `gear` is a cycloidal one. Its parts are shown to fit and to turn; how much it carries, its
  backlash under load and its friction are not computed yet. There are no planetary gears and no belts.
- The volume, mass and inertia of a `solid` are exact. That somebody can make it, and that it
  holds, is not examined yet.
- What is bought and sits in a solid is not in its mass. Fits are yours: a hole is as wide as you write it.
- One radius or bevel for all edges of a feature. No threads, no bends of sheet metal.
- Mass and inertia count the solid as full. Printed parts are mostly hollow inside.

## Reading boards back

`decompile` is exact about the copper and has to guess about the rest.

- It reads what a factory gets: Gerber, drill files, lists of parts, and an image of the
  firmware. No photographs and no project files of other programs.
- Two copper layers on a rectangular board. More layers are refused; another outline,
  cut-outs and holes for other screws are named, but do not come back.
- Nets follow from copper and holes and can be relied on. Parts and values come from the
  lists. A part that the registry does not know comes back with its pads, its pins and
  questions, and does nothing in the simulation until somebody answers them.
- Files that name their pads (Gerber X2) and come with a placement list are read best. Without
  the names, pads of unknown parts side by side can be given to the wrong one. Without the
  list, a part is found only where its designator is printed beside pads that fit it. A
  warning says where that is so.
- Damage that nothing else in the files contradicts goes unnoticed: a wrong digit in the
  place of a screw hole, for example.
- Firmware comes back as an image, which runs as it is. There is no way back to its source.
- It was tried with boards of this compiler and with the eleven sample boards of KiCad that
  have two layers and parts on them: every net came back. Of fifty other collections of files
  that people have published, 23 came back as projects that compile, and 27 were refused with
  a reason. Nobody has held those projects against the boards they came from.

## Brushless joints

`firmware/foc` is a library for firmware that nobody has run on a chip or with a motor. It closes its loops
in tests around a motor that is calculated, with an average bridge. What that leaves out stands at the
end of the document about the joint in the repository of Nihilo.

## The page for people

- It is in English and Chinese, and so is `test.py`, which leads through the test of finished
  boards. Diagnostics, descriptions of parts and the texts of the source stay in the language in
  which they were written. The sheets for the order and the jig are in English only.
- It has been opened in Chromium only, in windows as small as a phone's too. No one has tried
  Firefox, Safari or a real phone.
- The light of a lamp is estimated from its voltage at that moment. The current out of the supply
  is told as an average and a peak, not over time.

## Numbers nobody has published

They are assumptions, chosen on the careful side where there is one, and marked as such in
the package.

| part | assumed |
|---|---|
| CH32V003 | length of the ADC calibration and offset without it, cycles of a DMA transfer, time in the factory boot loader, echo of its own bytes in half-duplex mode, start-up time of the clocks |
| MLT-8530 | inductance 500 uH |
| OLED module | 300 ohm in series with SDA for its acknowledge; the current of a picture grows with its lit pixels |
| SHT40 | the heater settles with 2 s; reading the serial number takes 1 ms; a supply that changes faster than 20 V/ms is noted when it comes up, not later |
| TMP117 | writing the configuration starts the cycle of conversions anew; the contents of EEPROM1 to EEPROM3 are made up; what a read beyond a register brings is 0xff. Left out: the SMBus alert response, and an EEPROM that keeps its contents without supply |
| CAN transceivers | where the datasheet has only limits, a delay or a current is their middle. Left out: the current of dominant bits of frames, waking up by the bus, slower edges by a resistor at RS |
| RS-485 transceivers | the voltages from which on they work are estimates. Left out: the current of the driver while characters pass |
| SP3232E | its pump gives +-5.5 V at any load and supply once its capacitors are found at power-up, and takes twice the current of the line from VCC. Left out: ripple, capacitors that fail later, the current without a supply of a line that somebody else drives |
| CH343P, CH9102F | a computer without a driver of the maker is what they are played with. Left out: flow control, the inputs CTS, DSR, RI and DCD, the error of their clock (up to 1.6 %), the EEPROM |
| TJA1021 | its delays are estimates of 4 us, where the document has 6 us at most, and the wire goes low without the slope that the part makes. Left out: thermal protection, the limit of the current at LIN, a wake-up from the wire that began before the part slept |
| CH334F | its supplies, its reset, the power of its ports and what it takes, which a scenario sets with `computer` and `devices`. Left out: all data, so a computer in `harness` does not see what is behind it; the LEDs; the memory with its names; charging by a high RESET; a current of devices slower than 480 Mbit/s. Which level of V5 lies between its two ranges is told in `sim`, not in `check` |
| 74LVC, 74AHCT, 74HC, TXS, TXB | one output resistance for each family; an input between its levels keeps what it was. Left out: the current of each change, and that the TXS0108E changes its pull-ups |
| CD4051B, CD4052B, CD74HC4067, 74LVC1G3157 | the resistance goes with the supply and not with the signal. Left out: the charge that a switch injects |
| ADS1115, MCP3008 | no noise, no error of scale or offset. Left out: the SMBus alert response and the high-speed mode of the ADS1115 |
| LM393, LM339, LMV331 | two delays, for a hardly enough and for a large difference; a jump out of rest is seen up to 5 us late. Left out: input currents beyond the leakage, noise, chatter at a slow input |
| MCP6001, MCP6002, TLV9002, TLV9062, OPA333, OPA2333, LM358, LM324, LMV321, LMV358, NE5532, TL072, OP07C | one bandwidth, slew rate and output resistance at every supply, load and temperature, typical ones; one offset for all channels of a part; what they give and take at the output is one number, the lower one. Left out: noise, drift, limited rejection of common mode and supply, that an LM358 or LM324 sinks only some 50 uA below 0.2 V and distorts around zero current, that a capacitor at the output makes many of them oscillate, the diodes between the inputs of NE5532 and OP07C, the phase reversal of a TL072, the offset pins of the OP07C. Inputs outside their range are a fault, looked for every 0.1 ms once the supply rests. NE5532, TL072 and OP07C with one supply: only up to half of their highest voltage |
| INA333, AD620 | made of their three amplifiers and their resistors, typical values. Left out: noise, drift, limited rejection of common mode, a slower output at high gain, the range of REF, the 25 V that the inputs of the AD620 bear between each other; its bandwidth at a gain of 10 is 0.7 MHz instead of 0.8 MHz |
| ADS1256 | a result is the voltage at the end of the conversion, without the filter and without noise. RDATAC works with wires that firmware moves, not through an `spi` port. Left out: the current into the inputs without the buffer, 150 kohm by the gain; the reset by a pattern at SCLK; whether a crystal is there |
| MCP2515 | a frame counts at its end, and arbitration is never lost, since a frame waits until the bus is free. While it only listens it takes every frame into the first buffer, as the document says, whatever RXM says; one with an error leaves nothing. The crystal starts within 2 ms, an estimate; the supply current is the highest that the document names. Left out: SOF at CLKOUT, the filter against short pulses while asleep, the 16 clocks at CLKOUT before sleep |
| MCP2518FD | the runtime carries whole frames, so what happens inside of one is not seen: one that was destroyed counts as a bit error for its sender and as a stuffing error for the others, a receiver counts one for it, ESI is always 0, times are those of the end of a frame, and a sleeping chip wakes up at the end of the frame that wakes it. A frame that waits for the bus can no longer be taken back. The memory never fails, so ECC finds nothing; the oscillator takes the longest time of the datasheet, 3 ms, and the PLL none. Left out, and the model says so: pulses of SOF, identifiers of 12 bits, TXCAN as open drain |
| ADS131M04 | the filter is computed over whole periods, without noise and offset; DRDY goes up between two results that wait only for a moment nobody can see. Left out: global chopping, the phases of the channels, the filter against direct voltage and the search for a current without a clock; the model says so when firmware switches one on |
| ADS1220 | a result is the voltage at the end of the conversion, without the filter and without noise. Reading again after CS was high gives the same result. Through an `spi` port, a result that comes while CS is low is not what the next words bring; it says so. Left out: a negative analog supply, how long references and currents take to start |
| MCP3421 | a result is the voltage at the end of the conversion, without the filter and without noise. Left out: the high speed mode of the bus |
| DAC8552 | the output is there at once instead of after 8 us. Left out: errors other than an offset |
| MCP4725, MCP4728 | the output is there at once instead of after 6 us and has no error |
| W25Q flash, M24C, AT24C and FM24 memories | the output resistance of the W25Q. Left out: two and four wires, what the protection bits protect, wear. The W25Q holds at most 128 KB that are not empty, and says so |
| NE555 | its comparators see a pulse at TRIG only if it lasts 2 us. Left out: the current of each change at the output |
| DS3231 | its oscillator runs at once, and its temperature follows at once. Left out: what the aging register changes, and the spread of the crystal |
| PCF8563 | whether a crystal is there: it runs without one, 0.3 s after power, an estimate. Below 1.8 V, where its bus is not sure, it answers and says so; what its bus takes is not in its current. Left out, and the model says so: the test mode with a clock at CLKOUT |
| RV-3028-C7 | its factory calibration reads as 0, and its crystal is right with that; its start takes 0.2 s, also in the cold, where the manual gives up to 3 s; the correction of the crystal is spread evenly instead of in steps over 64 s. It looks at its two supplies every millisecond, so it changes over up to 1 ms late, and the time it needs to come back, 0.18 ms, is in that. A level between supply and 0.3 V above it is not checked at EVI and INT, only the 5.8 V that no supply allows. Left out: the unused VBACKUP through 10 kohm to ground, which the check of supplies refuses, so that a charger switched on by mistake then feeds ground with 1 mA and more; writing the EEPROM too often; the 64 Hz of a timer whose value is set to 0 while it runs is there, its CLKOUT edge synchronisation is not |
| AM26LV32E | one delay, no hysteresis of the inputs, whose limit of 7 V either way for good reception is not watched; the bias of an open pair is an estimate |
| AW9523B | the outputs have the larger one of their two resistances. Left out: the other three addresses, and how pins and currents spread |
| TM1637 | a digit takes 0.5 ms and an eighth of that each line of keys: estimates, its datasheet gives no times. A segment sinks its typical 30 mA from 0.3 V on. Of several keys the first counts |
| HT16K33A | with 20 pins only. A key that wakes it is noticed within 10 ms, an estimate. Left out: what two keys without diodes do to the display |
| MAX7219 | the current of the segments is that for LEDs of 2 V, and a word that comes through an `spi` port does not go on to a second chip at DOUT, bits made by firmware do. Left out: noise of the scan, 250 us of waking up |
| AP2112K | the 60 ohm that discharge its output need 2.5 V at the input, and take up to 10 ms to notice that it has gone |
| WS2812B | pulses between the limits of the datasheet are decided at 480 ns |
| TS-1187A | the contact bounces for up to 10 ms, as in a comparable switch of another maker |
| SN74LV1T34 | its delay at 5 V holds at every supply |
| STS3215 | how winding and case warm up; the resistance and voltage with which it drives its wire; that it forgets half a packet after 5 ms; that after a question to several each answers at the time it would if all before it were there; that writing a goal switches the torque on, as the maker's examples expect; registers 80, 85 and 86 as they leave the factory |
