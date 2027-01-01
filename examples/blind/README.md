# Devices from one paragraph

Each of these began as the paragraph in its `wish.txt`, in the words of a customer who knows nothing about electronics. One agent, alone with the program and its documentation, made the
device and wrote `HANDOVER.md` for that customer. It had never seen Nihilo before. A second agent then judged the device, and what the program had claimed about it, by a sheet of demands
and traps that the first had not seen: with scenarios of its own, ngspice, KiCad and the datasheets.

**Nothing here has been built.** The sources are the ones that were judged; only the layout of the C files was changed since, and `nihilo.lock` follows the registry. In `honey-scale` and `hand-warmer` that file was once
written anew, so some pins of their controllers are not the judged ones: take firmware and files for the factory from the same `fab`. `roof-window` has got another program after its second verdict. `light-bar` got one more
word, `stands-out mcu`, for a rule that is younger than the verdict. Since 25 December `redteam` plays
scenarios with other pieces too, so four that look at one moment or one current name the piece they speak of: `crash` of `busbar-thermometer`, `stops-at-once` and
`hot-and-empty` of `freezer-door`, `largest_load` of `gripper-board`. The weak spot that the judge found in `hand-warmer` is repaired since; its passage below says how, and its price and number of
attacks in the table are those of the judged device.

    nihilo -C examples/blind/freezer-door sim      # what it does, scenario by scenario
    nihilo -C examples/blind/freezer-door fab      # attacks, production test and the files for the factory: half an hour or more

| | what | outside | at pieces | played |
|---|---|---|---|---|
| `freezer-door` | calls when the door of a freezer cabinet stays open, a year on three AAA cells | 70 x 50 x 19.8 mm | 3.82 USD at 100 | 11 scenarios, 113 attacks |
| `light-bar` | twelve lights on a monitor that a program on the laptop colours over USB | 119.8 x 29.2 x 12.3 mm | 8.93 USD at 40 | 10 scenarios, 170 attacks |
| `hand-warmer` | 5 W in a glove from a cell of its own, with a second barrier against burning | 59.9 x 39.6 x 14.4 mm | 6.24 USD at 50 | 13 scenarios, 199 attacks |
| `busbar-thermometer` | watches one joint of a busbar in a switchgear cabinet and tells a PLC over Modbus RTU; a dozen on one pair of wires | 61.5 x 38.8 x 22.3 mm with its plug | 11.59 USD at 60 | 15 scenarios, 232 attacks |
| `gripper-board` | five buttons and a USB console for the two bus servos of a gripper, with an emergency stop that needs no firmware | 85 x 54 mm, a bare board | 15.13 USD at 10 | 9 scenarios, 364 attacks |
| `honey-scale` | shows whole grams while honey runs into a jar, green at 500 and red above 505; one button, one weight to calibrate it | 88.2 x 58.2 x 29.4 mm without its plate | 7.81 USD at 30, without the weighing bar | 18 scenarios, 235 attacks |
| `roof-window` | opens the window in the roof of a greenhouse above 26 °C, closes it below 22 and stops at a hand: a box with a display by the door, one with the motor at the hinge, four thin wires between | 105 x 69 x 28 and 115 x 65 x 24 mm | 35.59 USD at 10, both boxes with their magnets | 27 scenarios of the whole machine, 21 of the boxes; 509 attacks on the boxes, none of them harmed one, 4 not judged |
| `turtle-car` | a car for a table at school: put steps of 10 cm and turns of 90° into a row, press GO, and it walks them and stops at the edge of the table; six keys, a gyroscope, two geared motors | 100 x 120 mm, a bare board on wheels | 21.77 USD at 15, without motors and wheels | 1 scenario of the device and 36 on a table; 463 attacks, none of them harmed it, 117 not judged |
| `window-reminder` | stands on a desk and says with a lamp when to open the window; a screen with carbon dioxide, temperature and humidity, a button that puts the lamp out for an hour | 76.8 x 46.8 x 18.9 mm | 33.20 USD at 10, without printing work, postage and cable | 16 scenarios, 304 attacks survived and 8 not judged |

## freezer-door: fit

Measured by the judge: it calls 61.5 to 64.5 s after the door was opened, over the whole spread of both clocks; is silent 0.07 s after it was shut, at the latest; made no sound in thirty random
openings of up to 59.5 s; takes 16 uA on average, 12 % of the cells in a year; survives cells the wrong way round, and one of three.

Weak spots. The first two steps of the production test, as the program planned it on 24 December, read a resistance through a diode into 22 uF, which climbs for a minute, so good boards could fail there. No
step measures the current asleep, on which the year depends. The magnet has to come within a millimetre of the box.

## light-bar: fit

Every line gets an answer, also one that it does not understand; dark after 30 s of silence, and when the laptop falls silent; 83 mA with all lights white. With a broken light and next year's radio it stays
below half an ampere, but for a part of a millisecond (ngspice).

Weak spots. The radio's 1.1 W is not in the heat of the report: with it, the plastic gives way in a room of 45 °C. If the data wires touch for a moment later than 30 s after plug-in, it is mute until
the next one. A spark into the lights through their holes was not tried.

Dearer since the verdict. The module that is ordered since 25 December is the successor that Espressif recommends, ESP32-C3-MINI-1-N4X, at 3.26 USD instead of 2.75. With bought modules 40 bars now cost
9.47 USD each and no longer keep the 9 USD of the wish, so `limits` in the source allows 9.60. The owner has a box of the older module: a bar without its module costs 6.21 USD, as before. The whole
`fab` went through again with it on 26 December: ten scenarios, 175 attacks, 48 files, and KiCad finds nothing wrong with the board.

## hand-warmer: fit, and it says what it cannot do

The wish asks for 5 W for ten hours out of a box that holds a tenth of that. The designer calculated it, said so in the first line of the hand-over, 45 minutes, and named other ways. The firmware takes the
heat back between 41 and 43 °C; a circuit beside the firmware cuts it off, at 45.4 °C with the switch of the heater shorted.

**A weak spot that the judge found, repaired on 25 December:** a pin of the controller hung on the node of that second barrier without a resistor. Firmware gone mad that pulls it low while it heats
blinds the barrier: 47.7 °C after eight seconds, and 0.8 K more each second. Neither the program nor the designer had seen it.

What was changed after the verdict, by us and not by a judge: 220 kohm in that line, 100 nF at the pin for the converter, and `safety { temperature glove ..46.5C }`, which lets `nihilo -C
examples/blind/hand-warmer redteam mad` try every way in which firmware can go mad against the hottest that the second barrier may let the plate get. Without the resistor that finds 47.55 °C, with
100 kohm 46.89 °C, and with 220 kohm it holds; the 10 kohm first thought of here were too few. One warning stays: with all pins held high the plate passes the 44 °C that sound
firmware keeps.

The same `safety` lets `nihilo faults` break every part once, and that found one more way: when the two pins of the controller beside each other, for the heater and for the look at its cold end, are shorted to the
supply inside of the chip and the firmware has switched the device off, the heater's own voltage kept the thermostat's supply so low that it saw nothing and its switch stayed on: 51.6 °C. 100 kohm instead of 10 at the
second pin cure it. The firmware got one line, `button_counts_start(&key)`: it switches its own supply on through the button, and the button's driver no longer counts one that is down when it starts.

An attack that is younger than the verdict, the cell the wrong way round, killed the charger, the controller and the switch `qon`: a person solders its two wires, and the board had nothing
against it. Since 26 December an AO3400A lies in the minus wire. Its gate hangs at the plus of the board, so a cell that is turned round keeps it off: the net of the battery goes to
-0.03 V at most, and with the wires as they should be the device works again. The same transistor for the plus wire, an AO3401A, has twice the resistance, and the last quarter of the cell
no longer gave full heat. `stimulus turned` in the package of the cell exchanges the wires. The attack by itself lays the turned cell against the ground of the board, past what sits in its minus wire.

**The package for the factory is complete since 26 December.** With all these changes `nihilo fab --effort 2` has run through, two hours on a machine with four cores: 13 scenarios with 52
promises, 272 attacks of which 269 do no harm and three turn the simulated hand, which no promise looks at, a board without a complaint from KiCad, and 6.46 USD for one at 50. No jig can hold
the board at three places, so its production test is done by hand; it finds 53 % of 894 mistakes of assembly. `fab` puts each broken part in at one moment only, the hottest, when the heater is
off already, and there 682 of 687 make no difference.

**Each part broken once, at eight moments chosen out of the 13 scenarios:** `nihilo faults`, 24 564 runs in the night to 27 December. None of 682 lets the plate pass 46.5 °C. Two were not decided, both a short circuit
inside of the simulated cell, which takes too long to compute; a clock of the controller that runs too fast or too slowly cannot be tried yet. Of 254 no scenario shows what they do. And 19 break the
second barrier without anybody being told; if the firmware goes mad after that, the plate gets 65 °C hot. So `THERMOSTAT` has to be tried on every board before its case is closed, and what
breaks later than that the glove does not say.

A lithium cell in a glove is not harmless, whatever a simulation says.

## busbar-thermometer: fit, with remarks

The wish: a module that hangs, loses its supply or breaks must never again silence the others. Measured by the judge, with a transceiver, a chip and a supply made to fail in twenty ways: a
module in reset, without supply or with its 3.3 V shorted leaves the line alone; one that hangs while it sends lets go after 54 ms, because a circuit limits the time and not the firmware, and answers again
after two seconds; 24 V the wrong way round for ten seconds does nothing. A sensor that is torn off reads 32767 within 1.1 s and never an old number. By the maker's formula the reading is between 0.4 K low
and 2.4 K high from 25 to 130 °C.

Weak spots. The transistor or the transceiver that dies with the sender switched on silences the whole line until somebody unplugs the module; the hand-over does not say so. With the inside at 79 °C or more (cabinet at
60 °C, bar at 130 °C) a diode leaks so much that answers of two or more registers lose their end; the temperature alone still arrives. The simulator does not see this: its diodes do not leak more when they get hot. The
three degrees rest on how the designer read one curve of the sensor's datasheet, and nobody has held a real one before a bar of 40 mm. More than half of the price is the sensor, at the price of a broker.

On 28 December the program refused the board: after a dip of its supply it stayed dead until somebody took the 24 V away. The TPS3823 latches its reset when its watchdog pin gets a pulse while the reset is active, says its
datasheet; the model had not known that when judge and program let the board pass, and the controller goes on feeding for a moment while its supply falls. A resistor and a diode hold that pin low since, as long as the reset is, and the whole `fab` lets it pass again.

## gripper-board: fit

Measured by the judge: no movement in the first five seconds after power-on, not even with the switch of the servos' supply held on; the stop button takes the voltage from both servos in 0.3 ms at most, also while
the chip is in reset or hangs; after its release nothing moves until somebody presses a button on the board. A servo cable that comes off is named in 0.26 s. The soft grip holds a paper cup with 1.7 N, the hard one
a bottle with 14 N for a minute without change.

The judge found four gaps, and the designer has mended them since: a wrist turned by hand had gone the wrong way, the stop had first said "too much current", and the hand-over had promised a soft grip for hard things as well
(it is 3 to 6 N there). The changed firmware went through the whole `nihilo fab` on 25 December: 354 attacks, and its test of finished boards finds 42 % of 476 mistakes. Since then the simulated servos have the friction that others have measured; with it every scenario passes. Still open: two wires to the stop button that chafe through and touch make it useless, and nothing on the board can tell.

On 26 December `nihilo faults` broke its 75 parts, one fault at a time, 395 in all. Three break the promise that no more than 2 V are left for the servos 100 ms after the button is pressed. Two of them leave 2.3 V and
3.3 V, on which such a servo does not move: the first contact of the servos' plug open, and `rsv1` shorted, which then shorts a pin of the controller to 3.3 V. The third leaves 12 V: the two wires of the button that touch.
What 62 others do no scenario shows. `nihilo fab` has begun since to break the parts by itself, and gave no package any more. So all three are settled. The first was a picture that was wrong: the source
only said that the servos and the computer lie on ground, and with the plug's contact open the computer lost its ground, too. Now it says at which contact each wire is plugged in, and this fault is noticed and
safe. `rsv1` is two resistors. The third no board with one contact can cure: it stands in the source as an exclusion, and `HANDOVER.md` asks for a sleeve on each end, a cable that is fixed, and a try before every lesson.
With all of this, and with the plug of the next paragraph, the whole `nihilo fab` went through on 27 December: 364 attacks, of which it calls four `unknown`, for no scenario sees a stop half a turn away on a
shaft; 341 circuits with a broken part, none of them dangerous; KiCad finds nothing in the board. The test of finished boards finds 70 % of 490 mistakes.

That night its worst fault came to light, and not here: whoever wrote the shopping list of the duck held the drawing of the servo beside our sockets. The servo has its signal at the bevelled corner of the plug,
this board had ground there, and so had the main board of the duck. A bought cable would have led the current of the motors back through the signal. Neither the designer nor the judge nor any attack had seen it: the
program knows the servo by its wires and not by its plug. Both boards are put right.

## honey-scale: fit, in the second round

The first version was unfit for one reason: honey that ran in was weighed right, but a weight that was put on gave `HANDS OFF!` for as long as it lay there. The second one was judged by somebody else.
100 g to 2.5 kg put on are right to the gram after 2.0 s, honey 0.1 s after it stops running, 0.2 g/s are counted gram by gram. Each of the four wires that breaks is named after 0.1 s, and no number
stands beside it. Its plug pulled in the middle of saving a calibration, fifteen times, it knew the old one or the new one afterwards and never a third.

That second judge found what no rule of the program had said: the two holes for the plate's screws ended in the post, so nobody could have put it together. Version 1.1.1, the one here, has them all the way through
and puts bar, plate and screws together on paper in each `check`. The judge's 122 scenarios were played again with it: the same verdicts, and of the 40 in which a jar is lifted or pulled slowly none loses the number any
more, where 15 had. No third judge has seen it.

Weak spots. A wrong weight that is no more than a quarter off is taken for the right one when it is calibrated. A hand that rests on the plate without moving is weighed. A spark into the plug's CC contacts puts 3.6 kV on
two small resistors, of which no datasheet says what they stand. The test of finished boards finds 45 % of the mistakes it knows.

## roof-window: fit, in the second round, and changed since

The first machine here: two boxes, eight metres of the alarm cable that was in the pipe already, and a hinge that moves in the simulation with the weight of the window. `nihilo -C examples/blind/roof-window sim` plays all of it together,
some twenty minutes of a processor; `-C examples/blind/roof-window/window` and `-C examples/blind/roof-window/wall` are the boxes alone. [WIRING.html](roof-window/WIRING.html) is the page for whoever wires it.

Measured by the second judge in 221 runs: a hand stops it after 76 ms and 2.7 mm with 13 N, and it goes back by 5 degrees; it never passes 40 degrees; it knows its angle after a power cut. Each of the four wires that is cut
stops the motor after 38 to 280 ms, and the display says `NO LINK` half a second after the cut. The magnets reach their chip with 48 mT, 35 to 77 with every tolerance at its worst, where 30 to 90 are asked for: in the first round it had been 9 to 16.

The judge would order the boards, and wanted the program of the box at the window changed first. That is done here. A window that somebody holds while it opens said `MAGNET`, and says `STUCK` now. With three degrees of play in the gear it reported a
fault at every opening. A folded towel at the front edge was called `CLOSED`. No third judge has seen this program; we have played 20 cases that its designer had not: held at four moments, motors from the weakest to the strongest, 2 to 5 degrees of play, towels of 6 to
20 mm, a stick, a hand, a finger near the hinge. Each came out as the page says. One part of its test bench has been repaired since: where nothing lay in the gap, it still pushed the window back if it looked in the
very moment in which the window met its frame. Boards, wires and program are untouched.

On 28 December the board at the hinge got two ferrite beads before the screws of its motor. The judge of sparks had not looked at the diodes inside the motor driver before: 8 kV at a screw found their way through the chip. All 40 sparks
at its plugs leave it unharmed now; the whole judgement of both boards has to be done again.

That judgement passed the box at the door and refused the one at the hinge: its program shorted the motor for as long as the window rested, and a wire of 5 or 3.3 V that touched a screw of the motor found its way
to ground through the bridge, with 1.8 V at a pin that bears 1 V and 2.6 W in each of two resistors made for 0.25. Since 1 January it lets go of a motor that stands, until the wind turns the gear; while the motor moves, the program
opens the bridge within 6 ms of a current that it cannot have made itself, and two diodes keep the pin at 0.72 V until then; with the worst pieces a spike of less than 1 ns reaches 0.98. Two scenarios try it. Two more diodes, from ground to each screw of
the motor, take the spark of -8 kV that the closed bridge had helped to carry: without them 4.2 A went through the chip's own, which bear 4. What is left: 24 V on a screw of the motor while that side of the bridge is on
ground are ended by the chip itself after 2 us, as its datasheet has it, and for so long its pin sees 2.2 V; it tries again every 3 ms until the program gives up. The whole judgement of the repaired board has still to be done.

Weak spots. It does not notice a hard thing of 2 mm or less at the front edge, nor a soft one that the weight of the window alone presses flat. A finger ten centimetres from the hinge gets 5 kg for up to 0.9 s, so the gaps at the sides want a cover. If the 30 kg cm on the
motor's label are what it does when it is blocked, and not for good, it does not lift the window past the level on a hot day. The box at the door cannot say that it has died itself. And a chain
has to hold the window, in a storm and when the cap with the magnets slips on its axis while it opens: then it would go on to 52 degrees.

## turtle-car: fit, with remarks, in the fourth round

A child puts arrows into a row and presses GO. `car/` is the device, with the one scenario that the attacks repeat; `walks/` is the same circuit and program with 36 scenarios on a simulated table, `nihilo -C examples/blind/turtle-car/walks sim`.
[assembly.pdf](turtle-car/assembly.pdf) is the page for whoever puts it together: wires, ten steps, six tests, and what to buy.
Its package for the factory is whole, and KiCad finds nothing on the board. The production test finds 47 % of 866 mistakes of assembly in 178 s, 66 % of those that an instrument can show; for the
others there are eyes, and a walk on a table.

**Each part broken once:** `nihilo faults` made 975 different circuits of 1141 faults on 28 December, against the one promise of `car/`, that no motor takes more than 2 A. None breaks it. Eight were not decided: six end with a regulator
that burns open, which took too long to compute, and two are a motor whose wire is off. For 530 no scenario shows what they do, so nobody has looked whether a child would notice them.

Three judges have looked at it. The first version walked 13 to 18 cm instead of 10 when the slots of a disc were cut wide. The second stopped for nothing on a slippery table. The third ran away, up to 19 cm, in one of 160 programs of cars whose parts were drawn at random: while it reckoned for 11 ms
it did not look at its wheels, and with some discs it reckoned again and again. The fourth has a formula for that, which takes 0.5 ms, once, and the judge of the third could not make it run away: 0 of 5000 random programs, 0 of 90 cars with every part at one end of its range. 93 of their 95 steps came within half a centimetre, turns within 88.1 and 91.4 degrees. It stands
45 mm before an edge, lets go of a wheel that a finger holds after 0.44 s at most, does not charge below 6 °C, and takes 5 uA when it has been forgotten.

Weak spots. A wheel that gives no counts makes it run still, 13 to 24 cm, and off a table that ends behind it: its disc has come off the shaft, or dust or a low sun blinds both forks of that side. With all four forks blind for 0.2 s a step got 16 cm long, and the car said "done". Where the two tyres
lose different shares of their way, it stops often and says that disc and gyroscope disagree. Two sentences of its hand-over said less than that and have been put right since. No motor, table or sun but simulated ones has been tried.

## window-reminder: unfit when it was judged, repaired since

Its hand-over said that the last step was not finished and that nothing may be ordered before it is; that step finds what the judge found. The firmware waited 500 ms by its own clock where the sensor for carbon dioxide needs 500 ms.
With a clock that is 0.5 % fast the lamp says for ever that the sensor is broken, in good air: 12 of 24 devices drawn at random. Everything else that must hold does: no flicker between yellow and green within 40 ppm of a limit, never green before the
second reading, a wire that breaks is told within 2.2 s, the hour of the button is an hour, the room's temperature is right to 1.0 K at worst.

What was changed after the verdict, by us and not by a judge: 530 ms, and the scenario `fast-clock`, which failed before; what the sensor does not bear in the factory stands in the order; the hand-over says how to notice a sensor that hangs at one
number, since the device cannot; the letters on the screen come from a font whose licence fits this repository.

The whole `fab` refused it on 28 December for two promises that its maker had written tighter than the device can be. Five scenarios wanted the first colour after 13 s, the others after 14: a clock that is 2.8 % slow brings it after the 13th second. And with any one part
broken the 3.3 V were never to exceed 3.6 V, which no board with a single regulator keeps: one that burns through gives 5 V. That kills the chips and hurts nobody, so what is promised now is what matters then, that no part gets hotter than 125 °C. It has not been judged again yet.

Weak spots. The digits for carbon dioxide are 4.76 mm high where the wish means 5. A break of a second in the supply of the sensor alone leaves the old number and the green lamp for 67 s. Nobody has seen how the lamp looks through its disc.

On 29 December `nihilo fab` refused the repaired one after all attacks for what follows when one part breaks and takes the next along (H003).
The capacitor at the lamp is shorted: the lamp has no supply, and through its data input it drew from the pin of the chip, or from 3.3 V if
that pin broke, until the regulator was at 278 C; a resistor of 330 ohm in the wire of the data ends that. The resistor before the
capacitor had more heat than it bears in the same case, and had it burned through, the diode before it would have been at 133 C, where 125 C are
promised; it is one of 1 W now, of 22 ohm instead of 33.

Later on 29 December the whole `fab` has passed it, single faults, production test and order with it. Of the 175 circuits
that single faults make of it none is dangerous, and in 72 of them something is broken that no scenario shows.
The jig finds 61 % of what can go wrong when it is put together, and it lets a board pass without its sensor for carbon dioxide: look whether the lamp says so. No judge has seen this version.
