# Status

A green run means that the source keeps its promises in the model. This page says what
the model leaves out and which of its numbers nobody has published. Read it before you
tell anybody that a device is finished, and pass on what concerns yours.

## Nothing has been built yet

No board made by this compiler has been through a factory. Firmware built by it has run on one
real chip, an ESP32-C3 on a board from a shop. [TRUTH.md](TRUTH.md) tells what it said and what is still different; `examples/truth`
in the repository holds the programs that asked it, and `nihilo compare` lays that beside the simulation, line by line. It found a driver that failed there each time and had
passed every test here, so expect the like of the chips that nobody has tried, the CH32V003 among
them. What stands behind all other results are referees on a computer:
ngspice for the circuit, QEMU for the instructions, the manual, the datasheet and the
example programs of the manufacturer for the microcontroller. Order a few pieces
first, whatever the simulation says.

## Outside of this version

The charter in the repository of Nihilo describes where this is going. What is missing on the
way there:

- Seven types of microcontroller, the CH32V003, the ESP32-C3, the STM32G031, the STM32G431, the STM32G474, the STM32F405 and the RP2354A. A device may have
  several, each with firmware of its own, which the simulator runs side by side. Two that both work all the time and never wait take
  turns every few instructions, which costs more than the instructions: two at 48 MHz that ask
  each other through a serial line without a pause ran 1.6 times as fast as real time on one core
  of a server. What happens to the firmware as a whole, such as holding the controllers in reset,
  happens to all of them at once. The steps of the production test of such a device are there and
  have not been played. No FPGA, no logic of one's own, no radio of one's own, only a module that
  brings its firmware along, no mains voltage.
- A flat board. No tracks within the enclosure.
- KiCad finds nothing wrong with the areas as they are in the package. Whoever lets it fill them again
  gets its own filling, and beside the spokes of a pad that can be narrower than its rule allows:
  0.139 mm for 0.2 mm on one of our boards (`connection_width`).
- Four and six layers: no buried vias. Nobody has ordered such a board with our files; KiCad and
  gerbonara read them. The factory publishes its builds for 35 um
  outside only; with 70 um the layers are taken to be as far apart. The prices are estimates,
  see "Cost" in docs/FAB.md.
- Chips with a fine pitch. Boards of 130 to 400 pads around one such chip, places from our own
  placer, four layers, three boards each. With tracks and gaps of 0.15 mm and vias of 0.45 mm all came
  out complete with QFN-32, QFN-56 (0.4 mm) and LQFP-100. With the rules that the hint of F002 names,
  which cost no more, all came out complete with QFN-56, LQFP-64 and LQFP-100, and the rule check
  found nothing on any of the nine. With the usual rules LQFP-100 was complete, and
  so was QFN-56 on three of three; with places that were found for two layers it lacked 2 and 3 connections.
  A device with such a chip gets the finer rules by itself, unless its source has others (I006).
  `crates/nihilo-fab/tests/dense.rs` makes them.
- Seven boards that were picked because the router did not finish them, around an RP2354A on two or four
  layers, an LQFP-48 or an LQFP-64 on four, each with two seeds. 7 of the 14 runs are complete now, and 14
  connections are missing in the others; it was 4 and 26 before nets were helped one by one. Which way is the
  best differs from board to board, so one that lacks a few connections is laid in four ways, which
  takes up to six minutes on such a board. Nothing proves that what is missing could be laid. One of the
  boards is in `dense.rs`, the others are not in the repository.
- Boards of 48 to 410 parts, ten made up ones, two layers or four, with 129 to 1076 pads, were all
  complete, and KiCad found nothing on them. On four
  cores of a Xeon at 2.8 GHz that did nothing else 178 parts took 100 to 232 seconds, 294 took 331 and
  410 took 775. They consist of small chips with a pitch of
  0.65 mm or more, plugs and what goes with them, in several copies: no memory, no chip with hundreds of
  pins, no pairs. Boards by others from PCBench are not in these numbers. That 300 parts do not fit took five
  minutes to find out.
- A motor controller of others, moteus c1 of [mjbots](https://github.com/mjbots/moteus) (Apache License 2.0), was read
  back from its factory files and laid out again: 119 parts on both sides of 38 mm x 38 mm, four layers, sensor,
  holes, power posts and connectors where the maker has them, `part-gap 0.2mm`. With our own places for all
  other parts no connection was missing after 16 minutes, and neither our rules nor KiCad found anything in the
  copper; with the maker's places it takes one attempt. That is one board with the default seed. Single attempts lacked
  0 to 30 connections.
- What nets ask of their copper (`amps`, `volts`, `pair`) is calculated and told in `report.md`,
  and the rule check holds the distances and looks at pairs (F010, F023, F025 to
  F027). The router reads `amps`, lays pairs and keeps the larger distances by
  voltage, and the placer keeps them between pads of two parts; areas only know `clearance`. A part whose pads are too small or too crowded for its current gets the width that there
  is room for; P003 tells how warm that becomes, and only where a run or `amps` lets it know the
  current. Of 12 made up boards with one or three half bridges and shunts for 3 to 10 A, laid out by
  our own placer, all were complete, without a fault, and no copper got more than 30 K warmer than
  the board. Eleven took 2 to 20 seconds, one two minutes, because the same places were routed again
  and then others tried (docs/FAB.md, "High currents"). If nothing helps, the board
  with the fewest warm ways is kept and F029 names the warmest place. Nobody says between which
  parts a stated current flows, so all of it is sent from every large contact to every other,
  which asks for more copper than most boards need. A part with less than 1.5 mm2 of pads on the
  net counts only if its package says what it passes: of one that says nothing neither the router nor
  F029 knows that the current ends there. Where only the runs know the currents, no more
  goes that way than each part gives or takes. Of boards with two bridges and a load of 15 A
  between them on 60 x 50 mm, transistors of 5 x 6 mm, neither currents nor widths in the source,
  14 of 16 kept within 30 K, on two layers and on four, with 35 um and with 70 um; the other two got
  31 and 38 K warmer, because each way is looked at alone and both bridges warm the board. On six
  of them an area came 0.13 to 0.17 mm close to another (F010). `crates/nihilo-fab/tests/shown.rs` makes them.
  `crates/nihilo-fab/tests/power.rs` makes such boards. KiCad's
  project has the distances by voltage as rules, but not the pairs, whose names KiCad wants to end
  in P and N. Pads of one part are
  taken to be as far apart as their voltage needs.
- Pairs are laid on their own layer, and through the board where there is a second layer next to
  ground: with two layers and with six, not with four, where the solder side has supplies above it.
  Their pads have to stand at a multiple of 45 degrees. The arrangement turns
  the parts at both ends towards each other, puts a protector with contacts on two sides between them and
  keeps others out of the straight way. Of 24 boards with a USB plug, a protector and a chip, of which
  16 left the turn or the place to the placer, all pairs came out as asked. Three pairs side by side
  between two rows of contacts 0.5 mm apart, as of a camera, did so on three of three boards. The two of a
  pair are made equally long, pairs among each other are not. In a gap for equal length, at a via
  and in front of pads the impedance is another one; how much is not calculated.
- `examples/brain` carries a computer that runs Linux. What stands in for that writes registers on the
  wires; Linux itself, its drivers, and what the module does with its high frequencies are not simulated.
- That a pad may be 0.2 mm narrow if it has the copper of 0.25 x 0.25 mm follows from two numbers that
  the factory publishes, pins 0.35 mm apart and 0.15 mm between pads. It does not say so itself: ask
  before you order such a board in quantity.
- Impedance of pairs is calculated from the field in their cross section, within 1 % of published
  solutions; the solder mask in it is an estimate, no factory's test strip was measured, and such
  boards are not ordered with impedance control. No other field is solved: heat, edges and
  emissions are estimates with their basis, see below.
- Parts that devices like these often ask for and `registry/` does not have: sensors that measure a distance with light
  (ST gives a driver for them and no list of registers), readers for NFC, codecs and arrays of microphones (what the ES8311
  tells is not enough for a model), motors that vibrate and their drivers, displays of electronic paper, cellular modules, and radios
  as bare chips, where only modules for WLAN, LoRa and satellites are there. `nihilo parts` finds what there is; a part of
  one's own goes into the project, see "Packages" in docs/LANGUAGE.md.
- Several devices talk to each other over a serial line and run the same firmware.
- Stock and prices are those of the day that each package states. Nothing asks a supplier.
- No package for the converters TPS61088 and MP2315: their datasheets could not be had.
- `deploy` prepares an order and checks that it is what was verified. No factory is told.
- Nothing comes back from devices in the field. What happened there has to be written down as
  a scenario by whoever looks at the measurements.
- Nearly all tests run on Linux with an x86-64 processor only. The program for Windows has been used on a computer with
  Windows 11 and the clang 18.1.8 of LLVM: `init`, `check`, `sim`, `fab`, `evolve`, `view`, `motion`, `sim --live`, and firmware that it
  compiled runs on a real ESP32-C3. The programs for macOS and for Linux on ARM have run on the machines of GitHub only.
  `platforms.yml` builds all four, lets each work through the examples and compares every file. The same source and the
  same version of clang are to give the same bytes; another version of clang makes another firmware. Two things
  in models are those of the system still: `sin()`, `exp()` and the like of C, whose last digit may be another one, and the order in
  which `qsort()` leaves equals. Windows on ARM runs the program for x86-64. `test.py`, which tests finished boards, should run wherever
  Python does, but has not been tried elsewhere either.

## A project is a program

The models in a project's own packages are C. Whatever simulates a device compiles them and runs
them on this machine, with the rights of whoever calls `nihilo`. Read a project of somebody else
before you run it, like any other program. `check` runs nothing of it.

`nihilo sim --who NET` counts a part with a model by the current into its supply pin and any other by that of its first
element. What signals carry in and out of a pin, further branches inside a part and what capacitors take is not told
apart: it stands as one number below the list where the source is known, and does not appear where it is not. A current
that changes its direction counts by its magnitude.

## A device among programs

`nihilo sim --live` keeps pace with the clock as well as this computer allows, and says when it
does not. What it is more than 0.1 s behind it does not catch up. What others type arrives at the
device at a moment that depends on them and on this computer, so no two live runs are the same,
and nothing is expected of one. Every part of the harness that a person can type into and that
shows text is a pseudo terminal, `build/live/NAME`; it runs at the rate that the source gives it,
and a program that sets another is told of, but not obeyed. A pseudo terminal has no lines like
DTR and RTS. On Windows, which has no pseudo terminals, `build/live/NAME` is a file with an address such as
`socket://127.0.0.1:49152`, which pyserial opens like a port and any other program as TCP. Whatever runs
on this computer can connect to it, one program at a time, and nobody can set a rate. A machine runs live with all its units; the terminal `term` of the unit `hub` is
`build/live/hub/term`. Six units with motors are slower than the clock, and then it says so. One
scenario, and one machine or device, at a time.

`build/live/control` takes the actions of a scenario, one in a line, and answers `ok`, or `error:` and why not; `help`,
`time`, `list`, `watch PART` and `quit` are its own words. An action happens within 2 ms of the clock after the line has come. Of a machine it
takes what happens to its units, `ambient`, `stop` and `cut`; what blocks, pushes or loads a joint has to stand in the scenario,
and `cut` is refused beside a scenario that cuts cables itself. A device whose terminal is called `control` has this one at
`build/live/nihilo-control`.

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

## Machines

Machines are read, checked, simulated and packed. `nihilo sim` runs the devices of a machine with their
firmware, the cables between them and the bodies that their motors move. `evolve` works on one of its
devices. `nihilo view` shows links as boxes and cylinders and units as bare
boards: no cables, parts or enclosures. `expect temperature` in a machine is judged for parts on boards as
if the scenario went on like this for good, whatever its window says: heat that comes and goes counts by its average, and
a part off the boards by what its model tells within the scenario, so a winding that takes minutes to get hot passes.

`nihilo motion` writes the bodies for other programs; what a motor can do without getting too hot is
not in them. `nihilo fab` packs what the devices need and what joins them. Links that say what solids they are
(`body`) are in the package with their files and the order in which they go together; the others are bodies with a mass. Links, bearings, screws,
cables and the plugs at their ends have no price in it. It plays the scenarios of the
machine before it packs and presses each stop under firmware gone mad (J025), but makes all other attacks on each
device alone: `order.md` says so to whoever orders.

`redteam` plays each scenario of a machine again with every cable and every wire cut for good, every cable loose for 10 ms, every
joint that moves held for good and every stop pressed, each at the moment at which a joint is fastest, one thing at a time. Limits
of joints, ratings of parts and what the stops promise decide. Shorts between wires, a joint that somebody throws, values at the ends of their
tolerance and other moments are not tried; what connectors and supplies of a device have to bear is tried on the device alone.
Firmware gone mad (J025) reaches the pins that `hal.h` has. It leaves alone reset and debugger pins and on some chips one that
chooses how the chip starts (PB8 of the STM32G4, PB2 of the STM32F405, IO9 of the ESP32-C3), and names those that are wired only in
the data of J025. Pins are open, high, low, pulled up or toggle at 25 kHz: no analog output, no other frequency and no bus. A chip
without a model does nothing, parts have the values of their models, except for the threshold of a transistor whose gate
rests in between, no part breaks from what the pins do to it, and all boards have one ground. Of 74 machines made to
fool the search of J021 58 are alive after the stop by what a datasheet allows, and this finds 55. Every stop is tried
with the supplies a tenth higher and a tenth lower as well, and with gates that keep their charge.

It looks only at the nets of `cuts`, not at other supplies or at what falls, and it presses a button that stays
pressed: what comes back once it is let go of is said, but is no fault.

That firmware gone mad found nothing is no proof. Six kinds of machines are known in which something gets past the stop and it says nothing:

| what gets past the stop | why it is not seen | who says so instead |
|---|---|---|
| a beat that comes from the world outside, through a capacitor | the pins move, the sources of the world stand still | nobody: the search in the circuit counts them as standing still, too, and says J021 |
| a chip that has less supply than its datasheet asks for | its model works on | J020 or J024 |
| a chip whose package has no model | in the simulator it does nothing | J020 |
| a multiplexer fed through its inputs | the package does not say which supply the protection of a pin leads to | J020 |
| boards whose grounds no wire joins | all boards have one ground in the simulator | J020, and J002 for the missing wire |
| a ground wire so thin that a load lifts the ground of the button | the same | nobody: the search in the circuit knows no resistance of wires either, and at most J005 says that the cable is not judged |

A machine that stands still after a cut cable counts as well behaved, even if it needs a person to go on. The runs are those of
plain `sim`: an overload of less than about 5 % may be missed.

`machine.step` shows a machine with its joints at 0, without screws, boards, cables and what is pushed in between two links to hold their
joint. Nobody works out how a board is fixed to its link, whether it can still get in there, where the cables run, how a bearing is
preloaded or how tight a screw has to be. How stiff a print is says only a `load` of its own solid: the bend of all links, bearings and
joints together is not added up. `mechanics/machine.md` repeats this list for whoever builds it.

Two and six boards with an STM32G431 each, firmware of their own and one pair of RS-485 have been tried, with a motor and a
joint behind each but the first, and two on CAN, whose counters of errors follow ISO 11898-1 when a wire is cut or
shorted. Two CH32V003 have talked over a pair of RS-485 on one board, with the same
characters at the same times in `fast` and in `exact`.

What the source of a machine says is believed: that a motor can give the `torque` of its joint, that a cable is long enough for its way, that a
unit lies where its link has room for it, that nothing touches. `sim` shows what the motor really gave; look at `nihilo view` for the rest.

In that simulation all units are one circuit, whose supplies meet only through the inductance of the cables, and their grounds one point. What the ground wires of a cable lose is taken
from its supply wires, so a unit sees the right voltage. How far that puts one ground above the other is computed after the run, and a
signal that does not bear it is reported (S019), but no transfer fails by it. That sum is
right for one supply per cable, or for wires in parallel that share the current evenly. When some of several ground wires are cut, the
others do not get more resistance. Copper is at 20 °C, contacts have no resistance of their own, and the inductance is that of two
wires in 0.4 mm of plastic side by side. The `supply-current` of a device is not checked in a machine.
The price of a machine takes boards laid out for the currents that the source states (`amps`), the
package of a device those for what its runs have shown as well, so the two can differ.

Bodies take steps of half a millisecond, shorter ones only where a scenario begins or ends to act. What a
joint does within a step is not recorded. The shaft of a motor turns with the circuit in between, but what
hangs on it pulls evenly for that time. Bodies pass through each other; whether they should have hit is looked at afterwards (J026). The angles before 0 s are those of `pose`, whatever
the parts on a shaft say about where they are.

J021 is the end of a search in a drawing, neither a proof nor a certificate: docs/DIAGNOSTICS.md, J021, lists what is never looked at, and
J024 where nobody can tell. How
long a net takes to fall is seen only where a scenario presses the button (J023), with the parts as they are drawn and no fault.
J020 shows one way to the net, the first that it finds, and that need not be the one that somebody has just opened. `block/stop-two-channels`
with one channel only is refused, though it is right: no package says that the LM74502 holds its gate at the source while EN is low.
The search counts every single failure of a part, a wire and an insulation: with three motor boards that takes up to five minutes on
four cores. The answer is kept until something changes that it reads.
What `check` does not see: how long a stop takes, and what motors feed back meanwhile; whether the
frames that `bus` lists are those the firmware sends, and whether the line is short enough for its rate; how warm a wire gets; tracks and contacts on the way of
a supply, and parts in its ground. `check` turns each joint alone through its range (J028) and `sim` tells which links hit each other, or a table that
is a link, on the way of a scenario. Neither looks at cables, boards and cases on the links, what the arm carries and how far anything bends, `check` not at more
than two joints away from rest, and `sim` not at two links on one joint. The mass of a unit is that of a
point. Closed chains and a base that moves cannot be said.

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
- A dead short is where `sim` and `sim --exact` differ most. When 0.1 ohm falls across the supply of `examples/arm-driver`
  until its protection lets go, the peak is 78 A without `--exact` and 72 A with it, and the energy that the parts take is told
  up to four times too large. In the other 17 scenarios of that board, and in all of `room-climate`, `sentinel`, `lever` and
  `wifi-lamp`, every promise is kept or broken alike; mean currents and powers above a milliampere and a milliwatt agree
  within 2 %, short peaks within 8 %.
- A converter whose diode is on the board leaves out pulses when little is asked for. Only `--exact` has the pauses: the
  average goes on evenly, without the ripple of 5 V and 12 V that comes from them, and what it draws is that of the
  pulses there would be. For the LMR16030 from 5 to 100 mA at 5 V that is within 11 % of `--exact`.
  The diode itself shows next to no current there, and no heat: its share is counted in the converter. Whether the diode
  bears what it gets says `sim --exact`, and `fab`, which always simulates that way.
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
reads old values out of the cache behind what it has written is not noticed. The calibration of the ADC is not in the manual: places in the
eFuses, analog registers and the curve are those of Espressif's ESP-IDF, and model and driver share them,
so a misreading of that source would not show. A source too weak for the sampling time is not noticed,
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
that touches them is told so. CORDIC counts step by step as the chip does, but with more digits, so
the last bits of its results differ, by some 2^-20; and a core that reads one too early waits up to
15 cycles in the chip, but not here. The STM32G474RB has 128 KiB of flash in two banks that lie
apart; model and linker script know the first one, and its last 4 KiB are for settings, which leaves
60 KiB for a program. The crystal is the parameter `hse`: that there is one of this frequency at PF0 and PF1, with
the right capacitors, is checked (C065, C061); whether the chip is strong enough to start it is not. A program that puts
something out there while the crystal runs is told so. A source too weak for the sampling time of the converter goes unnoticed. A break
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
stamps, the timeout counter, internal loop-back, the pause after a frame (TXP) and the restricted mode are refused, and the delay of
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
firmware we have not traced. The last one is ours: the pause of FDCAN after a frame (TXP) is not modelled.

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
short circuit takes the board's memory along, which then closes the switch again each time. `fab` makes
its factory files: 451 attacks are survived, and nobody has built the board yet. Its fuse gets 140 °C hot in a room of 40 °C if six blocked
servos last, 125 °C are allowed; a spark into the data wire of a servo's socket runs up to 81 mm to its clamp. The
plate that holds its housing to the arm fits the published drawing of the base; nobody has printed it. The hand that leads the arm
while LeRobot calibrates it is a spring with limits that were chosen, not measured. What stopped the arm last (registers 19 and 20 of the board) is forgotten without a
supply. Whether the program on the computer still lives it cannot tell: an arm whose program has crashed
holds its last goal.
When a stop is cleared while no program sends, the servos have their supply but no torque, and an arm that falls falls on.
Told to hold at full speed a joint runs on for up to 40 degrees: the ramp inside the servo, as BAM describes it, does not stop sooner.
The numbers for pressing with the gripper (40 % after a second, 20 % from 55 C on) were chosen so that the simulated servo stays below
40 C for two minutes; how much a real grip needs nobody has measured.

## Bodies and joints

**The arm on its servos.** `world/so101` puts the bodies of an SO-101 on the shafts of six servos in a device. The joints
feel each other a millisecond late, which this arm does not notice: as a machine, where its links stand in the source and the joints hear
of each other within half a millisecond, every joint takes the same way within 0.06 degrees over 5 s
(`nihilo-motion`, `tests/arm.rs`). That a servo and its joint count in the same direction is how LeRobot
calibrates an arm; no document of the arm says it. The arm touches nothing: not itself, not the table.

There is an engine for links and joints, and robot descriptions in MJCF and URDF can be read and written,
and the motors of a machine move them, see "Machines". What the servos and the electronics of an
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
- `nihilo sim` writes a film of the poses and torques of a machine, a page of its own. `nihilo view` does not show it.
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

## Records of real devices

`nihilo replay` has been tried on records that simulated devices with a hidden defect have written, and on two of a real
ESP32-C3 with nothing around it (docs/TRUTH.md). Of one, from its flash, nothing differs; in the other chip and simulation differ in how
long two loops take, by 7 % and 4 %, and in nothing else that the box notes. No record of a real device with sensors
or a motor has been played yet.

- It explains a difference by one number of the design, one bad solder joint or one connection too many. Two defects at once,
  a crack in copper that several parts share, a supply that dips for a moment, and a chip, diode or transistor that is
  damaged inside, or one of another type, are not among the candidates.
- Five defects of a small device were thought up by somebody who had not seen the tool, and hidden. At the first try it named none of
  them outright: of one it said rightly that tolerances explain it as well, two it explained wrongly, one not at all, and
  one it took for no difference. With what that taught it (joints, bridges, and quantities that are never noted) it names the
  bridge and finds the dead bus; a crack in a shared ground it still explains wrongly, but says that something is left.
- Five more were hidden in `examples/joint24`, 0.29 s of a motor held fast, and played once, on 25 December 2026, before anybody looked.
  Right with the size: a supply cable of 0.3 ohm (it says 0.32) and 1 mohm of bad solder below a shunt (it says 0.86 mohm more in that shunt,
  and that something is left). Left open, and said so: 100 kohm of leakage between a winding and the wire of the thermistor. Wrong, but
  said to leave differences: flux residue that changes the gain of the current amplifiers, taken for a supply of 28.8 V. Wrong without a
  word: a transistor from another reel with ten times the resistance, for which it names six bad joints around the same transistor of another
  phase; each of them gives the same record, for that does not say which phase had too much current. Each took 23 to 107 minutes with
  four cores, shared with other work. The program was that of 24 December, before a repair of what the DRV8323 does when its ENABLE falls.
- A record has only what the firmware notes. A defect that moves none of it is not found, and
  `nihilo replay` says that the device does the same.
- Two programs with the same channels in their boxes are taken for the same.
- Only one box at a time: of a machine with several boards each has to be replayed alone, in a project of its own.
- A record without its beginning is played to a device that has just started.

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

## Attacks and production test

`redteam` does to a device what its connectors, supplies, buses, tolerances and stimuli allow.
What it does not do:

- Sparks jump into the contacts of connectors only: not through the air, not into buttons,
  screws or the enclosure, not into ground or contacts that lead nowhere. Whether a pin is
  damaged is judged by the current and the charge its rating for handling (HBM) stands for.
  Latch-up is not modelled, nor what the field of a spark does to a chip nearby.
- Water, dust, falls, vibration, radio, lightning, ageing and parts that fail by themselves are
  no attacks yet.
- `clock wrap` and `sim --wrap` compile the firmware again with another `HAL_BEGINS_MS`: one number differs from what is flashed. The clock begins anew
  once, in the middle of the scenario by which the attacks are judged. What a program keeps for days, runs out of or adds up is not looked for, nor does
  a clock of its own begin anew, nor one in a finished image. `sim --wrap` is for single devices, not for machines.
- One thing at a time, or two of these four after each other and at once: heat, a supply away and back,
  one with a USB plug away and back, a button (the one a scenario presses, else the first). The second
  comes half a second after the first. That a motor turns faster afterwards than it ever did is not
  noticed yet. The device has nominal values. Devices at the edges of their
  tolerance have to work, but nobody strikes them as well.
- Cables have an inductance only while they are plugged in under voltage: 1 uH, as of one to two
  metres, an estimate. With 1 uH and 10 uF the crest comes out 5 % lower than in ngspice, 12.0 V instead
  of 12.7 V at 5 V. A computer or charger with USB-C that is connected in `sim` switches on without it, and
  what rings then has to be taken out by the package of the supply; `power/usb-c-3v3` does, held against ngspice. With 5.5 V
  and capacitors at the unlucky ends of their tolerance its regulator may still see 6.7 V for a
  moment, 0.2 V more than it stands. What pulses its damping resistor stands is not verified.
- While something holds or turns the shaft of a motor or servo, the device need not keep its promises, as with a sensor
  that is told something else. It must take no harm, and work when that is over.
- Cells are put in the wrong way round all together, never one of several.
- The minus of a cell that is not ground meets ground and is exchanged with the plus, but no wire with
  a voltage touches it.
- What a datasheet says of the output of a regulator is taken to hold for every input and load. So the
  weakest and the strongest piece are nearer to the nominal one, by what line and load take from it here.
- Where no package says how much pieces differ, it takes 20 % for capacitors, 4.75 V to 5.5 V for
  USB and 5 % for other supplies.

No jig has held a board yet. The limits of the test come from simulated boards whose parts
differ by assumed shares and from the errors of a cheap meter; expect to move some after the
first hundred. The coverage counts single faults: a part missing or turned, an open joint, a
bridge between neighbours. It does not count parts of a wrong value, damaged ones, or a poor
joint that still conducts. What is not found the report names, and what no instrument could show it counts
apart: a small capacitor beside a large one, a diode against surges, solder between pins with the same voltage. These need
eyes or a camera. JLCPCB's help page "What Inspection Capabilities Does JLCPCB's SMT Assembly Service Provide?" (of
9 September 2026) says that its optical inspection looks for parts that are missing, wrong or turned round, for too little solder and for
solder between joints, and that joints below a part need X-rays. It does not say whether every order is looked at that way, nor how many
mistakes get through. Ask before you rely on it.

The diodes of the chips are measured against one model for all of them, 0.65 V at the knee and 2 ohm, with 0.2 V to
spare: estimates. The first good boards tell whether a chip of yours lies outside; then the step fails at every
board. Whether a chip has a diode from ground at each pin is taken for granted, too. Plugs are tried as if each contact
had a wire of its own and touched. A spot of bare copper is 1 mm wide, as our test points are, and has the free room of
a jig in mind, not that of a machine with flying probes.

The serial port that a board has over USB has been tried with simulated boards and computers only. The
script looks 15 s for it, and good boards have to pass with one that opens 0.2 s to 3 s after the power
comes on: estimates, no computer has been timed. A device with a terminal and such a port is tested
through the terminal alone.

At a device that talks over RS-485 the jig asks what `PairNode` asks in the scenarios, over an adapter of
its own. A single open wire may stay unseen: a receiver nearby understands some boards by the other wire
alone, and the volts of the wires are not compared because nobody knows the resistors in the adapter. So plug
a finished device into its real cable once. With a `WireNode`, on one wire that all share, the jig does
not talk.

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
- The placer keeps loops of power stages small if their switches are transistors or diodes with a
  model. The switches inside a converter chip it does not see: say with `place .. near` where its
  capacitor belongs. What has to stay away from noise and heat it guesses from the kinds of pins,
  and it does not know how many watts a part turns into heat. Hot parts are not kept apart from
  each other.
- Around the antenna of a module only what its package says stays free (`keepout`, `edge`). What the maker
  wants beyond that is neither kept nor checked.
- A text on the board is compared with the net beside it only where it stands `near` a pin, and only
  words for ground, the ends of a supply and voltages are understood.
- Ceramic capacitors of 1206 and larger keep 5 mm from edge and screws. That number is an estimate,
  and those that do not lose capacitance under voltage are not recognised as ceramic.
- Prices come from published lists and from quotes for bare boards. No quote for an assembled
  board of ours exists.
- Nothing tells the worker what must be kept from a part while others are soldered by hand,
  such as flux and cleaner from a humidity sensor. Its data sheet does.
- The size of a device, and the limit for it, are those without plugs. Beside them stands the size with the plugs in where a
  package says how far they stand out; so far that is `connector/plug-3mm81`. The other sockets are named.
- No one has printed an enclosure or a jig, or put a board into one. Gaps, and the holes for
  screws and contacts, come from data sheets and geometry. Print the base, the lid, a plunger
  and the bed of the jig once before you print more.
- A board that is turned by half may go into the bed of the jig if its outline and its screw
  holes look the same then. The clamp does not go down on it: do not force it.
- Heat, voltage drop, edges and emissions are steady-state estimates. Only copper is followed
  through the worst second of a scenario (`P003`), and a board that this second would make too hot
  until it is (`P001`). Parts, heat sinks and enclosures count as if they stored no heat: they last longer.
  docs/PHYSICS.md says how far each of them can be trusted; where a model is coarse it
  warns too early. Passing P005 is no proof of passing a test laboratory.
- Heat is judged by the average over a scenario. An alarm that sounds for one second out of
  five, and in the field until somebody comes, is only a warning of `P001` or `P003`: too hot
  if its worst second lasted. Write a scenario in which it sounds from start to end; then it
  is an error. Lost volts (`P002`) count in every second. Seconds are counted from the start
  of the scenario, so a load that is on for less than two may be seen in part only.
- Distances by voltage are kept by tracks and areas, for what the source says of a net and for what the
  scenarios have shown, each net counted from ground: two that rise together get more than they need.
  Parts are not placed by it, so that pads of two of them can come too close (`P011`, `F010`). `fab --draft`
  runs no scenario and knows of the source and of what an earlier run of the same source has shown.
- A `heatsink` counts for the heat only. It is in no drawing, list of parts or enclosure, nothing
  keeps parts away from it (`P010` finds them), and whether its pad insulates is up to you. Heat that
  goes through the upper side of a package into a heat sink on top of it is not known.
- Shunts are judged (`P008`) by the average of their current. One in the phase of a motor has none
  and is passed over.
- The overshoot of a power stage (`P009`) takes the largest current of the runs over 1 us, and knows
  how fast a transistor turns off only from a resistor at its gate or a driver whose pin states its
  resistance. Drivers with a set current state none.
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
- `assembly Drive` in it and `assembly Arm` in `link/arm-mj5208` go together step by step in the model. The masses of bearing 61800,
  magnet, inserts and of the screws in the servos are estimates, and so is the depth of the threads in motor and servo.
- Nobody has built the links `link/arm-mj5208`. That nothing touches is computed at eight poses with all screws and
  estimated plugs, without boards and cables, whose room behind a drive is tried in the foot and the stand alone; how far the bearings of a drive and of a servo give way under a load beside their axis is not
  computed. A drive weighs about 1.7 kg, so three of them make an arm with small servos for the wrist: stretched out
  it asks 2.8 Nm of the shoulder, and 4.6 Nm with 0.5 kg at the flange. Six drives in a row could not lift themselves.
- The volume, mass and inertia of a `solid` are exact. Whether somebody can make it is held against
  the walls, sizes and corners that two makers publish. Not looked at: how thin and long the tool has to be, how the
  block is clamped, threads, tolerances of fits, warping. The cost of the device has the
  material of printed ones in PLA, PETG, ABS or ASA; nobody quotes a price for the others, and the cost names them.
- Whether a `solid` holds is computed for loads that rest, in material that springs back, at room temperature. Within 5 %
  of the formulas for beams, shafts, tubes and a plate with a hole. Screws are reckoned as EN 1993-1-8 does, without its safety factors,
  each group as if it held the solid alone and the solid were stiff; whether they are tight enough not to slip or to come loose,
  what a threaded insert holds, and what pushes on a plate from its edge is not computed. Not computed: buckling, fatigue, creep of plastics,
  impact, what screws and bearings press on their holes (a force spreads evenly over a whole side), the solid's own
  weight, and prints that are hollow inside. The loads are those that you write; none comes from a scenario yet.
- Whether a `solid` goes through a board, the case or another solid is only looked at where an `assembly` puts them beside one another; `check` names the
  solids that stand in none. The device is in it as its plate, its parts as boxes with their leads, and what is printed, without its
  screws and cables; it has no mass there. `limits { size }` holds for the last assembly with the device in it, whatever else it holds. Metal before bare pads is told (M013), metal before the bodies of parts is not. `view.html` shows what the last assembly with the device in it puts around it, and no other solid.
- How strongly a magnet in an enclosure holds, what it does to a compass or a Hall sensor on the board, and what it costs is not
  computed. A `door` has no seal and no hinge, nobody looks whether what
  lies behind it gets out through it, how often its screws can be turned in is not known, and `view.html` leaves them out. An enclosure has no foot, no
  clip and no wall that is thinner before a light. A foot can be
  a `solid` with the device on it in an `assembly`. A board has no recess in its edge and no cut-out below a part, so an antenna whose
  maker wants air under it has to look over the edge of the board, and a larger `gap` keeps it inside the walls.
- Sheet metal: the size of the flat sheet is that of the usual tables for where the neutral layer lies, and the maker corrects it.
  Whether the tool of the press gets between two flanges, how large a sheet the press takes, and that a bend springs back
  or hardens the metal is not looked at. Flanges begin at straight edges of a flat box; there are no hems, louvres or welds.
- What is bought and sits in a solid is not in its mass, but in that of an `assembly` it is, as if it were equally heavy throughout.
  Fits are yours: a hole is as wide as you write it, and `pressed` is taken at its word.
- An `assembly` is looked at along lines about half a millimetre apart, one straight movement for each step. Not looked at: hands,
  cables, gravity, the washers you may want, how tight a screw is turned, and whether an unfinished one can be held or turned over. A key is
  as long as ISO 2936 says and needs room above the screw only, not to swing. It is one pose: what moves later is not moved.
- One radius or bevel for all edges of a feature. No threads, no bends of sheet metal.
- Mass and inertia count the solid as full. Printed parts are mostly hollow inside.

## Reading boards back

`decompile` is exact about the copper and has to guess about the rest.

- It reads what a factory gets: Gerber, drill files, lists of parts, and an image of the
  firmware. No photographs and no project files of other programs.
- Any number of copper layers, if the files of all are there: a gap in their numbers or a stated number that
  does not fit is refused. Which copper blind and buried holes join only files with attributes (Gerber X2) say;
  others that have such holes are refused. The new source says how many layers there are and what lay inside,
  and leaves tracks and planes to the compiler: they do not come back as they were.
- Outlines of up to 200 straight lines and arcs, and what is cut out of them if it is a circle, a slot or a
  rectangle with round corners, 1 mm wide or more. Of anything else the source holds the rectangle around it, or
  the cut-out is named and left out. Sharp inner corners become as round as the cutter makes them.
- Nets follow from copper and holes and can be relied on. Parts and values come from the
  lists. A part that the registry does not know comes back with its pads, its pins and
  questions, and does nothing in the simulation until somebody answers them.
- Files that name their pads (Gerber X2) and come with a placement list are read best. Without
  the names, pads of unknown parts side by side can be given to the wrong one. Without the
  list, a part is found only where its designator is printed beside pads that fit it. A
  warning says where that is so. On a crowded board that goes wrong: of the 189 parts of a sample of KiCad with
  four layers 135 were found, and at least 12 of the claims were false.
- Damage that nothing else in the files contradicts goes unnoticed: a wrong digit in the
  place of a screw hole, for example.
- Modules of the registry that consist of parts alone are recognised. Of one with another module
  in it, such as `CanFdEnd`, the inner one comes back with the parts around it.
- Firmware comes back as an image, which runs as it is. There is no way back to its source.
- It was tried with boards of this compiler and with the eleven sample boards of KiCad that
  have two layers and parts on them, and with two that have four: every net came back. Of fifty other collections of files
  that people have published, 23 came back as projects that compile, and 27 were refused with
  a reason. Nobody has held those projects against the boards they came from.
- Six boards of this repository come back from the files that `fab` writes with the same parts, nets, layers, outline and holes, and
  a test asks them: `sentinel`, `room-climate`, `wifi-lamp`, `arm-driver`, the hub of `arm6` and the round one of `joint24`. Of a part that the source itself
  defines, as the holes for wires there, only the pads can come back.
- Four boards of others for motors have been held against their source, all from mjbots/moteus (Apache-2.0) and plotted by
  KiCad 7: the controllers moteus c1 and r5 and an adapter with four layers, the controller x1 with six. The nets of all
  their pads came back as KiCad has them, with and without names in the files. With names all 443 parts have the pads
  they had; without them 418 of 423, and 416 in files that count in inches. What failed is the power plug of each controller, some of
  whose pins stand 10 mm from the rest and became test points. What the pins do stays a question to the reader.
  `NIHILO_BOARDS=DIR cargo test -p
  nihilo-decompile --release --test kicad -- --ignored --nocapture` asks the same of every `.kicad_pcb` below `DIR`.
- One of them, moteus c1 (38 x 38 mm, four layers, 119 parts on both sides), has been laid out again from the source that
  `decompile` wrote, by a `fab --draft` of 24 December 2026, with tracks of 0.127 mm and gaps of 0.15. **With the places of its maker
  no connection is missing**, after 5 minutes on a shared machine of 4 cores: 228 vias and 1533 mm of tracks, where the maker has 290 and
  1405. KiCad's check finds nothing. **With places of our own, 30 connections are missing**; only the holes, the angle sensor, the power
  posts and the connectors were given, and which side each part is on. KiCad counts the same 30.
  What stood in the way: we want 0.25 mm of room around every pad, which cannot be changed in the source, and 55 pairs of the maker's parts
  stand closer. The first trial ran in a program made for it, with 0.1 mm. Rings of holes and holes in the power posts that are
  finer than we allow were changed in the packages, six net ties, the vias in the posts and the texts left out, connectors given smaller bodies.
  No current was stated, so nothing says that these tracks carry what a motor takes, and nobody has built the board.

## Brushless joints

`firmware/foc` is a library for firmware that nobody has run on a chip or with a motor. It closes its loops
in tests around a motor that is calculated, with an average bridge and in some with one that switches. Cogging,
losses in the iron and the way from the winding to the housing are estimates in the motor's package. Left out are
saturation, field weakening and compensation of cogging in the control, and motors whose inductance differs along
and across the magnets. An encoder that keeps saying the same valid angle looks like a blocked rotor.

Of the gear, damping, moments of inertia and the friction that is there without a load are estimates. Below 1 Nm at the
output it wastes less than a printed one does: 62 % come through at 0.6 Nm, a paper has measured 14 to 32. Its stiffness
is the same at every load, and nothing wears.

The example of such a joint in the repository of Nihilo keeps what its fourteen scenarios promise, with its firmware on the simulated
STM32G431: torque at stall with 5, 10 and 20 A, what happens when the hub, the magnet, a wire of the motor, the supply or the cooling is gone, a
calibration that a loss of the supply does not take away. Its board is routed without a missing connection, and KiCad finds no error in it.
No attack on it does damage: of the last 255 a dozen could not be judged, and have been one by one since then. No package for the
factory has come of it yet.
With the finer tolerances of a package a second of this board takes one to two hours of a processor.
On that board the gates of the upper transistors, up to 36 V, come within 0.15 mm of other copper: solder mask lies between.
A short in the cable that several joints share is not covered: the capacitors of each feed it, and what the input switch
does to such a current is not known. The line of the emergency stop is a single one. Behind it two ways lead to the motor, one without firmware.
Each part of these two was broken in every way it can with `nihilo faults`. That
found nine faults that kept the motor running while the firmware read the line behind the gates, and later one that fed the open line
from the board; both are cured. The gate driver, the transistors and the controller have not been broken that way.

`firmware/motion` plans in joints, not in space: a tool that has to follow a straight line needs points on
that line first, and between points a joint comes to rest. It knows limits of speed, acceleration and jerk, no
limits of place and no torque. A goal that comes while a joint moves is reached by a way that in one case of fifty is
noticeably slower than the fastest, by 28 % at most in the tests. Nobody has timed it on a chip.

`firmware/joint-group` has commanded six joints in tests on the host only, each with the calculated motor above, whose load
is an inertia: no weight, no link that shakes another, a bus that loses frames or not but never delays them. After
a fault each joint brakes for itself, so an arm leaves its way a little.

The hub of the arm with six joints, `examples/arm6/hub`, is a board and its firmware, checked and simulated with three
real servos' models and three joints that are played: a wheel each, without motor and weight. A short of its cable is opened by a monitor; what the transistor
bears in that 0.2 ms is judged by its heating alone, not by the safe area of its datasheet. It is not
attacked and not built. `hub.c` has also moved three joints with their own firmware and calculated motors on the host.

**The whole arm**, `examples/arm6`: hub, three boards of `examples/joint24` with their motors, three servos, bus, cables and bodies, each chip with its
firmware. Two seconds of it have been simulated: it moves, meets something that holds it, loses its bus, is stopped. On the whole way its joints are
within 0.3 degrees of MuJoCo, except where something holds the elbow, which nobody compared. Both sides take masses, friction and
gears from the same packages, and these are estimates in part. Not done: minutes of work and the heat of them, the calibration of a joint that hangs in the arm, an attack on the whole, play and springiness of the gears,
the ground that a cable lifts. Its cables have lengths that nobody has laid. Nobody has built any of it. What comes next: a relay on
the board of a joint that shorts the motor when it has no supply, so that a stopped arm sinks instead of falling; how exact the hand is, with the play of the gears.

## New firmware over the bus

`firmware/bus-loader` brings a board with an STM32G431 another program over CAN FD; no other chip has its loader yet.
It has never run on a chip. In the simulator a hub brings a board its program over simulated transceivers, and the
bridge is off meanwhile. But a simulated controller cannot replace the program that it runs, so
that is the program it already has: another one is received and checked, and then a fault says so. That
another one takes its place, also when the supply fails again and again, frames are lost or damaged, the cable is torn
or the new program hangs, is shown with the loader and the hub compiled for the computer and the model of the chip
below them; there the programs themselves are played by the test. What a loss of the supply leaves in the flash is made up.
Programs are checked for errors and for the device and chip in them, not for who has made them: whoever can write to the bus can replace them. The
loader itself, the bus rates in it and the name of the device change with a probe only.

## The page for people

- It is in English and Chinese, and so is `test.py`, which leads through the test of finished
  boards. Diagnostics, descriptions of parts and the texts of the source stay in the language in
  which they were written. The sheets for the order and the jig are in English only.
- It has been opened in Chromium only, in windows as small as a phone's too. No one has tried
  Firefox, Safari or a real phone.
- An addressable lamp takes the mean of its current. The real WS2812B-V6 switches 12 mA per colour on and off, all
  lamps of a chain nearly at once: behind a current limit it may go dark where the simulated one shines. C024 adds up
  the peaks (`draws`) and holds them against the limit.
- The light of a lamp is estimated from its voltage at that moment. The current out of the supply
  is told as an average and a peak with its time, not over time.

## Numbers nobody has published

They are assumptions, chosen on the careful side where there is one, and marked as such in
the package. `nihilo explain` of a package or part ends with its row of this table; `nihilo check --json`
and the `report.md` of a package have the rows about the parts of the device.

| part | assumed |
|---|---|
| CH32V003 | length of the ADC calibration and offset without it, cycles of a DMA transfer, time in the factory boot loader, echo of its own bytes in half-duplex mode, start-up time of the clocks, that the wake-up timer (AWU) counts while the core is awake too, 100 uA in standby with an input that hangs between the levels |
| ESP32-C3 | cycles of those functions in the ROM that examples/truth/rom has not timed on a chip; time in the ROM before the program starts (3 ms, its greeting at 115200 baud, 5 ms), cycles until an interrupt is taken, numbers burnt into the eFuses for the ADC (within what the fields can hold), spread of the slow oscillator (30 %), current at 20 MHz, that the RAM, the UARTs and pins with nothing at them add nothing to the current (a real chip took 5 % more than the model with RAM, and up to 8 % less elsewhere), output resistance, bytes sampled in the middle of a bit |
| ESP32-C3 with ESP-AT | all its times, see "Wireless network"; the rate of 1 Mbit/s at which it sends; how long it listens around a beacon |
| STM32G4, STM32G031 | time from the end of a reset to the first instruction, time for VOSF beside the boost and for a change of the system clock, factors that the ADC's calibration finds and its error without them, on the STM32G4 the output resistance of the DAC, on the STM32G031 the clocks from a new choice of channels to CCRDY; an edge at a pin reaches the converter's trigger only if its line of EXTI lets it through |
| MLT-8530 | inductance 500 uH |
| LoudPiezo | the pump and drivers of its MAX3232: 5.5 V behind 30 ohm, switches of 120 ohm, and the voltages from which on it works. RS-232 does not pass through it. The piezo is a capacitor with 50 ohm; how loud it is nobody computes |
| Lamps of 5 mm | 10 ohm in the curve of either; how much they bear the wrong way round is not in their sheets |
| OLED module | 300 ohm in series with SDA for its acknowledge; the current of a picture grows with its lit pixels |
| SHT40 | the heater settles with 2 s; reading the serial number takes 1 ms; a supply that changes faster than 20 V/ms is noted when it comes up, not later |
| TMP117 | writing the configuration starts the cycle of conversions anew; the contents of EEPROM1 to EEPROM3 are made up; what a read beyond a register brings is 0xff. Left out: the SMBus alert response, and an EEPROM that keeps its contents without supply |
| TMP112, TMP102 | the voltages from which on they work are estimates; writing the configuration while a conversion runs lets that one finish. Left out: the SMBus alert response, the timeout of a held bus, and the warming by its own current |
| BME280 | the trimming of the humidity is made up, that of the rest is an example of Bosch's; what it draws is the largest value of its datasheet for the whole of a measurement; the voltage at which it stops is an estimate. Left out: SPI, noise, and the second in which humidity follows |
| BME688 | what a gas does to its hot layer is a stimulus in ohm, the same at every temperature of the plate, for its datasheet gives no curve; Bosch's index for the quality of the air comes from a library that is not here. The trimming of humidity and plate is made up. Estimates: the times of a measurement, 25 ms until the plate is hot, 400 C as the hottest it gets, 13 mA at every temperature, from which voltage on it stops. Left out: the parallel mode, which is a fault, SPI, noise, and that the plate warms the other three |
| TSOP38238 | its remote control sends the NEC code and nothing else, the least significant bit first and with 2.25 ms before "still held", which Vishay's document leaves open; every receiver needs the 0.25 mW/m2 of the worst one. An estimate: from which voltage on it works. Left out: lamps and sun, the gain that adapts itself, pulses without a remote control |
| BMP388 | the trimming is made up, for the datasheet prints no example; by how much a sensor is off is the typical value of its datasheet, which has no largest one; that it does not start when its rate is faster than it can measure, and the voltage at which it stops, are estimates. Left out: SPI, noise, the FIFO, which is told to who turns it on, the register with its clock, the watchdog of I2C |
| BMP581 | the voltages at which it starts and stops are estimates; what it draws while it measures is its published peak; `STATUS` never shows the ready core. Left out: SPI, I3C, noise, the FIFO and the memory for users, and who turns one of those two on is told |
| VEML7700 | the light is that of the white LED with which its maker calibrates; the white channel shows the same as the other one; a change of the configuration starts the measurement anew, and reading the flags clears them: neither is published. The formula of the application note is taken for every gain |
| LTR-303ALS-01, LTR-329ALS-01 | the light is that of the cold white LED of its datasheet, with a fixed share of infrared; what is written in the first 100 ms is ignored; the interrupt follows the last measurement. The driver's formula is that of an appendix which the published datasheet names and does not contain |
| BH1750FVI | the voltage at which it stops, that a new command ends a measurement that runs, and that the coarse mode counts in steps of four are estimates. Left out: noise, the dark counts, the colour of the light, and a second reset by DVI while VCC stays |
| DS18B20 | the alarm limits of a new one, byte 6 of its scratchpad, and that a conversion may be done after three quarters of its longest time are estimates. Left out: life from the data wire, noise, and that settings outlive the supply |
| Tft096, Tft114 | where the glass lies in the controller's memory, the order of its colours and that it shows the negative stand in no sheet: the middle of the memory and what is usual for such glass are estimates, and `tft_glass` in the driver is the place to repair them. Estimates, too: from which voltage on the controller works, how steep the curve of the light is, the pads for the tail, the 0.5 mm of tail and solder under the screen. The light goes through a coil that smooths it over 20 ms, as an eye does. Left out: reading anything back, scrolling, a part of the rows, 8 colours, gamma and voltages, the time from a pixel in memory to one on the glass |
| TSC2046 | from pins moved one by one it acquires for 3 clocks, as the real one does. If whole words come from a controller, all bits of a word come at once, and the first conversion after a change of channel sees the foils as they were before; the second is right. It looks for a finger every 0.5 ms. Left out: control bytes that do not begin where a byte begins, its noise, the 20 uA before the first control byte |
| `world/touch-panel` | two foils of 300 and 600 ohm, estimates, that are even all over; one finger; no capacitance and no bounce |
| PAM8302A | its outputs are the mean of their pulses, each 16 us. The current at which it protects itself, 3 A, the 10 ms until it tries again, 0.1 s until the chip is as hot as its losses make it, and 2 % for switching are estimates; 1.05 ohm in its outputs is what brings the powers of its table, 4 % off on the average, 12 % at 3.6 V and 4 ohm. Left out: the pulses with their disturbance, noise, distortion below the limit of the supply, less gain at 20 kHz, and the time to wake |
| EKMC1601 | its sheet gives no times of the output. Estimated: eight zones side by side over its 94 degrees, and the output is on for half of the way through each; before it has settled it goes on and off every half second. Left out: false alarms and which way somebody goes |
| MAX98357A | its outputs are the mean of their pulses. At 150 °C it stops and at 135 °C it goes on, 0.1 s until the chip is as hot as its losses make it, 2 % for switching and the 200 kohm that hold `GAIN_SLOT` at half the supply are estimates. Its sheet names a land pattern without showing it: the pads follow from the drawing of the case. Left out: left-justified and TDM data, which it reports, noise, and the edges of its pulses |
| PCM5100A | 10 ohm in its outputs, for its sheet only says that they bear 1 kohm; it starts right after the 16 frames that it waits for. Left out: a clock at `SCK` and left-justified data, which it reports, the filters and their delay, emphasis, noise |
| ICS-43434 | 200 ohm in its output; its noise is white. Left out: distortion below the level at which it clips, its filters and their delay of two frames |
| LM386 | its resistors are those of the sheet's equivalent circuit; the 1.3 V of its input transistors are an estimate, and with them the output rests 0.65 V above half the supply: at 6 V it gives 0.25 W into 8 ohm, the least the sheet promises, at 9 V 0.79 W, 13 % above the typical. With 1.2 kohm between pins 1 and 8 it amplifies 39 times, where a heading of the sheet says 50. Left out: more than 5 kHz of bandwidth, noise, distortion below the limits, the current of its inputs |
| `world/heated-body` | one temperature for all of the body, a loss in proportion to its excess over the air, a wire of constant resistance. Its default numbers are estimates: two measurements on the real thing give them. Its heat reaches no board |
| Ra-01SH, SX1262 | LoRa only: FSK, listening now and then (SetRxDutyCycle), waking by its own clock and the test tones are faults. Estimates: 5 us of BUSY after a command that changes no mode, 6 dB of noise of the receiver, 40 dB between two radios of one device, 25 dB through an antenna switch that stands wrong. A frame is whole at the limit of the sheet and gone 1 dB below it, and one that meets another of its kind needs 6 dB more. It does not know whether an antenna is there, nor that one factor disturbs another, nor what law allows |
| Ra-02, SX1278 | LoRa only: FSK, hopping and the endless frame for analyzers are faults. Silent: the clock at DIO5 and the wideband RSSI, which read 0, a gain that is set by hand, 20 dBm for more than 1 % of the time, and Semtech's errata; the driver leaves out 500 kHz and more than 17 dBm for them. Estimates: 60 us until a receiver hears after its synthesizer has locked, and what the Ra-01SH has of the air. The specification contradicts itself about pad 1: GND in its table, the antenna in its outline |
| W5500 | TCP only: UDP, and with it DHCP and names, MACRAW, waking by the network and PPPoE are faults, so addresses are written into the firmware. What goes over the cable are finished connections, not frames; no bit is ever lost there. Its own keepalive timer does not run, the yellow light does not blink, one packet that finds no room is held back and a second one is a fault. What a spark into the cable pushes through the transformers is not computed: `fab` leaves the pins of the RJ45 alone that lie behind them. Estimates: 2 s until there is a link, the voltages at which it starts and stops, the drop of its regulator, theta-ja |
| LAN | `Lan` is a switch with a cable: there or not. `LanClient` is one program that calls the device, sends one packet at a time, asks every second whether the connection stands and gives up after 5 s of silence |
| X322525 | the crystal does not swing: its capacitance at rest is all there is, and a chip beside it runs at its nominal frequency |
| `world/lora-node` | a radio with one setting, that sends what is typed as one frame and hears whole frames; it does not hear others of its kind |
| `world/speaker` | a resistor: no inductance, no resonance. It hears tones up to 5 kHz, and of a mixture only how often it goes through zero |
| DSHP04, DSHP06, DSHP08 | that their contacts bounce, and that a lever between its two ends touches neither: whoever reads them while somebody sets them has to read twice |
| MLX90614 | where on a target it looks: a rectangle square to its axis, and all beside it of one temperature; nearer than 10 mm the view of figures 28 and 30 is an estimate. It forgets its EEPROM without a supply, which the real one does not. What it answers before its first result, and that a cell of its EEPROM that was not erased keeps its value, are estimates. Left out: noise, the outputs of pulses and of a switch, other filters, a case that is not equally warm everywhere, and the error that talking to it without a pause brings |
| MAX31855K | the voltage at T-, what tells a short from an open wire, and zeros before the first result and after its 32 bits are estimates. Left out: noise, and that no thermocouple is a straight line, which neither chip nor model corrects |
| MAX31865 | the resistance of its switches is an estimate; it takes its inputs once at the beginning of a conversion and needs the longest time for it; writing the configuration ends a conversion that runs. Left out: noise and how its filter answers to hum. It looks once in a millisecond whether an input is beyond its limits; the real one always does |
| ATGM336H | which sentences it sends without being asked, that they begin 50 ms after the full second, 0.1 s for 1PPS, what it draws switched off, and 10 ohm to the supply of the antenna are estimates; its calendar begins on 24 December 2026. Left out: the commands of its maker, which is told; other rates, the warm start from `VBAT`, single satellites, and the errors of a real position |
| SHT30-DIS | left out: clock stretching, which is told; the alert with its limits, so ALERT stays low; noise, and how slowly it follows the air |
| SHTC3 | left out: clock stretching, which is told; noise, the larger errors at the ends of the ranges, and how slowly it follows the air |
| AHT20 | left out: noise, the larger errors at the ends of the ranges, how slowly it follows the air, and modes that the manual names without explaining; that a measurement may be done after 75 ms, and the voltage from which on it works, are estimates |
| SGP40 | its raw signal is 30000 at 0.5 ppm of ethanol, follows the air with 5 s and comes near the end of the range below 0.3 ppm: estimates, like the error of its first value. The humidity that firmware sends changes nothing. Left out: noise and the drift of the first hour |
| SCD40 | how long a peak of its current lasts is an estimate that gives the published mean; temperature and humidity follow at once. Left out: noise, what pressure, altitude and recalibration change, the self-calibration, and that settings outlive the supply |
| CAN transceivers | where the datasheet has only limits, a delay or a current is their middle. Left out: the current of dominant bits of frames, so on a busy bus a transceiver takes some 5 mA here and up to 60 to 80 mA in truth: give its supply room for that; waking up by the bus, slower edges by a resistor at RS |
| RS-485 transceivers | the voltages from which on they work are estimates. Left out: the current of the driver while characters pass. A driver that gives more than the 250 mA of TIA-485 is off within 20 µs and tries again after 20 ms, an estimate: a real one limits the current and switches off when it is hot |
| Circuits below `registry/block` | what a block bears was simulated and attacked, and its board drawn, but none has been built. Seven have been through a whole `nihilo fab` in a small device: `input-24v`, `rail-3v3`, `temperature-limit` and `valve` in `examples/blocks/valve-guard`, `usb-c-5v`, `rail-3v3`, `load-cell` and `rs485` in `examples/blocks/scale`. Drafts, whose own scenarios pass but no such device: `buck-3a`, `can-fd`, `current-both-ways`, `higher-of-two`, `li-cell`, `motor-brake`, `shaft-encoder`, `stop-two-channels`, `thermistor`, `watchdog`. A block cannot say how wide its copper and how large its distances have to be: that stands in its brief, and the check of the board tells of what is missing. `can-fd` and `rs485` have no clamp at their wires, since the chips bear 58 V and 70 V: of surges after IEC 61000-4-5, which neither datasheet names for bare wires, nothing is known. What a frame does to the wires of CAN as a voltage, the current it takes from the supply, reflections, and what the split termination is good for are not simulated: no test notices when the 10 uF at the supply or the capacitor in the middle of the termination of `can-fd` is missing. That one wire of `rs485` may touch 24 V while the bus talks is arithmetic. `higher-of-two` was plugged in with 1 uH of cable; without a fuse or a limit of the current a short behind it ends its transistors. A machine cannot prove its `stop` with `stop-two-channels` (J020), for the proof does not know that an LM74502 holds its gate at the source while it is off: simulated, either contact ends it alone. `rail-3v3` comes up slowly or not at all against a load that takes its current from 0 V on. `valve` does not tell a broken wire. `temperature-limit` does not know whether its thermistor still lies on what it is to watch. `input-24v` was struck with 500 V only, level 1 of IEC 61000-4-5, and a cable of 0.5 to 4 m; no test notices when one of its two damping capacitors is missing. `buck-3a` gives 12 V from 18 V on: the chip may do so from less, its model does not. In a room of 40 C its ceramic capacitors, which bear 85 C, get too warm at 3 A; its brief says what is left. `motor-brake` does not know how hot its resistor is, and nothing in it notices a switch that has failed closed. `li-cell` relies on the cell for a short of more than 24 A, and its gauge has not learned the cell: what it says in per cent is what it was told. That `usb-c-5v` needs its 10 uF only the attacks with sparks show. `watchdog` cannot tell a fuse that has failed closed. `half-bridge`, `brushed-motor`: the chip has no thermal latch and no limit of the slope in the simulation; the latch of a short is reset by letting go of `awake`. A motor that something else turns faster than its bridge does feeds back into `vin`, 60 V behind a diode; the test of `brushed-motor` has none. `three-bridges` tries again for ever into a short, and how hot its transistors get after more than 32 ms of that was not simulated. `stop-two-channels` has the structure of category 3 of ISO 13849-1; no performance level was computed, nobody has judged it, and that the supply is gone does not mean that the motors stand. `shaft-encoder` was read on half a metre of cable; what the field of a motor beside it does to the angle is not simulated. `load-cell` does not tell a broken wire of the supply of the cell; what its capacitor takes away of hum is not simulated. `current-both-ways` measures, and ends nothing: a short through it lasts until the fuse opens |
| SP3232E | its pump gives +-5.5 V at any load and supply once its capacitors are found at power-up, and takes twice the current of the line from VCC. Left out: ripple, capacitors that fail later, the current without a supply of a line that somebody else drives |
| CH343P, CH9102F | a computer without a driver of the maker is what they are played with. Left out: flow control, the inputs CTS, DSR, RI and DCD, the error of their clock (up to 1.6 %), the EEPROM |
| TJA1021 | its delays are estimates of 4 us, where the document has 6 us at most, and the wire goes low without the slope that the part makes. Left out: thermal protection, the limit of the current at LIN, a wake-up from the wire that began before the part slept |
| CH334F | its supplies, its reset, the power of its ports and what it takes, which a scenario sets with `computer` and `devices`. Left out: all data, so a computer in `harness` does not see what is behind it; the LEDs; the memory with its names; charging by a high RESET; a current of devices slower than 480 Mbit/s. Which level of V5 lies between its two ranges is told in `sim`, not in `check` |
| 74LVC, 74AHCT, 74HC, TXS, TXB | one output resistance for each family; an input between its levels keeps what it was. Left out: the current of each change, and that the TXS0108E changes its pull-ups |
| CD4051B, CD4052B, CD74HC4067, 74LVC1G3157 | the resistance goes with the supply and not with the signal. Left out: the charge that a switch injects |
| ADS1115, MCP3008 | no noise, no error of scale or offset. Left out: the SMBus alert response and the high-speed mode of the ADS1115 |
| LM393, LM339, LMV331 | two delays, for a hardly enough and for a large difference; a jump out of rest is seen up to 5 us late. Left out: input currents beyond the leakage, noise, chatter at a slow input. LM393 and LM339: with both inputs less than 1.5 V below the supply the output is low, as with the classic chip and with those that TI makes now; onsemi does not say it, and some that TI made in between go high |
| MCP6001, MCP6002, TLV9002, TLV9062, OPA333, OPA2333, LM358, LM324, LMV321, LMV358, NE5532, TL072, OP07C | one bandwidth, slew rate and output resistance at every supply, load and temperature, typical ones; one offset for all channels of a part; what they give and take at the output is one number, the lower one. Left out: noise, drift, limited rejection of common mode and supply, that an LM358 or LM324 sinks only some 50 uA below 0.2 V and distorts around zero current, that a capacitor at the output makes many of them oscillate, the diodes between the inputs of NE5532 and OP07C, the phase reversal of a TL072, the offset pins of the OP07C. Inputs outside their range are a fault, looked for every 0.1 ms once the supply rests. NE5532, TL072 and OP07C with one supply: only up to half of their highest voltage |
| INA333, AD620 | made of their three amplifiers and their resistors, typical values. Left out: noise, drift, limited rejection of common mode, a slower output at high gain, the range of REF, the 25 V that the inputs of the AD620 bear between each other; its bandwidth at a gain of 10 is 0.7 MHz instead of 0.8 MHz |
| ADS1256 | a result is the voltage at the end of the conversion, without the filter and without noise. RDATAC works with wires that firmware moves, not through an `spi` port. An answer that is fetched less than 50 cycles of the clock after its command, 6.5 µs at 7.68 MHz, comes with its bits upside down and a fault: what a real one gives then, no document says. Left out: the current into the inputs without the buffer, 150 kohm by the gain; the reset by a pattern at SCLK; whether a crystal is there |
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
| TS-1088, MSK12C02, SK12D07 | as the TS-1187A; the MSK12C02 joins nothing for 5 ms while it moves, the SK12D07 all three contacts, both estimates of the time. More than 20 mA between the outer contacts then are a fault |
| TTP223-BA6 | 0.5 s from the supply to the first measurement, and that a finger that is there in that moment is no touch, are estimates. Left out: how electrode, capacitor and cover share the sensitivity |
| 4743, 4753 | motors of Pololu: inductance and the weight of the rotor; that the gear loses the same share either way; which of A and B is first; that more than 2.45 Nm is too much after 100 ms. Its copper stays cold: a motor under much load turns up to a fifth faster than the maker measured it, and takes a fifth more current when it stalls. Left out: play in the teeth, and that it burns when it stalls for seconds |
| ATO-POB-S040 | inductance, the current that draws the spring off (0.6 of the usual) and the one that no longer holds it (0.2); that the page means milliseconds where it writes "m/s"; that it brakes a turning shaft with the 0.32 Nm of a standing one. Left out: its heat when it does |
| EC11E18 | turns at 36 detents in a second, whoever turns it; which level signal B has in a detent is left to chance, as its maker leaves it open |
| HF2150, HF49FD, SRD-05 | the slowest and least willing relay that the datasheet allows, at room temperature: a warm coil needs more voltage. The inductance of the coil is an estimate, for the SRD-05 the limits for direct current as well. Left out: bouncing and welding contacts, and that the armature changes the inductance |
| SN74LV1T34 | its delay at 5 V holds at every supply |
| STS3215 | how winding and case warm up; the resistance and voltage with which it drives its wire; that it forgets half a packet after 5 ms; that it turns the wire round in 2 µs when no delay is asked for, as LeRobot 0.3.3 says; that after a question to several each answers at the time it would if all before it were there; that writing a goal switches the torque on, as the maker's examples expect; register 80 as it leaves the factory; the pull-up at its wire |
| AS5047P, MT6701, MT6816 | which way the error of an angle goes over a turn; the magnitude that the AS5047P keeps (4700). Left out: burning settings, I2C of the MT6701 and what only it can set, U V W of the MT6816 and on the lines of the MT6701 (the MT6701QT has its own, for one pair of poles), noise on A and B, the lag of the compensated angle while the speed changes, the temperature |
| AS5600, MT6835 | what a magnet beside the axis costs the AS5600, how far it lags behind a shaft that turns, its gain between the weakest and the strongest field and the resistance of its output; the voltage at which the MT6835 warns of its supply. Left out and reported when a program asks for it: burning settings into either, the watchdog and the magnitude of the AS5600, the calibrations of the MT6835, the speed at its OUT and other places of its pulse at Z. Left out: the fast filter and the hysteresis of the AS5600, the bandwidth of the MT6835, the temperature |
| KTH7812 | what a magnet beside the axis costs it, the strength of its outputs and of its pull-ups; its hysteresis at A and B is not published and is 0. Left out and reported when a program asks for it: the correction for a magnet beside the chip, other shapes of the pulse at Z, a limit for the frequency at A and B. Left out: its filter of 0.51 ms, which delays no steady turning, and the temperature |
| BMI088, ICM-42688-P, LSM6DS3TR-C | the shape of their noise (white, as wide as the filter), the time that the LSM6DS3TR-C takes to start (15 ms) and to reset (50 µs), how long the interrupt of the BMI088's accelerometer lasts (100 µs), the lands of the LGA-14 (as large as the pads). Left out and reported when a program uses it: FIFOs, self-tests, motion functions, offsets that the user sets, an external clock, the BMI088 on I2C. Left out: the lag of the filters, the tolerance of the data rate, how offset and gain follow the temperature |
| ICM-45686 | the shape of its noise (white, up to the filter's bandwidth), the size of its pull-ups, the time of a reset (that of the start), what the data are worth before the first sample (0, as the register table says), its current at other rates than 1600 Hz and 50 Hz, the lands (as large as the pads). Left out and reported when a program uses it: the FIFO, the motion processor and its memory, an external clock, SPI with three wires, offsets that the user sets. Left out: the second interface, I3C, self-tests, the anti-aliasing filter, the averaging of the low-power modes, the lag of the filters, the tolerance of the data rate, how offset and gain follow the temperature |
| QMI8658A, LIS2DW12 | the shape of their noise (white, as wide as the filter), how long INT2 of the QMI8658A tells of new data (half a period), the strength of its outputs, the time that the LIS2DW12 takes to start (20 ms) and to reset (5 µs) and the length of its pulse (75 µs), the size of its pull-ups, the lands (as large as the pads). The datasheet of the QMI8658A contradicts itself about the byte order, the word that resets it and its revision; the model says what it follows. Left out and reported when a program uses it: FIFOs, self-tests, motion functions, offsets that the user sets, the commands of CTRL9, locked data, a conversion started at INT2 and the high-pass filter of the LIS2DW12. Left out: the samples to be thrown away after a change of the rate, the lag of the filters, the tolerance of the data rate, how offset and gain follow the temperature |
| MPU-6050 | the time it takes to start (30 ms) and to reset (1 ms), which its documents do not tell; the shape of its noise (white, as wide as the filter); what the registers of an axis on standby show (their last value); the strength of INT (from its level at 0.3 mA). Left out and reported when a program uses it: the FIFO, the self-tests, the detection of motion, the motion processor, the sensors behind AUX_DA and AUX_CL, FSYNC and a clock from outside. Left out: the lag of the filters, the tolerance of the clock, how offset and gain follow the temperature. The lands are 0.05 mm narrower than the maker's, so that 0.2 mm stay between two |
| BMI270 | whether the 8 kB of configuration are the ones of Bosch: the model checks that all of them come, in time and once; the package names where they are and does not have them. The FIFO, the features (motion, steps, gestures), the second interface, the self-tests, the user's offsets, its memory and SPI with three wires are missing, and each is told when it is asked for; the influence of z on the rate about x is 0. Estimates: the bands of the filters other than the normal one, the noise in low power, the current of the slow accelerometer between two numbers of the datasheet, three pull-ups |
| ICM-20948 | the time a reset takes (11 ms, as long as a typical start), the size of the pull-ups at AUX_DA and AUX_CL, the current of the sensors when they are always on (tables 17 and 19 drawn on to their ends), noise of the magnetometer, of which the datasheet tells nothing. Left out and reported when a program turns it on: FIFO, self-tests, motion processor, wake on motion, FSYNC, offsets, swapped bytes and delays of the I2C master, sensors behind it; left out in silence: the time the master takes for its transfers, the lag of the filters, the tolerance of the clock (9 %) |
| BNO055 | how it fuses: Bosch does not tell, so it is a complementary filter from the literature that lets gravity and the field correct within a second; which way the axes of the world point (x east, y north, z up) and the sign of roll; 100 new values a second in the modes without fusion; how the 12.3 mA divide between VDD and VDDIO; the time from one mode to another without CONFIGMODE between. Its calibration is a stimulus, since the movements that it wants are not simulated. Left out and reported: UART and HID, boot loader, interrupts, low power mode, self-test on request, power modes of the single sensors; left out in silence: the radii that a calibration finds, soft iron, the stretched clock, the crystal, the lag of the filters |
| LSM6DSV16X | the time it takes to start (15 ms) and to reset (50 µs), the shape of its noise (white, as wide as the filter), the current of the low-power modes between and beyond the two rates of its table, the size of its pull-ups, the lands (as large as the pads). Left out and reported when a program turns it on: the fusion of both sensors, the FIFO, the self-tests, the embedded functions, the second channel, the chains for cameras, the sensor hub, Qvar, rates led by INT2, the other rates of high accuracy, the high-pass filter, user offsets, the time stamp. Left out: the lag of the filters, the tolerance of the data rate, how offset and gain follow the temperature |
| MMBT3904, MMBT3906, SS8050, SS8550, BC847C, MMBT5551 | fitted to the typical curves at 25 °C: gain within 14 %, base-emitter voltage within 50 mV, saturation voltage within 20 %, at their worst; the curves of SS8550, BC847C and MMBT5551 raised to the middle of the ordered rank of gain; the breakdown between collector and base at the voltage that it bears at least; constant capacitances, no storage time (200 ns and more after saturation), nothing of temperature; no limit for pulses, since no datasheet has one |
| ULN2003A, ULN2803A | the circuit drawn in the datasheets, with transistors chosen to fit the typical saturation voltages and TI's guaranteed output current; the typical and the highest gain; the clamp diode as a straight line through 1.7 V at 350 mA; breakdown at 60 V; the thermal resistance of the ULN2803A, taken from the ULN2003A; no delay (0.25 µs) |
| DRV8837, DRV8870, DRV8871, A4950, L9110S, DRV8833, TB6612FNG, DRV8876, BTN8982TA | the current at which the DRV8837 turns off a short (the middle of what the datasheet allows), the same and its deglitch for the A4950, dead time of the DRV8837, delays of the A4950, L9110S and TB6612FNG, the diodes where no drop is given, the resistance behind VCP and VINT of the DRV8833, how the DRV8871 and the BTN8982TA measure the resistors at ILIM and SR, the clamp of IPROPI, the filter of the BTN8982TA's current limit, and the voltages at which it turns on and off. IS of the BTN8982TA is the mean of eight looks, 10 µs apart. A current is looked at every 20 µs at the latest, and sooner when it comes near the limit. Left out: the turn-off when the chip is too hot (S003 tells of the temperature), the slopes of the outputs, the error of the DRV8876's current mirror, how the limit of the BTN8982TA moves with the slope of the current, the A4950's stop at zero current while the current runs down |
| A4988, DRV8825 | the turn-off when the chip is too hot, the slopes of the outputs, the charge pump, the error of the current steps, the supply of the outputs as a condition (A4988). How fast the protection against shorts of the A4988 is, the dead time of the DRV8825, its body diodes and the voltage at which it stops again are estimates. While a current is to be zero both transistors to ground are closed, or both are open once it has run down fast; the datasheets do not say. The capacitors at VREG and V3P3OUT are not asked for yet, since the catalog has none of 220 nF and 470 nF |
| Gear motor 37D 50:1 | its inductance and the inertia of its rotor. Left out: play and spring of the gear, the noise of its brushes, how it warms up; at 12 V under load it is 10 % slower than the maker measured |
| TMC2208, TMC2209 | a clock at CLK, writing to the OTP memory, CoolStep (told when it is switched on), the tuning of PWM_GRAD while the motor runs, warnings of heat and of an open load, the filter for uneven steps. StallGuard does not measure the motor: its number follows the stimulus `load`. How fast the voltage chopper settles, the body diodes and the voltage at which the chip stops again are estimates; the land is IPC-7351 for the leads, since the datasheet draws none. |
| TMC2240 | a clock at CLK, the warmth of the chip itself (ADC_TEMP shows the ambient temperature, and nothing overheats), CoolStep, the chopper with a constant time off and full steps at high speed (each told when it is switched on), the passive fast decay, the tuning of PWM_GRAD while the motor runs, a measurement in the slow decay, an open load, SG4_IND, the rate of the edges, `chopper on` at DIAG1, a charge pump that fails. StallGuard follows the stimulus `load`: where its line begins is an estimate. So are the settling of the voltage chopper, the body diodes and the land, whose drawing the datasheet only names. That datasheet is marked preliminary; the maker's newer one could not be read |
| TMC5160A | a clock at CLK, the warmth of the chip and its thresholds, DcStep, the chopper with a constant time off and full steps at high speed (each told when it is asked for), CoolStep, the passive fast decay, the tuning of PWM_GRAD, an open load, the memory that is written once, steps and direction at the DIAG pins for a second driver, `chopper on` at DIAG1, SWN as the second line of the wire. The ramp is computed in pieces of constant acceleration instead of the chip's ticks; what it does when it cannot stop in time is this model's reading of the datasheet. StallGuard follows the stimulus `load`: where its line begins is an estimate, as are the start of the chip, the currents from the pump to the bootstrap capacitors, the settling of the voltage chopper and the land, which the datasheet does not draw |
| L298P | the slopes of the currents, the turn-off when it is too hot, what the slug is tied to (no page says it), and a thermal resistance on a plain board: the document has only the one on aluminium. Estimates: how far beyond the supplies an output may go (2 V), the capacitance there, the size of the pull-downs, which are taken from the current into an input |
| TCRT5000L | how fast it is: the document says nothing, and the model looks at the emitter every 20 µs; daylight; the voltage that the transistor keeps when it has more light than it needs, which is lower here (some 30 mV at a tenth of its current) than in figure 7 (140 mV); the seventh by which its current grows from 1 to 30 V. What a surface sends back is a share of the maker's mirror: paper and floors are not in the document |
| DRV5055A3, DRV5032FA | noise, the roll-off at 20 kHz, the drift of the voltage at rest with temperature and age; the DRV5032 draws its average current all the time. The field is a stimulus of each chip: no magnet is computed |
| LIS2MDL, MMC5603NJ, TMAG5273A1 | the shape of their noise (white), what they pull a line down with, the current of a single measurement, the lands of the LGA-12 (as large as the pads). Left out and reported when a program uses it: self-tests, SPI and swapped bytes of the LIS2MDL, I3C, single axes and a set once in many measurements of the MMC5603NJ, thresholds, sleeping, CRC, short reads, another address and corrections of the TMAG5273A1. Left out: the tolerance of the gain and of the data rate, the drift with temperature. The field is a stimulus of each chip: no magnet is computed |
| HX711 | the strength of DOUT, the noise at other gains than 128. Left out: the regulator at BASE, a crystal or clock at XI, the drift, the error of the gain |
| NAU7802, CS1237 | how long a calibration of the NAU7802 takes (six results) and how large the offset is that it takes away, the losses of its regulator and of the CS1237's REFOUT, the noise of the CS1237 at other gains and rates than 128 and 10 a second, the count of its temperature sensor, the edge at which it takes a bit (SCLK falls), the land of the SO cases (IPC-7351). Left out and reported when a program uses it: a crystal, results that begin by themselves on the bus, the strong pull-ups, the current that finds a broken sensor and the extended common mode of the NAU7802. Left out: the lag of the filters, the drift with temperature |
| IR2104, FD6288Q, EG2134, DRV8300D, UCC27211A, UCC27524 | the resistance of the outputs (that which gives the rise and fall times of the datasheets with their test load), the voltage below which the EG2134 stops and its thermal resistance, how the DRV8300 measures the resistor at DT. The table of the EG2134's datasheet contradicts its drawing about which output belongs to which phase: the drawing is followed. A pulse shorter than the delay that it has to pass is swallowed, also where the datasheet promises less. Left out: the peak currents as limits, the spread of the delays, that an output without any supply is held low only weakly, the current that each pulse costs inside the chip |
| MOSFETs in `transistor/mosfet` | the curve just above the threshold: a level-1 model fitted to on-resistance carries up to six times the real current there. Lasting current of parts rated for a cooled case alone (HYG025N06, TPN19008QM), pulses of the 2N7002, share of solder paste on large pads and the land of HSOF-8 and TSON-8 are estimates of ours. Resistance and threshold do not follow the temperature A gate that rests between the lowest and the highest threshold lowers its own threshold by 2 mV for 10 ms, to see whether the source moves along; a follower jumps by up to 10 mV for a microsecond then, and what hangs at the source is taken for a straight line |
| B5819W, SMBJ14A, SMBJ24CA, 470 uF 25 V | the leakage of the Schottky diode when it is warm, 1 mA at 100 C, does not grow with the temperature; breakdown of the clamps is the highest of the datasheet, for a line that they protect the worst case, for their own heat the best |
| DRV8323 | its gate monitors see a gate on above 2 V and off below 1 V; after a fault it switches off with 50 mA; output resistances of charge pump (100 ohm) and amplifiers (10 ohm); current of its logic supply beyond 30 mA. Left out: its own temperature, offset and settling of the amplifiers, a missing flying capacitor, the energy that the charge pump takes from VM. Of the converter in the DRV8323RS: how its loop is made, which follows a figure of the LMR16006X, and the diode outside in `fast` (0.38 V and 50 mohm); left out are its thermal stop and that it runs without VM |
| DRV8353 | as DRV8323, and: DVDD beyond 10 mA; its gates go off gently as 8.3.6.6 says. Of its two statements about register 5 after a reset (figure and table differ) the table counts. Left out besides: the 100 ns to 200 ns more dead time while current holds the phase up |
| DRV8301, DRV8302 | the resistances of the regulators, of the bootstrap diodes and of the charge pump; the pump gives at most twice PVDD1 less 1.5 V; 10 V through 1 Mohm keep a bootstrap capacitor charged while its high side stays on; the level at which one gate waits for the other (1 V); from 2.6 V on OC_ADJ of the DRV8302 counts as "no protection"; -5 V to 65 V for SH_x, for which there is no rating. The converter of both: the edges cost 15 ns times voltage and current and 3 nC a period, taken from a figure of the TPS54160, whose data sheet stands in where theirs is silent, also for the limits of PH; the voltage of the diode outside in `fast` (0.38 V and 50 mohm). Left out: of the converter the slope compensation, a clock at RT_CLK, the thermal stop and that it runs without PVDD1; the temperature of the chip with its warning and its stop; the offset of the amplifiers and so what their calibration is for; the device ID reads 0, since the document does not give it |
| DRV8701E | the resistances of its charge pump and of the amplifier's output, the dropout of its regulators and the current at which they give way (40 mA; 30 mA are promised), the level at which one gate waits for the other (1 V, where the chip also looks for faults). Left out: its own temperature, the error and the settling of the amplifier, a missing flying capacitor, the energy that the charge pump takes from VM |
| DRV8313, DRV8316C, DRV8317H | the drops of the body diodes, the resistances of charge pumps and amplifier outputs, the voltage of the DRV8313's pump and the supply at which it stops, and how fast the DRV8316C's buck regulator settles. Currents are looked at every 5 µs at the latest, and sooner near the limit. Left out: the turn-off when the chip is too hot (S003 tells of the temperature), the slopes of the outputs, the errors of the amplifiers, the current that each transistor of the DRV8313 holds during the 5 µs before it turns off, in the DRV8316C the ripple of the buck regulator, AVDD fed from it, and, with a note when firmware switches them on, active demagnetization and delay compensation |
| BQ79616 | bandwidth and strength of its 6 V regulator, how its inputs settle in the 4 ms after waking, the bit time before an answer, how long it waits for TSREF before it calls it missing (10 ms), and that the times of cells drained by turns run on together. Left out: the daisy chain at COMH and COML with its tones, so there is one chip and not a stack; the OTP memory, SPI over the GPIOs, the self-tests, the comparisons of its two ADCs and their errors. A device that switches one of these on is told so, but for the errors |
| BQ24650, TPS55288, IP2326, IP5306 | how strongly their loops answer, the switches of the two chips by INJOINIC, and more that their packages name. Left out: that the BQ24650, the TPS55288 and the IP5306 turn off when too hot; that the IP2326 asks a charger at DP and DM for a higher voltage |
| STUSB4500 | the strength of its regulators. Left out: its registers, which another document describes, so firmware cannot change what it asks for |
| Switching converters of `power/` | that they switch off when too hot is left out: the simulation says instead that the chip becomes too hot. What charges the bootstrap capacitor again in long pauses, clocks from outside and the ramp against subharmonic oscillation are left out where the package says so. Capacitances of their switches are estimates |
| LM2596, XL1509, MP1584, TPS5430, TPS54331, TPS54360B, TPS54560B, LMR14050, LMR16030 | in `sim` without `--exact` the current of the diode on the board flows in the chip, through a diode whose curve is an estimate: rating and heat of the real one are checked in `--exact` alone. The smallest pulse of the LM2596, the TPS5430 and the XL1509, the 50 kHz of the LM2596 in a short circuit and where the XL1509 begins with its 50 kHz are estimates |
| LMR14050, LMR16030, SY8089A, TPS61023, TPS63020, MT3608L | nobody says how their loops are made: they are such that a step of the load does what a figure of the datasheet shows, for the MT3608L, which has none, an estimate, as are the length of its start and the voltage at its OC |
| TPS62130, TPS63020, TPS63802 | the start of the TPS62130 without a capacitor at SS (25 us), the current of a burst of the other two (0.25 A and 0.6 A) and what flows back in the TPS63020. Left out: the 50 us from EN of the TPS62130 to its first pulse and that VOS stops it at 7.4 V, the lower limit of a hot TPS63020 |
| LM5146, LM5164 | how fast the clamp of the LM5146 at COMP follows. Left out: its clocks at SYNCIN and SYNCOUT, that its current at ILIM grows with the heat; the standby of the LM5164 between 1.1 and 1.5 V at EN |
| K7805-1000R3, B0505S-1WR3, TPS60403 | coil, capacitors, limit and start of the K7805 are estimates, and its maker gives no thermal resistance: above 71 °C around it, it bears less than 1 A and nothing says so. Left out: the ripple of the B0505S and that it may not start into more than 2400 uF; the TPS60403 below 1.6 V |
| Linear regulators of `power/` | no thermal shutdown, no noise, no drift with the temperature; the current through GND is that without a load. The limit of the 78L05 (above 10 V across it), the L78M05 (above 10 V) and the LM317 (above 15 V) really falls and here does not, so a short circuit at a high input looks better supplied than it is. AMS1117 and LM317 need a least load and may ring with ceramic capacitors: neither is simulated. Where the limit of the ME6211 begins (600 mA) and the dropout of the LM317 are estimates |
| TL431, CJ431, REF30, REF5025 | what the two shunts draw below 2.5 V, their saturation and bandwidth are estimates. Left out: that a TL431 or CJ431 may oscillate with 10 nF to 10 uF, that its reference falls as the cathode rises; drift and noise of all four, TRIM of the REF5025 and the 10 mA that it can take in |
| CH221K, CH224A, HUSB238 | how long they wait for the offers of a charger, how they read the resistor at CFG or VSET, what an open pin rises to. The document does not say what a CH221K or CH224A does if the charger lacks the voltage: here it takes the next lower one. Left out: every charging protocol but USB Power Delivery, the chip in the cable, and 28 V |
| FUSB302B | how soon it knows which end of the cable was found (1 ms). Left out: messages to the chip in the cable, test patterns, AUTO_PRE, a cable's chip alone on a wire, and the heat that opens the switch of VCONN |
| TPS25940, TPS259474, TPS26600, SY6280, TPS22918, LM5069 | capacitances of their pins and the gain of the limit of the LM5069. Left out: the shutdown by heat, which ends a lasting short circuit in the real ones, the simulation says that the chip becomes too hot; that the limit of the TPS25940 falls above 10 W and its delays at EN and OVP are shorter; that the discharge of the TPS22918 is weaker at 1.8 V; 11 and 55 us at UVLO and OVLO of the LM5069 |
| LM74700, LM74502, LM66100 | left out: that the pumps of the first two go on and off within a volt. Two LM66100 that feed one net get the warning C016, which does not know that nothing flows back through them |
| BQ24074, BQ25895, BQ25756 | the thermistor's source of the BQ24074 and its wait after a shutdown (10 ms); the currents of the BQ25756 into an empty battery, how fast they rise, and below which it leaves out pulses. The first two are at once as warm as they would become. Left out: the pauses of the BQ25895 between pulses at light loads, its talk with chargers that give 9 or 12 V and its search for what a source can give; of the BQ25756 the search for the best voltage of a solar panel, a clock from outside and the strength of its drivers |
| TP4054, TP4056, MCP73831, HY2213 | the currents of the TP4054 into an empty cell between the resistors of its graph, those beyond the largest resistor of the makers' tables, and when TEMP of the TP4056 counts as grounded; the resistances at OUT of the HY2213, whose delay of coming back is left out |
| DW01A, FS8205A | the resistor at VM of the DW01A after a short circuit and which over-currents count when; the body diode of the FS8205A. Left out: the power-down below 2.5 V and the shortened delays of a test |
| BQ76920, BQ76930, BQ76940, BQ77915, BQ76952 | resistances behind SDA and ALERT, and how the thresholds of balancing of the BQ77915 climb. Left out: how far the clocks of real pieces lie apart, their own heat; of the BQ77915 its test mode, its tests of itself, VTB, TS and LD; of the BQ76952, with a note when it is switched on, permanent failures, latches after several faults, the timeout of precharging, DEEPSLEEP, SPI, HDQ, the CRC, thermistors at other pins than TS1 to TS3, the regulator before REGIN and the OTP memory, so its settings are gone without a cell |
| BQ27220, BQ34Z100 | neither learns: capacity and resistance are those that are set, for the algorithm needs tables that TI does not publish; the curve of the BQ34Z100 is an estimate for lithium-cobalt cells. Left out: thresholds that follow current and temperature, calibration, the thermistor of the BQ27220 and its profiles 2 to 6; HDQ, LEDs, ALERT and authentication of the BQ34Z100 |
| INA180, INA181, INA240, INA219, INA226, INA228, INA237, INA3221 | exact but for what a scenario or the red team sets: no noise, and of the INA180, INA181 and INA240 no error of the gain. Resistances at the references of the INA181 and the INA240 and at VPU of the INA3221 are estimates. Left out: the SMBus alert response of the INA226 and the INA228, the high-speed mode, the time-out of the INA3221's bus, what an edge at the inputs leaves at the output of an INA240 |
| ACS712, ACS758, CC6920 | how near the output of the CC6920 comes to its ends and its thermal resistance, that of the ACS712. Left out: noise (11, 6 and 30 mV), the field of a magnet or of a trace beside them, and that the conductor of the CC6920 has a third more resistance at 125 °C |
| TPS3823, TPS3839, TLV803 | how soon the oscillator of the TPS3823 turns. Left out: how long a dip has to last to be seen; RESET at a supply too low for the chip is low, where the real one is undefined |
| Holders of `battery/` | the holes of the AA holder, how high a cell stands in the one for 18650, and that its 30 mohm count for both contacts together are estimates. The CR2032 rests at 3.0 V from the start, where one from the shop shows 3.2 V until some percent of it are gone |
| MAX17048 | its algorithm is not published; the model follows a voltage at rest that the cell would have |
| Cells of `battery/cells` | the resistance of the LP503035, its voltage at rest and how long its protection waits are estimates, for its maker names none of them; the CR2032 answers a pulse with an estimated share of its resistance. Left out: that they are weak in the cold, warm themselves, age and differ from piece to piece |
