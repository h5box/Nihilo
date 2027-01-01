# Status

A green run means that the source keeps its promises in the model. This page says how far that goes. Read it before you tell anybody that a device is
finished, and pass on what concerns yours.

## Ten things to know

1. **Nobody has built anything of this.** No board, joint or arm made by this compiler has been through a factory. Its firmware has run on two real
   chips, both on boards from a shop ([TRUTH.md](TRUTH.md)): an ESP32-C3, where it met a driver that lost data each time and had passed every test
   here, and an RP2040, there only out of its RAM. No CH32V003, STM32, AT32 or RP2354A has run it: expect the like of them.
2. **Order five pieces first**, and look at the factory's preview yourself. Which way a part lies on its pads is calculated from drawings and
   confirmed for a few parts only; `order.md` names the others.
3. **Nothing here makes a machine safe.** `check` searches for a way in which something stays alive after the emergency stop is pressed, and says that
   it found none. That is no proof. It knows nothing of a contact that welds, or of what a machine does without power: the hand of the simulated
   `examples/arm6` sinks to the table with 0.25 to 0.6 m/s after the button is pressed, because relays make brakes of its motors, and hits it with
   4 m/s where they fail. For its stop `check` finds no way past and no end of its doubts either (J024). And when that arm stops by itself because somebody is in its way,
   its shoulder may go on pressing. Whoever answers for a machine near people needs somebody who knows that trade.
4. **Parts do what their datasheets say**, mostly with typical numbers. A number that no document gives is an estimate, and the package says so:
   `nihilo explain servo/sts3215` shows that of the servo.
5. **The time of firmware is counted, not measured.** On the ESP32-C3 80 of 93 short sequences take what the real chip takes, to 1 %. An RP2040, the
   first Arm chip that was asked, took exactly the cycles of the simulation in 51 of 67, and in all 67 since its model was corrected by what it had said. Its
   drivers take the simulated time to 1 % in 141 of 153 values. That is one chip of each kind. For all others the cycles come from manuals, and nobody has compared them.
6. **The attacks are a list, not everything.** Not on it are mains, surge and burst, a charger that gives 9 to 20 V unasked, vibration, damp and a
   radio nearby. Two faults at the same moment are not played.
7. **The test of finished boards finds a part of the mistakes** that an assembly line can make: 81 % on `sentinel`, 49 % on `examples/brain`, whose
   board runs no firmware of ours. `report.md` says how many on yours, and names the others.
8. **Mechanics are rigid bodies.** Links pass through each other, gears lose and give what the source says, and their life is a formula. Heat goes
   through still air, or along a board through air whose speed a scenario states and nobody computes.
9. **Prices are those of one day**, which the package names. Four and six layers and assembly are estimates. Machined parts, cables, screws and your
   time are not in them.
10. **It is slow where motors turn.** A small device runs several times faster than the clock, a machine of six motors about 100 times slower.

## What this version does not do

- **Protect you from a project.** The models in a project's own packages are C. Whatever simulates a device compiles them and runs them with your
  rights; `check` runs nothing of them. Read the project of a stranger before you run it.
- **Order.** `deploy` prepares an order and checks that it is what was verified. It tells no factory, and nobody has sent such an order.
- **Other chips.** Eleven controllers can be simulated: CH32V003, ESP32-C3, STM32G031, STM32G431, STM32G474, STM32F103, STM32F405, AT32M412, AT32M416, and one
  of the two cores of the RP2040 and the RP2354A. There is no FPGA, and no radio but a module that brings its firmware along. A computer with Linux, as on `examples/brain`, is replaced by
  something that writes registers.
- **Some kinds of parts.** The registry has 1171 packages. It has no laser that measures a distance, no reader for NFC, no codec,
  no cellular module and no bare radio chip for WLAN or Bluetooth. `nihilo parts` finds what there is. A part of
  your own goes into the project, see [PACKAGES.md](PACKAGES.md).
- **Other boards** than flat, stiff ones with two, four or six layers and holes that go all the way through.
- **Learn from the field.** Nothing comes back by itself. `nihilo replay` plays the record that a device kept, if somebody brings it.
- **Speak other languages.** `view.html` and `test.py` know English and Chinese, everything else is English. The page was opened in Chromium only.

## What was tried, and what came of it

The referees of the tests are programs and numbers of others: ngspice for circuits, QEMU for instructions, MuJoCo for bodies, KiCad for boards,
manuals for chips, formulas and published measurements for heat and strength. The code, the tests, the packages and nearly all second readings come
from one family of language models. What it misreads everywhere alike, none of these tests shows. Of circuits drawn by lot with extreme values about
4 % disagree with ngspice, three of them for a reason that nobody knows.

### Real things

- **One ESP32-C3**, revision v0.4, with nothing but its USB cable. It showed a driver that lost settings in flash each time, a watchdog that locked
  the chip against the next program, a sleep after which the computer did not find the port again, and a stack that lay on variables of the ROM. All
  had passed here; all are repaired. Some 140 functions of its ROM give the same results as the model, and take the same time to 2 cycles. The
  firmware of `examples/arm-driver` gives the same answers there as in the simulation, byte for byte, but not always as soon. Six runs of 14.1 h
  together met no fault. Not compared: the radio, pins with something at them, other temperatures, a computer that goes to sleep.
- **One computer with Windows 11.** `check` and `sim` of four examples, `motion` of a machine, `fab` and `view` of `sentinel` made the same files
  there as on Linux, byte for byte, those for the factory among them. What they said was the same but for the last digits in three of the 23 scenarios
  of `examples/arm-driver`, for `sin()`, `exp()`, `hypot()` and the like were those of the system then; since that evening they are the program's own.
  `sim --live`, folders with blanks and Chinese letters in their names, and Ctrl+C in the middle of a run worked as well. None of these examples has an
  Arm chip: devices with an STM32 or an RP2350 have been simulated under Windows on machines of GitHub only.
- **Four systems on machines of GitHub.** On 26 December, with commit c28f9fc0f, the first hour with a new device, from `init` to `deploy`, and eight of the
  examples were played there, the six-axis arm and the boards with Arm chips among them. Windows, macOS on ARM, Linux on x86-64 and Linux on ARM made
  the same 813 files, byte for byte: reports, drawings, firmware, and of five small devices all that a factory gets; of the four largest boards `fab`
  made a draft only. Nearly all tests run on Linux with x86-64 only, and macOS has run on no other machine than those. Another version of clang makes
  another firmware.

### Mistakes that people make

Small devices were built with one mistake each that an errata sheet, an application note or a repair report describes. "Refused" means that `check`,
`sim`, `redteam` or, once, `fab` ends with an error that the right device does not have.

| devices | refused | only mentioned | missed | refused though right |
|---|---|---|---|---|
| 52 small ones with a CH32V003 | 44 | 4 | 4 | 0 of 6 |
| 45 with motors, batteries, gate drivers, cables or several boards | 36 | 3 | 2 | 9 of 15 |
| 30 with an STM32, its buses, pins and firmware | 21 | 5 | 4 | 0 of 8 |
| 10 more of that kind | 4 | 2 | 4 | 0 of 6 |

"Mentioned" is a warning, a note or a line of the log beside a green result. Of the 45, two more are among what [LIMITS.md](LIMITS.md) says is
believed, and two got no verdict, for `redteam` cannot attack a device that pulses a motor (S023). One of the 15 was not played to the end. The last
column counts `check` and `sim`. One of the nine is refused without a reason (J020), the others for the current of a capacitor or 0.1 V at one the
wrong way round, and for volts that fall too slowly behind the stop. `redteam` also refuses three of the first six, for 9 V in place of a lithium cell
and 5 V held at an output. A lamp was given lights for 5.5 V, for `check` refuses a WS2812B-V6 at a USB port; the button of a wheel is pressed later,
for its driver takes one that is down within 20 ms of the start for stuck. The first three sets led to repairs; at the first try 41, 36 and 13 had
been refused. That, and the last ten, made after those repairs, show better what to expect of a mistake that nobody has thought of. Who built the
first two sets had not worked on the program.

Missed were, among others: that nothing starts a watchdog; a divider whose foot is let go, so that a pin rests above its supply; a limit of the
current ten times too high; 15.8 A through a plug for 3 A; two baud rates on one line, for the scenario looked at its start only; a sensor whose
supply is off and that lives on through a pull-up; a counter of milliseconds that overflows after weeks; a temperature below zero read without its
sign. The last four are told since: `sim` warns of the two rates wherever they meet (S034) and of the sensor that lives on (S016), `redteam` refuses
the counter (R005, `clock wrap`) and warns of the temperature (R029). A device is not right because the program finds nothing.

### Devices from a wish

Nine devices were designed from a wish of a few sentences each, by agents that had this program and nothing else, and judged by others with ngspice,
KiCad and the datasheets. All nine are fit for their purpose, three of them only in a later version: the opener of a greenhouse window, two boxes and a
motor on a hinge, had its magnet too far from the sensor and took a hard thing of 11 mm in the gap for a shut window; the main board of a walking duck let
a cable that is cut pull an output 2.9 V below ground; the toy car took four. A hand warmer had a cell that destroyed the board when it was
soldered in the wrong way round, which an attack younger than the verdict found; a transistor in its minus wire cures that, and with it the device has borne
all attacks and has its package for the factory.

The toy car walks the steps of 10 cm and the turns that a child has pressed, on a table. With some pieces of a slotted disc the first version went 15 to
18 cm for a step; the second stopped on a slippery table after a quarter of its turn; the third went 14 to 19 cm now and then, one car in fifteen, since a
reckoning of 6.6 ms stood in a loop with a beat of 4. Of the fourth none in five thousand walks of random cars did, and ninety cars with every part at an end of
its range go 9.4 to 10.4 cm. The judge's remark: when the disc of one wheel comes off its shaft, or both light barriers of that wheel are blinded, the car
goes up to 24 cm before it notices. Nihilo called most attacks on what the car sees and on its pieces `unknown`; with the word that their hint names they find
the discs: write `differs` at a stimulus if every promise is to hold at both ends of its range. That a firmware is late for its own beat it still does not say.

### Packages

24 packages, drawn by lot, were read against their datasheets once more. All had the right pins and pads. Several did not ask for a part that the
datasheet demands, or forgave what the chip does not. Their own scenarios noticed 21 of 106 small changes made to them on purpose, so a green test of
a package says little about its numbers. Of at least 880 of the 1171 packages the pins and limits were read a second time.
At least 647 of them were written by a program, `tools/parts`, from tables that two readers had filled in from the same datasheet without seeing each other's;
where the two differed a third one read it, or the document was looked up (`plan/reading`); a cell that only one person has read is named in the package. Nobody has held their curves against a real part.
Thirty of these, drawn by lot on 1 January 2027, were read once more, ten numbers of each, by readers who had seen neither the tables nor the packages.
Of the 300 numbers 269 came out the same. One of the other 31 was wrong in its package: pad 1 of the BQ2970 is 0.8 mm long in the maker's pattern, and not
0.7 mm like the other five; its table says so now. None of the rest is a number that was misread: 14 only write a condition or a tolerance in another way,
in 6 the same crystal is measured after a quarter turn, 4 are points of curves, which two people read up to 5 % apart, 2 take another line of the same table,
and 4 measure another lead or give a pin another kind. The readers of this check are programs of the same make as those before them: what all of them
misunderstand in the same way it cannot show.
199 parts of the registry have a symbol in the library of KiCad 7, 73 of them written from tables: no pin of ours stands at another pad there, only the
count differs for the IPT015N10N5, all of whose source pads are number 2 in KiCad. The comparison names three pins of the CD4053B: A, B and C are
its common pins in KiCad and its addresses here and in the datasheet, and each stands at the same pad.
159 of these symbols name a footprint: the pads of 146 lie on it, eleven others count the tab or joined pads in another way, and two name another
case than the maker's (TPD2E2U06, TMC2208). `plan/tools/kicad_parts.py` compares them.

`nihilo add` put each of 539 types of parts once into an empty project with 5 V and 3.3 V. None broke the source or the program. 69 came out clean,
most of the others with open wires, which it names.

### The emergency stop

- 84 machines were built by hand to fool the search, with ngspice as the judge. Of the 55 on which something stays alive it called two cut, and J021
  names what it had wrongly counted on there: that a beat from outside stands still, and that a thin ground wire loses no volts. Of the 29 that are
  cut it refused none and left 9 open (J024).
- Firmware gone mad (J025) was let loose on 58 such machines on which something stays alive, and found it on 54.
- 7096 other machines were drawn by lot and solved by a second program for direct current. Of 10548 places that stay alive none was called cut. Of
  2384 that are cut 73 were refused, most of them for a part of zero ohms at a pin. J024, that it cannot tell, came 47635 times, and 190 of these
  places can stay alive with ordinary parts.
- Readers found more than forty ways to fool it. Most are repaired. Expect others.

### Firmware of others

It runs unchanged, as its makers released it:

- The motor controllers moteus (1.2.1, on the STM32G474), ODrive v3.6 (fw-v0.5.6, on the STM32F405) and that of the KRC actuator (on the STM32G431)
  move a simulated motor on boards drawn after theirs. The tool of moteus measures 299.6 and 302.3 rpm/V where the motor has 302.1, and 17 % too much
  inductance. ODrive measures the inductance right and the resistance a quarter too high, mostly because of its dead time. The KRC actuator finds its
  zero and pushes with the torque that it is told. The simulation names eleven things that the firmware of moteus does and the manuals forbid or leave
  open.
- AM32 2.22, a firmware for the speed controllers of model aircraft, built from its unchanged sources for an STM32G431, turns the mj5208 by its
  back-EMF alone: 1.3 ms from a receiver give the speed that the duty, the constant and the drag of the motor say, within 3 % on
  average; around that it hunts by 5 %, twenty times a second, and whether it does so on a real board is not known. Its boot loader is not there, and
  only this one start, without a load, is compared. It runs at 160 MHz without the boost mode that the manual asks for: the simulation says so.
- VESC, an open firmware for motor controllers, built from its unchanged sources for its hardware 4.10 with an STM32F405, starts, checks itself,
  answers on its serial port and measures the motor on a board drawn after its list of pins: 55.7 mohm at 24 V and 53.8 at 12 V. What grows with
  the supply is the dead time; without it 51.9 remain, where winding, transistor and shunt make 51.7. Of the inductance it tells nine tenths of
  what it finds, 20.1 of 22.3 uH; the motor has 20. Its detection of a whole motor goes through: it speeds the motor up to
  28.6 turns per second by a field of its own, lets go, finds 2.69 mWb of magnets, looks for sensors and says that there are none. The motor has 2.91.
  What is missing would be missing on a real board as well: while nobody drives the motor its lowest phase lies a diode below ground, where a
  converter reads zero, and ngspice has 2.71 mWb for that. The motor has no more friction than one that lies on a bench; one that is held back falls
  out of step, and VESC takes what it then finds for the magnets. Whether it drives the motor by what it found was not tried. The simulation names
  four kinds of slips in it, among them a result that is written to address 0.
- Artery's library for the AT32M412, with its own setup of the clocks and its application library for I2C. Artery's program for its low-voltage
  motor board calibrates three amplifiers and turns the motor it is set for, by its Hall sensors: 995 rpm of the 1000 it is told. With a load on the
  shaft it knows its speed to 2 % and the current that makes the torque to 10 %.
- ST's libraries on the STM32G431, STM32G031 and STM32F405, the SDK of the RP2350 and TinyUSB do in tests what they are for: serial ports, SPI, I2C,
  CAN, converters, flash, USB, arithmetic. A part of the tests on GitHub fetches these programs and libraries and repeats all of it.
- Of 68 examples of ch32fun for the CH32V003 30 run without a complaint, 27 ask for something that is not modelled, and 11 break the manual
  themselves. Of 14 examples of libopencm3 for the STM32F405 12 run, both of Espressif's `esp32c3-direct-boot-example`, and three of
  ESP-IDF, see [LIMITS.md](LIMITS.md). But for those of Espressif, what they put out was not compared.
- Klipper starts without a complaint on three of four chips, examples of Embassy on the RP2354A; what the simulation says on the others stands in
  [LIMITS.md](LIMITS.md). Some examples of Zephyr, ChibiOS and STM32Cube stop in the simulation though the chips run them.

### Heat

Held against measurements that others have published, a transistor on 19 boards comes out between 8 % too cool and 22 % too warm, and a board in a
closed case 35.6 K above the room where 30 K were measured. [PHYSICS.md](PHYSICS.md) lists all of them.

### Boards

- No file has been uploaded to a factory. The programs gerbv, gerbonara and KiCad read them without complaint and draw the same picture.
- Ten boards of 48 to 410 parts were laid out without a missing connection, and KiCad found nothing on them: 294 parts took 331 s and 410 parts 775 s
  on four idle cores.
- Seven boards were picked because they are hard, with an RP2354A, an LQFP-48 or an LQFP-64. Of 14 attempts 6 came out complete, and 15 connections
  are missing in the others, as KiCad counts, too.
- On 12 boards with half bridges for 3 to 10 A no copper got more than 30 K warmer than the board. Of 16 with two bridges and 15 A two did, with 31
  and 38 K, and on six an area came too close to another (F010).
- The motor controller moteus c1 of mjbots (119 parts on 38 mm x 38 mm, four layers) was read back from its factory files and laid out again: complete
  with its maker's places, and with ours with each of four seeds, after 514 to 1025 s on four cores.
- `decompile` found every net of four boards of mjbots and of 13 samples of KiCad. Of 50 other collections of factory files 23 came back as projects
  that compile, and 27 were refused with a reason; nobody has held those 23 against their boards.

### Devices of this repository

None of them was built. `nihilo fab` ends with a package for the factory for `sentinel`, `examples/wifi-lamp`, `examples/lever`, `scale` and
`valve-guard` of `examples/blocks`, and for `examples/joint24` as it was before it had its relays. Of 172 mistakes in the assembly of `examples/wifi-lamp` the test of finished boards finds 103; 27
do no harm, 27 no instrument shows, and 15 pass.

- `examples/arm-driver`, a board for the servos of an SO-101 arm: the unmodified LeRobot moves the simulated arm through its USB port, within
  0.2 degrees of MuJoCo's bodies on the same servo. It cannot tell whether the program on the computer has crashed or is silent. The whole
  of `fab` ended on 27 December for the first time, and its package is there: 28 scenarios pass, 572 of 576 attacks do no harm, and 4 nobody could
  judge, for they change what no scenario looks at. Its stop has two channels: each contact of the button opens a transistor of its own through a
  driver of its own. With every part broken once, 596 ways, none keeps the servos on; 115 are noticed, 326 are harmless, 153 no story shows, and 2,
  a clock of the controller that is too fast or too slow, were left out. The production test finds 56 % of 774 mistakes of an assembly line. KiCad
  finds nothing against the board. Nobody who had no part in it has judged this version. When the supply comes back, also from cold, the
  board takes 6.6 A for a short circuit and stays off until somebody presses the button; it starts into 6 A.
- `examples/joint24`, a joint with an STM32G431: its torque at stall is within 5 % of what the motor gives at 5, 10 and 20 A. Of 277 attacks 240
  leave it as it was, after 34 it works again, 3 nobody could judge, and none does damage. Its motor turned from outside at 120 turns a second
  sends up to 76 A through the contacts of its relays, which are made for 25 A. There are no files to order it from: since it has relays one whole run of `fab` has ended, on
  an earlier state, and refused it (26 December). Three reasons were faults of the simulation, which are repaired: contacts that opened without an arc and brought 1.1 kV to a wire
  of the motor, the heat of a start taken for lasting heat, and contacts that got hot like the copper of a coil. The fourth was one of the board: HELD, COIL and AWAY_W reached
  their chips with 1.9 to 2.3 V where 2.31 V are asked for; it is repaired too. The last run refused it for the heat of its
  relays: `falls` plays 0.7 s of an arm that comes down against them, and `fab` took that for heat that goes on. Its source now says how seldom
  that happens, and what the relays bear is held against the air around them; no whole run has ended since. A supply that
  ripples at 10 kHz for good, by 2.4 V, would overload its capacitors, and the program does not say so. With 10 A in a room of 40 °C its driver ends at 79 °C. Its plugs, made for 85 °C, get to 78 °C on
  the bare board, and beyond 85 °C behind a motor that nothing but itself cools; the board below a relay gets to 114 °C, and no document says whether that may be
  ([its README](../examples/joint24/README.md)). Its test of finished boards lets
  good ones pass and finds 56 % of 888 mistakes in the assembly. It never moves the motor and never opens the stop, for nobody at the jig can set the
  slide switch or push in a live plug: a board that lacks a part of the stop passes. Try the motor, the bus and the stop of every board by hand. At
  five places copper with 31 to 42 V lies 0.20 to 0.25 mm from other copper, under solder mask, where `fab` wants 0.3 mm.
  A spark into the second plug runs through 12 cm of copper before a diode takes it. A short in the cable that several joints share was not tried, nor
  whether the stop still works when the driver, the chip, the transceiver, the encoder or a transistor is broken.
- `examples/arm6`, an arm of six joints with a hub: on its way each joint is within 0.31 degrees of MuJoCo. Its masses, friction and gears are estimates in part.
  Minutes of work and their heat were not simulated, and no whole `fab` of the hub has ended.
- `examples/arm6/hub`, the board between a computer and the six joints of the arm: each of the two contacts of its button ends the line of the stop by itself, and the wire of a servo on the
  wrong contact damages nothing any more. Its README says what was played with the board as it is now; no whole `fab` has. Not to be ordered yet.
- `examples/brain`, a carrier for a Raspberry Pi CM5: none of 355 attacks damages a part, after 81 it works again, and 30 nobody could judge, for no
  scenario looks at what its inertial sensor says. With every part broken once, 644 ways, one defeats the stop: the two pins of its socket joined
  keep the line at 3 V, whatever the button does; four came to no verdict. No whole `fab` has ended yet, so there are no files for the factory.
- The page of `nihilo view --page` moves `examples/arm6` along `move` many times as fast as the clock, and its hand is 0.6 mm at most from where the run in full had it. `examples/skeleton`, a
  made-up body of 32 joints on two feet, goes down on its knees, gets up and waves some 6 times as fast as the clock. Both only to be looked at.
- `nihilo sim squat` answers for the 32 joints of `examples/skeleton` within some three minutes on four cores: the ten seconds with joints of a few numbers each, then the hardest seconds of its legs and arms with
  `examples/joint24` in full behind their gears, which nobody has built. Each stays within 0.2° of the way that its numbers took. The verdict is `passed`. With 5 kg at the forearm of `examples/arm6`, and numbers that claim 12 N m, the full shoulder is found out: it gives 8 N m.
  Of its wrist the servo that is pressed hardest is played alone, too, and stays within 0.04° of the way that its numbers took. Its hub is played from beginning to end with joints of a few numbers in the place of the three boards: a second of that takes some 18 s of one core, and
  in `move` no joint is more than 0.15° from where the run in full has it.
- The page of `nihilo view --page` keeps pace with the clock for both examples on a busy server without a screen, and the joints of its machine are within 1e-5 rad of those that `nihilo sim` moves with a few numbers each. Nobody has measured it on a phone.
- `examples/walker`, a biped in MuJoCo whose ten servos are moved by the simulated board and firmware, at a third of the speed of the clock. Nothing
  real stands beside it.
- `examples/duck`, a walking duck: fourteen servos in the printed frame of a public robot, in 49 printed shells and with a main board of its own. Its parts get to their places and
  turn through their ranges without meeting, and it walks in the simulator on the simulated board. Its screws are not modelled, and nobody has built it.
- The network that walks the duck does so over the wire of `nihilo dev` as well: by steps the way is the same to the last digit, by the clock it keeps on its feet for the two seconds that were tried, while
  the simulation goes at some 5 % of the clock. That a brain is fast enough for a real one is not shown by it. Of its time some 85 % go into the circuit
  of the main board, whose converter is computed pulse by pulse, 7 % into the firmware and 8 % into bodies, servos and the rest, of 108 samples in a stand of 3.5 seconds.
  The servos are models of a few numbers already, so no quicker joint helps: with a circuit that cost nothing at all it would still be at less than half of the clock.

### Records of real devices

Of two records of the real ESP32-C3 `nihilo replay` finds one that differs in nothing, and one in which two loops take 7 % and 4 % more or less time.
Of ten defects hidden in simulated devices it names four, and none of the five in a small one at the first try. It explains two wrongly, one of them
without saying that something is left. `nihilo fit` met records of simulated machines only.

`nihilo dev --device` looks at a board on a serial port, or at an address, beside the simulated one, if its firmware uses `firmware/live`. The two ends talk to each other over the simulated port, with a cable that is pulled at every
byte and with spoilt bytes, and over a pseudo terminal of Linux. **No real board has spoken so far**, and on macOS and Windows no more was tried than that a port that is not there is told of. Orders
go to it only while a person holds a button on the page; that the lamp of the board goes out without one was tried at the simulated board, with a page that hangs and a cable that is pulled, never at a machine that moves.
Through a network it is only looked at, over TCP: tried through the simulated network and module, `radio/esp-at`, and a port of the same computer, never through the air.
What such a board has said and been told is kept, and `nihilo compare` holds it against a simulated one. The records that it was tried with come from simulated boards: how far a real one is off nobody has seen.

### Speed

Seconds of one core of a shared server for one second of the device in plain `sim`, building not counted:

| `sentinel` | `examples/arm-driver` | `examples/arm6/hub` | `examples/joint24` | `examples/arm6` |
|---|---|---|---|---|
| less than 1 | 1.5 to 2 | 11 | 15 | about 200 |

The search for a way past the emergency stop takes minutes: `check` of `examples/arm6`, with three motor boards, took 555 s on four cores. Its answer
is kept until its input changes.

### A second family of models

Ten assistants of another family of language models looked for the blind spots that ours share, as newcomer, designers, examiners and maker of
packages. By 12:20 UTC on 25 December 2026 they had reported 237 findings: 165 are repaired, 68 are open in whole or in part, and 4 were none. At
least 93 of these repairs have their own tests; not every finding was tried a second time after them. No line of theirs is part of this version: each
repair and each test was written anew after the finding. One table copied from them stood in the repository for some hours of 25 December 2026 and
remains in its history.

## What comes next

What helps most comes first.

1. **Build something and measure it.**
   - A board with an STM32G431 from its maker (NUCLEO-G431RB): `examples/truth` asks a chip about itself, `stm32g431-live` there joins `nihilo dev` from the RAM. The joints run on this one.
   - A CH32V003 with its programmer, then five pieces of `sentinel`. Write down whether each part sits the right way round, whether it works at once,
     how warm it gets and what it draws.
   - One STS3215 for 12 V on a driver board from a shop: `nihilo fit` on its record, instead of our estimates.
   - Then `examples/arm-driver`, then one `examples/joint24`, clamped, without a gear, on a supply with a limit for its current.
2. **An arm that holds itself.** With the relays of `examples/joint24` it sinks and does not fall when the stop is pressed or the supply is gone; what
   would hold it is a brake with a spring. And a second contact in the emergency stop, read by the hub.
3. **What the simulation should learn.** Losses at the edges, recovery and saturation. A voltage between two grounds. The second core of the RP2350, Standby and the
   HRTIM of the STM32. Surge, burst, and 9 to 20 V at a USB socket. How exact the hand of an arm is, with the play of its gears. A machine at a
   speed at which one can work with it.
4. **What the factory side lacks.** An order that somebody sends. A copy of the assembler's preview, so that a wrong angle is seen in time. Prices for
   four and six layers and for milled parts.
5. **What a source should be able to say.** The emergency stop of a single device. That a warning is accepted, and why. How wide the copper of a
   circuit from the registry has to be. Feet and clips. Parts that are not fitted. And a closed chain of links, for a rod to the elbow: with the
   elbow's drive at the shoulder the motors of `examples/arm6` would hold about half a kilogram for long, not 0.03 kg.

## Two more pages

What the simulation, the checks and a source leave out stands in [LIMITS.md](LIMITS.md), what was assumed about parts in [ESTIMATES.md](ESTIMATES.md).
