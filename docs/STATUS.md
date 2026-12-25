# Status

A green run means that the source keeps its promises in the model. This page says what
was tried and what was not, [LIMITS.md](LIMITS.md) what the model leaves out and [ESTIMATES.md](ESTIMATES.md)
which of its numbers nobody has published. Read them before you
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
the data of J025. Pins are open, high, low, pulled up or toggle at 25 kHz: no analog output, no other frequency and no bus.
They move all alike, every other one against the rest, or one against all others; no other combination is tried. Pins that rest are held for 2 ms, or
until nets behind a resistor and a capacitor rest too, 500 ms at most, and pins that toggle for 2 ms, all together for 50 ms at the end.
So a gate that a resting pin opens only after more than 500 ms, or a toggling one after more than 50 ms, is not seen, nor one that moves by less than 1 mV in
2 ms; the message names nets that still moved after the 500 ms. A chip
without a model does nothing, parts have the values of their models, except for the threshold of a transistor whose gate
rests in between, no part breaks from what the pins do to it, and all boards have one ground. Of 74 machines made to
fool the search of J021 58 are alive after the stop by what a datasheet allows, and this finds 54. Every stop is tried
with the supplies a tenth higher and a tenth lower as well, and with gates that keep their charge.

It looks only at the nets of `cuts`, not at other supplies or at what falls, and it presses a button that stays
pressed: what comes back once it is let go of is said, but is no fault.

That firmware gone mad found nothing is no proof. Seven kinds of machines are known in which something gets past the stop and it says nothing:

| what gets past the stop | why it is not seen | who says so instead |
|---|---|---|
| a beat that comes from the world outside, through a capacitor | the pins move, the sources of the world stand still | nobody: the search in the circuit counts them as standing still, too, and says J021 |
| a chip that has less supply than its datasheet asks for | its model works on | J020 or J024 |
| a chip whose package has no model | in the simulator it does nothing | J020 |
| a chip that gets its supply only by the body diode of a regulator | the diode is in the package, whose datasheet names it but promises no supply by it | J020 |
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
A switching regulator that names neither a `limit` nor `amps`, as the MT3608L, counts as able to give all that is asked of it.
The search counts every single failure of a part, a wire and an insulation: with three motor boards that takes up to five minutes on
four cores. The answer is kept until something changes that it reads.
What `check` does not see: how long a stop takes, and what motors feed back meanwhile; whether the
frames that `bus` lists are those the firmware sends, and whether the line is short enough for its rate; how warm a wire gets; tracks and contacts on the way of
a supply, and parts in its ground. `check` turns each joint alone through its range (J028) and `sim` tells which links hit each other, or a table that
is a link, on the way of a scenario. Neither looks at cables, boards and cases on the links, what the arm carries and how far anything bends, `check` not at more
than two joints away from rest, and `sim` not at two links on one joint. The mass of a unit is that of a
point. Closed chains and a base that moves cannot be said.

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
  One without the room for that stays sharp and is named, and `check` refuses it.
- Texts on the solder side come back near the part they stood by, not at their old place; where no part is near they are named and left out.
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
None of the 252 attacks does damage, all are judged, and `fab` writes a package for the factory; nobody has ordered it.
That takes hours, so no test repeats it.
The test for finished boards is missing in it: one of the good boards on which it is tried has no voltage at its chip.
On that board copper with 31 to 42 V comes within 0.20 to 0.25 mm of other copper at five places, where `fab` wants 0.3 mm: solder mask lies between.
A spark into the second plug runs through 12 cm of copper before the diode at the first one takes it.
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

## Two more pages

What the simulation leaves out stands in [LIMITS.md](LIMITS.md), what was assumed about parts in [ESTIMATES.md](ESTIMATES.md).
