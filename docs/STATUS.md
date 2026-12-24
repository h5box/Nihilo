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

- A `gear` is a cycloidal one; there are no planetary gears and no belts. Its strength is that of the
  discs under rollers and pins, at room temperature and for one load, not for thousands of hours. Not
  computed: wear, the pins themselves, their seats, and what
  the errors of a printer add to the backlash, which is that of the `play` alone.
- The efficiency of a `gear` is the mean over a turn at its torque, from the coefficient of friction that the source gives; for the motor that
  drives, not for a load that turns it back. The friction is not fed back into the forces, that of grease and seals is
  the one number `drag`, whatever the speed and the cold; the bearings that carry the output are not counted. The life of the bearings is the basic one of
  ISO 281, without heat, dirt or the weight of the discs. Neither has been held against a measured gear.
- The drive `gear/cycloid-mj5208` is a drawing that fits together. Nobody has built it. How deep the threads in the
  rotor of its motor are, and the holes for threaded inserts, are assumed.
- Nobody has built the links `link/arm-mj5208`. Fit is computed at five angles of the elbow, without cables; how
  far the bearings of a drive give way under a load beside its axis is not computed. A drive weighs about 1.7 kg, so
  three of them make an arm, with small servos for the wrist; six in a row could not lift themselves.
- The volume, mass and inertia of a `solid` are exact. Whether somebody can make it is held against
  the walls, sizes and corners that two makers publish. Not looked at: how thin and long the tool has to be, how the
  block is clamped, threads, tolerances of fits, warping. Nobody quotes a price for it, and what it costs is not in
  the cost of the device. 
- Whether a `solid` holds is computed for loads that rest, in material that springs back, at room temperature. Within 5 %
  of the formulas for beams, shafts, tubes and a plate with a hole. Screws are reckoned as EN 1993-1-8 does, without its safety factors,
  each group as if it held the solid alone and the solid were stiff; whether they are tight enough not to slip or to come loose,
  what a threaded insert holds, and what pushes on a plate from its edge is not computed. Not computed: buckling, fatigue, creep of plastics,
  impact, what screws and bearings press on their holes (a force spreads evenly over a whole side), the solid's own
  weight, and prints that are hollow inside. The loads are those that you write; none comes from a scenario yet.
- Sheet metal: the size of the flat sheet is that of the usual tables for where the neutral layer lies, and the maker corrects it.
  Whether the tool of the press gets between two flanges, how large a sheet the press takes, and that a bend springs back
  or hardens the metal is not looked at. Flanges begin at straight edges of a flat box; there are no hems, louvres or welds.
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
| AP2112K | the 60 ohm that discharge its output need 2.5 V at the input, and take up to 10 ms to notice that it has gone |
| WS2812B | pulses between the limits of the datasheet are decided at 480 ns |
| TS-1187A | the contact bounces for up to 10 ms, as in a comparable switch of another maker |
| SN74LV1T34 | its delay at 5 V holds at every supply |
| STS3215 | how winding and case warm up; the resistance and voltage with which it drives its wire; that it forgets half a packet after 5 ms; that after a question to several each answers at the time it would if all before it were there; that writing a goal switches the torque on, as the maker's examples expect; registers 80, 85 and 86 as they leave the factory |
