# Devices from one paragraph

Each of these began as the paragraph in its `wish.txt`, in the words of a customer who knows nothing about electronics. One agent, alone with the program and its documentation, made the
device and wrote `HANDOVER.md` for that customer. It had never seen Nihilo before. A second agent then judged the device, and what the program had claimed about it, by a sheet of demands
and traps that the first had not seen: with scenarios of its own, ngspice, KiCad and the datasheets.

**Nothing here has been built.** The sources are the ones that were judged; only the layout of the C files was changed since, and `nihilo.lock` follows the registry. `light-bar` got one more
word, `stands-out mcu`, for a rule that is younger than the verdict. The weak spot that the judge found in `hand-warmer` is repaired since; its passage below says how, and its price and number of
attacks in the table are those of the judged device.

    nihilo -C examples/blind/freezer-door sim      # what it does, scenario by scenario
    nihilo -C examples/blind/freezer-door fab      # attacks, production test and the files for the factory: half an hour or more

| | what | outside | at pieces | played |
|---|---|---|---|---|
| `freezer-door` | calls when the door of a freezer cabinet stays open, a year on three AAA cells | 70 x 50 x 19.8 mm | 3.82 USD at 100 | 11 scenarios, 113 attacks |
| `light-bar` | twelve lights on a monitor that a program on the laptop colours over USB | 119.8 x 29.2 x 12.3 mm | 8.93 USD at 40 | 10 scenarios, 170 attacks |
| `hand-warmer` | 5 W in a glove from a cell of its own, with a second barrier against burning | 59.9 x 39.6 x 14.4 mm | 6.24 USD at 50 | 13 scenarios, 199 attacks |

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

A lithium cell in a glove is not harmless, whatever a simulation says.
