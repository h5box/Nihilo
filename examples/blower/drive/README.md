# The drive of the hand blower

A round board of 28.2 x 24 mm that stands right behind the motor in the hub. It turns a motor 2306 with a fan of 52 mm without a
sensor, from three cells, at the speed that the handle asks for. On the side of the tail cone six transistors and three shunts, on
the side of the motor the gate driver, the controller, a small converter for 3.3 V and the capacitors of the bridge.

    nihilo check
    nihilo sim starts            # one scenario; they are slow, for they play every current of the motor
    test/control.c, test/heat.c  # many motors in seconds, and minutes of heat; each says at its top how to run it
    nihilo fab --draft           # the board, with pictures

## Before anybody orders or connects anything

- **Nobody has built it.** All of it is computed. What is a guess stands below, and the motor and the air are the largest part of it.
- **The fan needs its guard** before the motor gets a supply for the first time. It may start as soon as the wires of the handle say
  so, and at 26 400 turns a minute the tips of the blades go 72 m/s.
- **Which way it turns** nobody knows before it has turned: the three wires of the motor bear no names. If air comes out at the wrong end two
  of the three change places at the holes A, B and C.
- **It does not brake.** A stop, a fault or a handle that falls silent switches all six transistors off, and the air stops the fan: some
  seconds from full speed.
- The supply is 9 V to 12.6 V. The converter bears 17 V, the capacitors 25 V, the transistors 30 V. **There is nothing against a supply the
  wrong way round**: the diodes of the transistors then short it, and only the switch of the handle ends that.
- Switched on again while the fan still turns at full speed, with full cells, the board lifts its own supply to some 15 V for a moment. All parts
  bear that.
- The two thick wires and the five thin ones are soldered into holes. Pin 1 of the five has a square pad.

## Wires

| | |
|---|---|
| + and - | 9 to 12.6 V from the handle, which switches them off when the blower is off. Up to 18 A for a second, 12 A for good |
| 1 `GND`, 2 `CMD`, 3 `TELL` | a serial line, 3.3 V, 115200 baud, 8N1 |
| 4 `HOLD` | high, through 10 kohm in the handle: the transistors may work. Low, or with a wire that is broken: the gate driver sleeps and all six are off, whatever the program does |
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
| 6 | more than 28 000 turns a minute for 20 ms | off until `v 0` |
| 7 | the three currents of the motor do not add up to nothing, by 2.5 A for some milliseconds: an upper transistor is broken | off until `v 0` |

## When a transistor breaks

A transistor that dies can be left with an ohm or so between its ends, and the cells would feed that for minutes. It is lost in any case; what follows
is there so that nothing around it burns. Who lets go first, and when:

| what is left | heat in it | of an upper transistor | of a lower transistor |
|---|---|---|---|
| nothing, a short circuit | | the gate driver, 4 us, `e 1` | the same |
| 0.3 ohm | 66 to 214 W | the drive, 1 ms, `e 7` or `e 1` | with cells of 9.6 V the drive, 0.1 s, `e 4`; else the handle, about 1 s |
| 1 ohm | 39 to 76 W | the drive, 2 to 4 ms, `e 7` | the handle, about 1 s |
| 3 ohm | 13 to 26 W | the drive, 9 to 20 ms, `e 7` | **nobody** |

The watts and the times of the drive come from `test/control.c`: five speeds, each at 9.6, 11.1 and 12.6 V. The 4 us are what the gate driver is set to.

- **An upper one** sends its current down through the shunt just when the drive looks, so the three currents no longer add up to nothing. The drive
  lets go when their sum, smoothed over 10 ms, is more than 2.5 A. A sound board stays below 2.4 A, by the data sheets of amplifiers and shunts and an
  estimate of 80 K that the board gets warmer in a run. A start with such a transistor ends within 12 ms, before the fan moves.
- **A lower one** leads only while the drive cannot look. `a` goes on saying what the motor takes, and the handle opens its switch when the cells give 3 A
  more than that, four times in a row, 250 ms apart. What it reads is a mean of 250 ms that may be as old again: by hand 0.8 to 1.4 s from the break on.
- **3 ohm in a lower one** make 1.4 to 2.1 A more, too close to what a sound board may be off.

**The thermistor is no net for that.** 55 W, as with 1 ohm, bring a transistor of this size past 220 C within 0.1 s. The thermistor gets to its 105 C after
1 s if the broken one is beside it, and after 13 to 17 s if it is at the other side of the board. With 18 W, as with 3 ohm, that takes 3 s, or 25 to
42 s, and the transistor passes 220 C after about 1 s. **So the second until the handle opens is enough for the solder under it to melt.** All of this
is an estimate, reckoned from the finished copper in steps of 0.5 mm and not by nihilo; the same reckoning gives 15 to 17 K/W after ten seconds, and
the data sheet of the AON6512 says 17 at the most, on a board of its own.

## The first program

Five bare pads of 0.95 mm beside the upper screw, 1.27 mm apart, on the side of the tail cone, take a clamp with five needles in one row, 1.27 mm
apart. From the square pad on, which is the one beside the screw:

| 1, square | 2 | 3 | 4 | 5 |
|---|---|---|---|---|
| 3.3 V | SWDIO | ground | SWCLK | reset |

The board needs 3.3 V for it: from the clamp, or from its own converter with 9 to 12.6 V at + and -, but not from both. `nihilo fab` says Q004: its own
test jig wants needles 2.4 mm apart and cannot write the program here.

## What has been played

The scenarios stand in `hw/main.nhl`. `nihilo sim` plays them by the mean of the pulses, and with `--exact` it computes each of them. On 28 December
the program got its last change: until then it took the wrong one of the three currents for the one that the chip sees last. Most of the scenarios
were played before that, with the nihilo of the day before.

Three faults of nihilo's model of the gate driver came to light here. Two are repaired: a mean that ended lost some of its volts, and later the model
divided by zero. The third one is not: **it looks only every 2 us at the shunts.** With more than some 20 000 turns a lower transistor conducts for
2 to 3 us in a period, and then the drive now and again reads no current where 10 A flow. The sum of the three seems to be up to 3.7 A off, and it
says `e 7` although all transistors are sound. So some scenarios were played in a trial, with a model that looks every 0.2 us:

| | program | model | |
|---|---|---|---|
| `upper-breaks` | as it is here | nihilo's | holds: 1 ohm in an upper transistor at 16 000 turns, and within 10 ms all six are off, with `e 7` |
| `turbo` | as it is here | nihilo's | **fails**: `e 7` at some 20 500 turns |
| | as it is here | trial | holds: 25 100 turns, 7.2 A |
| `full-cells` | as it is here | trial | holds: 26 280 to 26 610 turns, the supply reaches 13.3 V |
| `blown` | as it is here | trial | holds: `e 6` after 0.16 s of wind, 13.2 V |
| `cut-off` | before the last change | nihilo's | **fails**: `e 7` above 24 000 turns |
| | before the last change | trial | holds: 26 370 turns, 13.2 V |
| `wind` | before the last change | nihilo's | holds: 12.9 V, 13.0 with `--exact` |
| `starts`, `comes-up`, `empty-cells`, `covered`, `falls-silent`, `stuck`, `jams`, `sags`, `hot`, `let-go`, `blocked-inlet` | before the last change | nihilo's | hold |
| `hot-motor` | before the last change | nihilo's | holds: counts 120 C, 17 340 turns |
| `lower-breaks` | before the last change | nihilo's | holds, and that means: nothing here notices 1 ohm in a lower one. The pack gives 7.5 A, `a` says 2.2 |
| `cooler-winding` | | | not played |

**`turbo`, `cut-off` and `full-cells` wait for that repair of nihilo**; until then `nihilo sim` calls this example broken. No promise, no scenario and no
limit has been changed for it.

**What a first board has to show:** that the three currents add up to nothing at full speed, too. The lower transistors conduct for a short time only
then, around the middle of a period, and a current can be seen only while they do. The converters see A and C first and B after them. All in us:

| | A and C | B |
|---|---|---|
| the shortest time for which a lower transistor is told to conduct and the program still trusts what it sees | 1.75 | 2.84 |
| from the middle until it is told to let go | 0.87 | 1.42 |
| from the middle until the current has been seen; the sample takes the last 0.45 of it | 0.55 | 1.42 |
| **left at the end**, by the timer | 0.32 | **0.00** |
| from when it conducts until the current has been seen | 0.97 | 2.39 |
| of that left when the amplifier has settled, which takes 0.15 at its gain of 5 | 0.82 | 2.24 |
| the same if it took 0.6, as at a gain of 20 | 0.37 | 1.79 |

The amplifier has time enough, and so has the ringing after the edge, 0.1 to 0.25 by estimate. **B has nothing left at the end but the 0.15 that the gate
driver takes to let go**, a typical number of its data sheet. And while B is being seen the two others may switch already; what comes through from there
nobody has computed. A transistor conducts 0.45 after it was told to: 0.2 of dead time, 0.15 of the gate driver, and 0.1 for the gate, an estimate.

In the trial, with every pulse computed, 9.6 V and as fast as it may, the smoothed sum, read every 50 ms, was at most 0.3 A off at 19 000 to
21 200 turns, and 0.6 A before the last change. `test/control.c` asks the driver of the converters for these times and fails if the program takes the
wrong phase for the last one. If a sound board says `e 7`, that is the first place to look.

## Which parts, and why

- **AON6512**, 30 V, 1.9 mohm: the smallest loss for the money in a case of 5 x 6 mm. At 12 V of supply 30 V are enough because nothing brakes.
- **DRV8323H**: drives the gates, looks at each transistor, amplifies the three shunts and needs four resistors less than its relatives
  that are set by resistors, for its inputs are tied to ground or left open. Its gate current of 0.12 A costs a quarter of a watt more than the
  next step would, which needs one resistor more (75 kohm from IDRIVE to DVDD).
- **AT32M412**: a Cortex-M4 with a unit for numbers with a point, two converters that look at two currents at once. `nihilo sim turbo` counts
  it busy for 46 % of the time, in the trial described above.
- **No electrolytic capacitor**: six of 22 uF beside the transistors do without one. There is no room for it in the hub, and the scenarios show how
  far the supply rings with 150 mm of wire.
- **No crystal**: the oscillator inside is good to 2 % and the speeds need no more.
- **A converter for 3.3 V** instead of a linear regulator, which would make 0.45 W of heat beside the transistors.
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

Losses by hand from the data sheets, the copper computed on the finished tracks, 11.1 V, as fast as it may: 1.8 W on the board, of that 0.55 W for
switching, 0.25 W in the channels of the transistors, 0.2 W in the copper, 0.15 W in the shunts, 0.6 W for driver, controller, converter and dead
time. 12 A out of the pack for good would make 3.1 W, but only a fan that needs 1.8 times the torque assumed here takes that. The tracks were those
of a draft with 690 mm and 153 holes; the nihilo of the next morning leaves all parts where they are and lays 756 mm with 159 holes, which nobody has
reckoned anew.

**The board needs the air of the fan.** In still air of 25 C its warmest copper would end at 114 C as fast as it may, the transistors at 112 C, and
at 157 C with 12 A; nihilo computes nothing but still air. With the nine jets of the tail cone it is some 16 and 28 K above the air, by hand.
Whatever the air does, the program takes less from 90 C at the thermistor on and stops at 105 C; the warmest place of the board is 6 to
9 K above the thermistor then.

**The motor** makes some 20 W at full speed inside of the wheel, and the wheel is of plastic that nobody has tested above 100 C. Nothing measures
its warmth, so the program counts it (`fw/motor_heat.c`). From 75 K above the thermistor, or from 115 C, on the wheel gets slower by itself, without an
error: full speed for some 38 seconds after switching on, then some 18 000 turns a minute. When the chip wakes up the resistance of the winding
says how warm the motor may be; as that is uncertain by some 40 K a cold one counts as warm. (Until 28 December the program measured that resistance
15 % too small, took a motor of 100 C for one of 85 C and let it run at full speed. The scenario `hot-motor` found it, and `test/heat.c`, which had
believed the same, now has the dead time of the bridge by itself.) All constants of it are estimates until somebody has
measured the first bell.

## Price

28.26 USD a device at 100 pieces, as `nihilo fab --draft` counts it: 20.99 the motor, 4.22 the other parts, 1.57 the bare board of six layers, 1.48
assembly. 7.27 without the motor. The board is an estimate in proportion, from what a competitor says about 100 boards of 100 x 80 mm with six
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
| turbo, 26 400; at 11.1 V 25 100 | 7.2 A | 38 s after switching on, then 18 200 |

**The last two hold only for a while until somebody has measured the bell.** One number decides it: `HEAT_K_W` in `fw/motor_heat.c`, the kelvin
between motor and air for each watt, with a free stream at 21 000 turns and more. It stands at 7.0, an estimate on the careful side. If it is
measured to be 6.2 or less, put it there and 20 000 turns are for good; at 7.0 only 18 200 are. But the program cannot tell a shut inlet, where
the way of the heat is some 11 K/W: a motor that starts at 100 C would reach 126 C there with 6.0, 124 C with 6.2 and 118 C with 7.0 (`test/heat.c`,
with a winding that shows 12 % less than it has).

26 400 turns a minute are the most, because the stress in the printed wheel grows with the square of the speed. Cells of 12 V get there; 11.1 V
give 25 100, 9 V give 18 300. All speeds are as good as the clock of the chip, -2 to 1.5 %, and when all of the air is gone at once the wheel runs
0.8 % too fast for a moment: 26 980 at the worst. The motor alone would reach 32 200 turns at 12.6 V, so the program watches: more than 28 000 for
20 ms is an error.
