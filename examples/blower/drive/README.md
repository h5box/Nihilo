# The drive of the hand blower

A round board of 28.2 x 24 mm that stands right behind the motor in the hub. It turns a motor 2306 with a fan of 52 mm without a
sensor, from three cells, at the speed that the handle asks for. On the side of the tail cone six transistors and three shunts, on
the side of the motor the gate driver, the controller, a small converter for 3.3 V and the capacitors of the bridge.

    nihilo check
    nihilo sim starts            # one scenario; they are slow, for they play every current of the motor
    test/control.c, test/heat.c  # many motors in seconds, and minutes of heat; each says at its top how to run it
    nihilo fab --draft           # the board, with pictures

## Before anybody orders or connects anything

- **No compressed air into the inlet or the outlet**, not to clean it either: it turns the wheel faster than it may ever turn, and nothing here can hold it.
- **Nobody has built it.** All of it is computed. What is a guess stands below, and the motor and the air are the largest part of it.
- **The fan needs its guard** before the motor gets a supply for the first time. It may start as soon as the wires of the handle say
  so, and at 26 400 turns a minute the tips of the blades go 72 m/s.
- **Which way it turns** nobody knows before it has turned: the three wires of the motor bear no names. If air comes out at the wrong end two
  of the three change places at the holes A, B and C.
- **It does not brake.** A stop, a fault or a handle that falls silent switches all six transistors off, and the air stops the fan: some
  seconds from full speed.
- The supply is 9 V to 12.6 V. The capacitors bear 25 V, the transistors 30 V, the converter 36 V. **There is nothing against a supply the
  wrong way round**: the diodes of the transistors then short it, and only the switch of the handle ends that.
- Switched on again while the fan still turns at full speed, with full cells, the board lifts its own supply to some 15 V for a moment. All parts
  bear that.
- The two thick wires and the five thin ones are soldered into holes. Pin 1 of the five has a square pad.

## Wires

| | |
|---|---|
| + and - | 9 to 12.6 V from the handle, which switches them off when the blower is off. Up to 18 A for a second, 12 A for good |
| 1 `GND`, 2 `CMD`, 3 `TELL` | a serial line, 3.3 V, 115200 baud, 8N1 |
| 4 `HOLD` | high, through 10 kohm in the handle: the transistors may work. Low: the gate driver sleeps and all six are off, whatever the program does. With a wire that is broken as well, unless the program has gone mad and drives its pin high |
| 5 `V3V3` | tells the handle that this board is awake |
| A, B, C | the motor |

`v 12000` asks for a speed in turns a minute, at least every 250 ms; `v 0` stops and ends an error. What is asked for is brought between
3000 and 26 400, and `v 30000` means as fast as it may. Every 50 ms the board says `s 11987 a 2.31 v 11.42 t 41 e 0 m 87`: turns a
minute, amperes out of the pack, volts, degrees at the transistors, error, and degrees of the motor by counting. Whoever reads it skips letters
that he does not know.

| `e` | | what it does |
|---|---|---|
| 1 | too much current: 42 A in the motor, or the gate driver has seen 0.13 V across a transistor for 4 us, which is a short circuit | off until `v 0` |
| 2 | something holds the fan | three tries within a second, then off until `v 0` |
| 3 | 105 C at the transistors; from 90 C on it takes less | off until `v 0` |
| 4 | the cells are empty, 8.8 V without a load, or the supply has gone; from 9.6 V down it takes less | the same |
| 5 | the rotor is not where it should be, over and over | three tries, then off |
| 6 | something else turns the fan: more than 28 000 turns a minute for 20 ms, or the motor gives more than 1 A back to the cells for 20 ms and does not get slower by it | off until `v 0` |
| 7 | the three currents of the motor do not add up to nothing, by 2.5 A for some milliseconds: an upper transistor is broken | off until `v 0` |

## When a transistor breaks

A transistor that dies can be left with an ohm or so between its ends, and the cells would feed that for minutes. It is lost in any case; what follows
is there so that nothing around it burns. Who lets go first, and when:

| what is left | heat in it | of an upper transistor | of a lower transistor |
|---|---|---|---|
| nothing, a short circuit | | the gate driver, 4 us, `e 1` | the same |
| 0.3 ohm | 67 to 242 W | the drive, 1 ms, `e 7` or `e 1` | with cells of 9.6 V the drive, 0.1 s, `e 4`; else the handle, about 1 s |
| 1 ohm | 39 to 76 W | the drive, 2 to 3 ms, `e 7` | the handle, about 1 s |
| 3 ohm | 13 to 26 W | the drive, 7 to 16 ms, `e 7` | **nobody** |

The watts and the times of the drive come from `test/control.c`: five speeds, each at 9.6, 11.1 and 12.6 V. The 4 us are what the gate driver is set to.

- **An upper one** sends its current down through the shunt just when the drive looks, so the three currents no longer add up to nothing. The drive
  lets go when their sum, smoothed over 10 ms, is more than 2.5 A. A sound board stays below 2.4 A, by the data sheets of amplifiers and shunts and an
  estimate of 80 K that the board gets warmer in a run. A start with such a transistor ends within 12 ms, before the fan moves.
- **A lower one** leads only while the drive cannot look. `a` goes on saying what it said of a sound board, and the handle opens its switch when the cells
  give 3 A more than that, four times in a row, 250 ms apart. What it reads is a mean of 250 ms that may be as old again: by hand 0.8 to 1.4 s from the
  break on.
- **3 ohm in a lower one** make 1.4 to 2.1 A more, too close to what a sound board may be off.

**The thermistor is no net for that.** 55 W, as with 1 ohm, bring a transistor of this size past 220 C within 0.1 s. The thermistor gets to its 105 C after
1 s if the broken one is beside it, and after 13 to 17 s if it is at the other side of the board. With 18 W, as with 3 ohm, that takes 3 s, or 25 to
42 s, and the transistor passes 220 C after about 1 s. **So the second until the handle opens is enough for the solder under it to melt.** All of this
is an estimate, reckoned from the finished copper in steps of 0.5 mm and not by nihilo; the same reckoning gives 15 to 17 K/W after ten seconds, and
the data sheet of the AON6512 says 17 at the most, on a board of its own.

## What must never happen

`safety` in `hw/main.nhl` says it. `nihilo redteam mad` puts a program in the place of ours that holds the pins of the controller in 57 ways, through all scenarios in which the world outside is well.

| | who sees to it |
|---|---|
| The wheel never turns faster than 28 500 turns a minute | our program lets go at 28 000. One that holds its pins, or moves them all alike, does not turn a motor |
| The cells give no more than 18 A on the mean of a second | the gate driver, which lets go at some 70 A, and the monitor in the handle, which opens its switch after 70 us at more than 33 A |
| Nothing gets warmer than 150 C | the same two |
| The supply here stays below the 36 V that the converter bears | the clamp in the handle. A program gone mad brought 89 A into the windings, the gate driver or the handle let go, and what the windings held came back: 33 V for some 20 us when the cells take nothing back, 35 V with capacitors that have a fifth less and a clamp at the end of its tolerance. The transistors block 30 V and bear the rest: 123 mJ once, by their data sheet, and the windings hold 30 at the most. **The six capacitors are made for 25 V**, and what they bear for a moment their maker does not say |
| With `HOLD` low the bridge is off | the gate driver itself: its input hangs at the wire, and the controller listens through 10 kohm. Until 1 January it was the other way round, and a controller that held its pin high kept the driver awake, with 3.0 V at its input |

**When a part breaks**: `nihilo faults` knows 559 ways for that here, which make 417 circuits. Sixteen of them were played before the gates had their resistors, each from one moment on, at 8000 turns. Twelve
kept all of these lines, among them a transistor of either side that conducts for good, one whose three ends are one, a short circuit in the capacitors of either supply and a controller that
stands still. Four the simulation could not follow: a transistor of either side or a shunt that opens, and a winding in short circuit. **The other 401 nobody has played.**

**What this board cannot keep:**

- **The wheel in compressed air.** With all six transistors off nothing holds it: 40 000 turns in `blown`, 15 MPa in it by the square of the speed. Shorting the motor would brake it, with some 60 A and 160 W for as long as the
  air blows. So no air from outside into the inlet.
- **The warmth of a lower transistor that is half broken**, until the handle opens its switch after a second, or for good with 3 ohm left in it: the table above.

## The first program

Five bare pads of 0.95 mm beside the upper screw, 1.27 mm apart, on the side of the tail cone, take a clamp with five needles in one row, 1.27 mm
apart. From the square pad on, which is the one beside the screw:

| 1, square | 2 | 3 | 4 | 5 |
|---|---|---|---|---|
| 3.3 V | SWDIO | ground | SWCLK | reset |

The board needs 3.3 V for it: from the clamp, or from its own converter with 9 to 12.6 V at + and -, but not from both. `nihilo fab` says Q004: its own
test jig wants needles 2.4 mm apart and cannot write the program here.

## What has been played

All 22 scenarios of `hw/main.nhl`, with the program as it is here and the nihilo of 1 January, by the mean of the pulses. They hold:

| | turns a minute | the supply here, V; at most 13.5 are allowed | |
|---|---|---|---|
| `starts` | 19 890 to 19 970 | 10.13 to 11.42 | |
| `comes-up` | 7970 to 7980 | 10.65 to 11.42 | |
| `empty-cells` | 7980 to 7990 | 8.36 to 9.47 | |
| `turbo` | 25 100 to 25 110 | 9.99 to 11.42 | the pack gives 7.1 A |
| `full-cells` | 26 260 to 26 520 | 11.41 to 12.97 | 27 000 are allowed |
| `wind` | | 12.26 to 13.07 | |
| `blown` | | 12.05 to 13.12 | `e 6` after 0.16 s of wind |
| `blown-when-empty` | | 8.95 to 10.66 | the same with cells of 9.6 V |
| `wind-and-off` | | 12.27 to 13.06 | the handle switches the driver off in that wind: 26 C in the transistors after 0.1 s |
| `falls-silent` | 19 920 to 20 000 | 11.56 to 13.05 | |
| `cut-off` | 26 360 to 26 370 | 13.0 at most | |
| `covered` | 11 930 to 12 040 | | |
| `stuck` | 0 | 10.68 to 11.67 | `e 2` after 1.06 s |
| `jams` | 7980 | 10.65 to 11.78 | `s 0` 30 ms after something got into the blades |
| `sags` | 7970 to 7980 | | `e 4` 0.16 s after the cells gave way |
| `hot` | 7980 to 8000 | | `e 3` at 0.66 s, 60 ms after the 110 C |
| `blocked-inlet` | 25 100, then 10 080 to 14 850 | 9.99 to 11.42 | 0.35 A with 102 C at the thermistor, `e 3` 12 ms after the 108 C |
| `cooler-winding` | 19 890 to 20 000 | | 2.1 A in the shunt of A, 2.5 are allowed |
| `hot-motor` | 17 400 to 17 420 | | counts 120 C and gets slower by itself |
| `let-go` | 7980 to 7990 again after it | | |
| `upper-breaks` | 15 940 to 15 980 until it breaks | 9.81 to 11.7 | within 10 ms all six are off, and it says `e 7` |
| `lower-breaks` | 15 940 to 15 990 | 9.84 to 11.42 | nothing here notices it: the pack gives 7.34 A, `a` says 1.9 |

**With chips and capacitors at either end of their tolerances**, all four ways: in `falls-silent` the supply gets to 13.27 V at the most, with capacitors that have
a fifth less than they say, where the program of 28 December made 13.6; in `blown` and `blown-when-empty` `e 6` comes 0.15 to 0.2 s after the wind, and the supply stays
below 13.3. With cells of 10.5 V that program never said `e 6`: the bridge ran out of voltage before the wheel was at 28 000 turns, held it there as a brake, and charged the
cells with 12 A for as long as the wind blew. This one lets go after 0.17 s.

With every pulse computed (`--exact`) only `comes-up` was ever played, and before the converter was exchanged: 7980 turns.

**`nihilo redteam first` makes no attack on this board**, and so it says nothing about it: all its wires are soldered, and there
is no contact that one could touch, slip off or turn round. The seven attacks on contacts were made on the board in the handle.

**What a first board has to show:** that the three currents add up to nothing at full speed, too. The lower transistors conduct for a short time only
then, around the middle of a period, and a current can be seen only while they do. The converters see A and C first and B after them. All in us:

| | A and C | B |
|---|---|---|
| the shortest time for which a lower transistor is told to conduct and the program still trusts what it sees | 1.75 | 3.24 |
| from the middle until it is told to let go | 0.87 | 1.62 |
| from the middle until the current has been seen; the sample takes the last 0.45 of it | 0.55 | 1.42 |
| **left at the end**, by the timer | 0.32 | **0.20** |
| from when it conducts until the current has been seen | 0.97 | 2.59 |
| of that left when the amplifier has settled, which takes 0.15 at its gain of 5 | 0.82 | 2.44 |
| the same if it took 0.6, as at a gain of 20 | 0.37 | 1.99 |

The amplifier has time enough, and so has the ringing after the edge, 0.1 to 0.25 by estimate. **The 0.20 at the end of B are an estimate**
(`THIRD_ROOM_S` in `fw/phases.h`): 0.03 are one clock of the converters, and the rest is there because nobody says when the edge begins. The gate
driver takes 0.15 to let go, but that is a typical number, no least one is promised, and so it is not counted. While B is being seen the two others
may switch already; what comes through from there nobody has computed. A transistor conducts 0.45 after it was told to: 0.2 of dead time, 0.15 of
the gate driver, and 0.1 for the gate, an estimate.

**What that costs:** above a duty of 90.3 % in B, 91.5 before, the drive reckons with the two other currents alone and does not judge the sum. At
full voltage that is a third of each turn of the field, 0.13 ms at a time at the most: in `test/control.c` the sum is judged for 66 % of the time at 9.6 and
11.1 V (68 before) and for 68 % at 12.6 V (72 before), at 20 000 turns and 11.1 V all the time. The next sum counts for the periods that were left
out, so a broken transistor gets no more time: as fast as it may, 1 ohm in an upper one is found within 3 ms and 3 ohm within 13.

With every pulse computed, 9.6 V and as fast as it may, the smoothed sum, read every 50 ms, was at most 0.3 A off at 19 000 to 21 200 turns. That was
a trial before the 0.2 us, with a model that looked every 0.2 us. `test/control.c` asks the driver of the converters for these times and fails if the
program takes the wrong phase for the last one or leaves it less room. If a sound board says `e 7`, that is the first place to look.

**The drive reads its currents too small**, for the chip sees them after the middle, and until then they fall: 3.6 A of 4.0 at 16 000 turns. Reckoned
back to the middle, in a trial, it reads 4.1. The program does not do that. So `a` is some 0.25 A below what the pack gives, at 16 000 turns (1.89 of 2.14)
as in turbo, and the warmth that it counts for the motor some 3 K too low, by estimate.

## Which parts, and why

- **AON6512**, 30 V, 1.9 mohm: the smallest loss for the money in a case of 5 x 6 mm. At 12 V of supply 30 V are enough because nothing brakes.
- **DRV8323H**: drives the gates, looks at each transistor, amplifies the three shunts and needs four resistors less than its relatives
  that are set by resistors, for its inputs are tied to ground or left open. Its gate current of 0.12 A costs a quarter of a watt more than the
  next step would, which needs one resistor more (75 kohm from IDRIVE to DVDD).
- **2.2 kohm at the gate of each transistor**, to the phase at an upper one and to ground at a lower one. Asleep, the driver holds an upper gate at its source by 480 kohm and a lower one by 150 (data sheet
  SLVSDJ3D, `ROFF` and 8.4.1.1). When compressed air turns the wheel and the handle lets go of `HOLD`, the phases swing by 13 V within some 20 us, and that lifted the gates past
  their threshold through the transistors themselves: 30 W in each of the upper three for as long as the air blew, found by `nihilo faults` on 1 January. With the
  resistors the transistors have little more than the warmth of their diodes, also with a threshold of 0.65 V, which is the lowest of the sheet when it is hot, by estimate. One of them open
  leaves its transistor where all were before; nobody has played that. They cost 0.26 W while the motor runs, and the charge pump of the driver gives 12 mA of the 17 that it has at 9 V.
- **AT32M412**: a Cortex-M4 with a unit for numbers with a point, two converters that look at two currents at once. `nihilo sim turbo` counts
  it busy for 46 % of the time.
- **No electrolytic capacitor**: six of 22 uF beside the transistors do without one. There is no room for it in the hub, and the scenarios show how
  far the supply rings with 150 mm of wire.
- **A lamp for 100 C**, SML-D12M8WT86C: see "Heat".
- **No crystal**: the oscillator inside is -2 to 1.5 % off, and a fan bears that; see "Speed".
- **A converter for 3.3 V** instead of a linear regulator, which would make 0.45 W of heat beside the transistors. When the supply sags and comes
  back a converter gives all that it can, and its coil has to bear that. The TPS560430 ends each pulse at 1.4 A at the most (its data sheet
  SLVSE22B, 7.5), and the coil, an FNR4030S100MT of 4 x 4 x 3 mm, keeps its 10 uH up to 1.95 A. Until 28 December a TPS563201 stood here, which lets
  5 A through, with a coil that bears 1.1 A: `nihilo redteam` found 1.6 A in it when the pack sags to 1.11 V. The coils of the
  registry that bear those 5 A are 6.5 mm wide and more, and no such place is left.
- **Six layers**, because the transistors fill one side: opposite of them no hole may stand, and so the wires of the other side need two layers more.

## What is a guess

| | number | from where |
|---|---|---|
| torque of the fan | 3.06e-9 Nm for each (rad/s)^2 | arithmetic: 55 W at 25 000 turns from the area of the tube, a flow coefficient of 0.45 and 50 % |
| a hand on the inlet | 35 % more torque | an axial fan stalls; tables show a fifth to a half |
| inertia of the wheel | 1.64e-6 kg m2 | the drawings, as full plastic; nobody has weighed it |
| the motor | 5 uH a phase, 2.5e-6 kg m2, friction, cogging, heat | no page has them. Its 2555 turns a volt, 50 mohm and 14 poles are the maker's |
| way of the current from the cells | 71 mohm, 0.3 uH | 45 mohm of the cells, 7 of the wires, 19 of switch, shunt and contacts |

The program does not rely on them: it measures resistance and inductance before each start, and starts, runs and stops with half and with
twice of what is assumed.

## Heat

**The board needs the air of the fan**, and nobody has measured that air. The scenarios count half of what [plan/blower](../../../plan/blower/README.md#air-for-the-motor-board)
reckons from the drawings: 0.9 m/s along the board as fast as it may, in proportion less when it turns slower, none before the fan is up to speed, with a hand on the inlet or
with something in the blades. The nine jets of the tail cone, which strike the transistors with 14 m/s, are left out. What `nihilo` makes of it with the tracks of a trial, in a room of 40 C:

| | watts | the warmest of the board | at the thermistor |
|---|---|---|---|
| turbo, 11.1 V, in 0.9 m/s | 1.23 | 78 C | 73 C |
| the same in still air for good, if the program did nothing | 1.30 | 106 C; past the 105 that it bears after 3.7 minutes | 101 C |
| 20 000 turns in 0.7 m/s | 0.80 | 69 C | 64 C |
| 8000 turns in still air | 0.40 | 68 C | 63 C |

Until 28 December it was judged in still air alone, and there it got too warm.

**With a hand on the inlet** the program takes less from 90 C at the thermistor on and stops at 105 C. By hand it settles at some 92 C then. `nihilo` does not reckon that: in `blocked-inlet`
the warmth of the thermistor is what the scenario says, not what the board makes of it. The lamp stands where the board is as warm as at the thermistor, and a usual one bears 85 C. So it is one for 100 C.

**By hand the losses are larger**, from the data sheets and with the copper of an earlier layout: 1.8 W as fast as it may, of that 0.55 W for switching, 0.25 W in the channels of the transistors,
0.26 W in the copper, 0.15 W in the shunts, 0.6 W for driver, controller, converter and dead time. In proportion that is 96 C at the warmest place in 0.9 m/s, and some 96 C at the thermistor when the
inlet is shut. 12 A out of the pack for good would make 3.2 W, but only a fan that needs 1.8 times the torque assumed here takes that; turbo takes 7.1 A.

**What does not go on for good** the scenarios say with `once in`: a transistor that breaks, a fan that is held, compressed air in the inlet, a load that is gone at once. After the first
three the drive or the handle is off. Counted for good and all together in still air they would bring the board to 113 C.

**The motor** makes some 20 W at full speed inside of the wheel, and the wheel is of plastic that nobody has tested above 100 C. Nothing measures
its warmth, so the program counts it (`fw/motor_heat.c`). From 75 K above the thermistor, or from 115 C, on the wheel gets slower by itself, without an
error: full speed for some 38 seconds after switching on, then some 18 000 turns a minute. When the chip wakes up the resistance of the winding
says how warm the motor may be; as that is uncertain by some 40 K a cold one counts as warm. (Until 28 December the program measured that resistance
15 % too small, took a motor of 100 C for one of 85 C and let it run at full speed. The scenario `hot-motor` found it, and `test/heat.c`, which had
believed the same, now has the dead time of the bridge by itself.) All constants of it are estimates until somebody has
measured the first bell.

## Price

28.66 USD a device at 100 pieces, as `nihilo fab --draft` counts it: 20.99 the motor, 4.59 the other parts, 1.57 the bare board of six layers, 1.50
assembly. 7.67 without the motor. The board is an estimate in proportion, from what a competitor says about 100 boards of 100 x 80 mm with six
layers; nobody has asked a factory.

**Order it in panels of four.** The factory brings a board as small as this one to 70 x 70 mm with rails, which the 1.57 leaves out: an estimate in the
same proportion gives some 2.1 USD for a bare board in a panel of four, and some 5.4 one by one.

Not in the sum, because no page names a price: holes of 0.2 mm with rings of 0.35 mm, for which the factory asks something extra, and the black mask.
Not in it either: spare parts for the feeders, soldering the motor and the wires by hand, writing the program, shipping, customs and taxes.

## Speed

| level of the handle | out of the pack, 11.1 V | how long |
|---|---|---|
| 8000 | 0.4 A | for good |
| 12 000 | 1.0 A | for good |
| 16 000 | 2.1 A | for good |
| 20 000 | 3.7 A | some 150 s after switching on, then 18 200 |
| turbo, 26 400; at 11.1 V 25 100 | 7.1 A | 38 s after switching on, then 18 200 |

**The last two hold only for a while until somebody has measured the bell.** One number decides it: `HEAT_K_W` in `fw/motor_heat.c`, the kelvin
between motor and air for each watt, with a free stream at 21 000 turns and more. It stands at 7.0, an estimate on the careful side. If it is
measured to be 6.2 or less, put it there and 20 000 turns are for good; at 7.0 only 18 200 are. But the program cannot tell a shut inlet, where
the way of the heat is some 11 K/W: a motor that starts at 100 C would reach 126 C there with 6.0, 124 C with 6.2 and 118 C with 7.0 (`test/heat.c`,
with a winding that shows 12 % less than it has).

26 400 turns a minute are the most, because the stress in the printed wheel grows with the square of the speed. Cells of 12 V get there; 11.1 V
give 25 100, 9 V give 18 300.

**How exact.** The drive measures the speed with the clock of its chip, and that is -2 to 1.5 % off between -40 and 105 C (AT32M412 datasheet 2.03, table 30).
The regulator adds 0.6 % at the most half a second after a start and nothing after a second and a half; `test/control.c` allows it 1 %. So 8000 may be 7770 to 8200,
and the scenarios ask for no more than that.

**Never more than 27 000** is what the machine promises for its wheel. That is no edge at which something breaks: by [plan/blower](../../../plan/blower/README.md) there
are 6.5 MPa in it at 26 400 turns and 7.3 MPa at 28 000. When a hand before the inlet and all of the air are gone at once, with a clock that is 1.5 % too fast, the
wheel gets to 26 910, by `test/control.c`; to 26 920 if it has half the weight that the drawings give it. Until 28 December it was 27 005 and 27 025: the
current ended too late above the greatest speed, and that nothing said so was luck.

The motor alone would reach 32 200 turns at 12.6 V, so the program watches: more than 28 000 for 20 ms by its own clock, which are 28 420 at the most, is an error.
