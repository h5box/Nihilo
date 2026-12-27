# The board in the handle of a hand blower

Three cells, USB-C, a button and five lights. The board charges the cells, evens and protects them, switches them through to the board of the
motor and tells that one how fast to turn: 20 x 102 mm, 1 mm thick, all parts on the outside, the cells right behind it. The scenarios in
`hw/main.nhl` run its program with the cells, three kinds of ports, a stand-in for the motor board and somebody who solders badly.

Nobody has built it yet. What stands here comes from data sheets and from the simulation; the guesses are named at the end.

## Before anybody solders

- **The insulating sheet is a part of the kit, and the board must not be used without it**: ITW Formex GK-10BK, polypropylene, 0.25 mm thick,
  17.6 mm x 69 mm. It lies between the board and the cells, from the lower end of the board to just below the four thick holes. The can of a cell is
  its minus, and the legs of the USB socket stand out right behind its wrap, a thin skin: a leg through it is a short circuit that nothing on the board can
  open. A sheet can slip, so nothing bare lies on that side but those four legs: all contacts for measuring are on the outside.
- Three charged cells melt a screwdriver. Goggles, no ring and no watch, and a bucket of sand outdoors for a cell that hisses.
- Three new cells of one batch, Molicel INR-18650-P30B, **with the same voltage, to 10 mV**. The board evens them with 2 mA only: 10 mV
  are some 40 mAh, a day at the plug.
- Charge it where somebody looks at it, the first ten times at least.

### The order

1. **The program.** On the outside, left of the controller, are three contacts: `GND`, `3V3`, `DIO`. Hold the three wires of a WCH-LinkE to them;
   without cells it feeds the board, too. `nihilo firmware` makes the file and tells the command.
2. **The sheet**, over the legs of the socket, with two strips of thin double-sided tape.
3. **The wires to the motor**, the thick ones of 0.75 mm2 (18 AWG). All wires come from the side of the cells and are soldered outside. Twist and tin the
   ends of the thick ones first: 1.4 mm of board lie between the rings of a plus and its minus, 2 mm between `BAT-` and `MOT-`, and **no strand may stand
   out**. `MOT-` and `MOT+` leave upwards, on the right.
   Then the five thin ones: `GND`, `CMD`, `TELL`, `HOLD`, `3V3`, each to its own name on the other board.
4. **The pack, last**, and its two thick wires leave downwards, on the left, away from those of the motor. The two legs of the thermistor to `NTC`
   and `NTC`, either way round. `BAT-`. `T1`, from between the first and the second cell, counted from the minus end. `T2`, from between the second and
   the third. **`BAT+` last of all**: until then no large current can flow.
5. **Press the button.** For a second the board tests every wire of the pack, then the lights show how full it is, and the fan starts. If all five blink three
   times instead, take off `BAT+` before you look for the reason. If nothing shines at all, the pack has less than 6 V: a cell is the wrong way round.

A drop of solder between `BAT-` and `MOT-` would not be seen: the blower runs, and no short circuit is noticed any more. The program finds it when the
fan takes more than an ampere, by what the motor board counts, and then all lights blink. Hold the button for two seconds once to be sure.

## How one uses it

| | |
| --- | --- |
| a press | on, at the level used last |
| again within 3 s | the next level: 8000, 12000, 16000, 20000 turns a minute, and from the start |
| a press later than that | off |
| held | as fast as the pack allows, until it is let go; then what was before |
| the plug goes in | off, and it charges. The button does nothing while it is in |
| the plug is pulled | it stays off until somebody presses |

| The lights | say |
| --- | --- |
| one to four while it runs, or all five | the level, or that it is held |
| one to five for 3 s after a run | how full the pack is, a fifth each |
| the lowest one blinks | less than a fifth is left. Under load it steps down level by level when a cell falls below 3.0 V, and stops |
| the highest one blinks, with the plug in | it charges |
| all five shine, with the plug in | full |
| all blink three times | something is wrong, below |

**All blink three times** in a run or after it: too much current or a short circuit, the motor board says that something is wrong or says nothing, the
cells are above 60 °C, a wire of the pack or of the thermistor is loose. Every 10 s with the plug in: it does not charge, because the cells
are below 0 °C or above 45 °C, because a wire is loose or because a cell is broken; between that the lights show how full it is. It begins by itself when the cells are
warm enough (3 °C) or cool enough (42 °C). After every run: the switch to the motor board no longer opens. That empties the pack within days, so take it out.

**Charging takes 4 to 5 hours** at a port that gives 3 A, 7 hours at one of 1.5 A, and a day at an old one of 0.5 A or behind an adapter from
USB-A. More than 0.74 A would warm the cells in a closed handle for the two hours that it saves. It ends at 4.17 V a cell, 0.03 below full, which
costs 3 % of a charge and lets the cells live longer.

## What was simulated

    nihilo -C examples/blower/grip sim levels

The program that goes into the chip, the circuit with the inductance of its wires, the cells, the ports and a stand-in for the motor board
(`packages/my/drive`), in 38 scenarios of `hw/main.nhl`. The pack is two thirds full unless something else is said. Temperatures are those
that a part gets if it goes on for good, on this board in still air of 25 °C, without what the cells and the handle add.

| How somebody uses it | What came out |
| --- | --- |
| four levels, one press after the other (`levels`, `off-and-on`, `turbo`) | the fan runs as told 0.3 s after a press |
| full speed into an open tube (`full-speed`) | 6.2 A out of the pack: half an hour. The warmest part, the regulator for 3.3 V, gets 47 °C |
| 12 A for good (`twelve-amps`) | @12A@ |
| 18 A for a second (`eighteen-amps`) | goes on |
| 27 A too much (`too-much`) | the switch opens after 1.3 s, the lights say so |
| the pack gets empty in a run (`runs-empty`) | when a cell is below 3.0 V under load for a second the lowest light blinks and the fan goes a level down, at the lowest one it stops: no sudden end |
| cells of 56 °C and of 63 °C (`warm-pack-runs`, `hot-pack-does-not`) | runs, and does not |
| cells of -3 °C and of 50 °C at the plug (`too-cold-to-charge`, `too-warm-to-charge`) | no charge, all lights blink three times every 10 s |
| cells that get 47 °C while they are charged (`waits-until-it-is-cooler`) | stops, and goes on at 41 °C |
| three kinds of ports (`charges-at-3a`, `-1a5`, `-an-old-port`) | @ports@ |
| button pressed and held while it charges | nothing |
| the plug goes in during a run, is pulled and put back (`plug-in-a-run`) | the fan stops, it charges, and charges again. When the plug is out it stays off until a press |
| cells so empty that the monitor would cut them off (`charges-an-empty-pack`) | 0.1 A until they have 3 V again |
| one cell higher than the others (`evens-the-cells`) | the monitor takes 1.5 mA from it until they are even |

| How somebody solders it | What came out |
| --- | --- |
| the plus wire scratches along its hole (`soldering-the-pack`) | 12.9 V at most, no swing |
| plus and minus in each other's hole (`plus-and-minus-swapped`) | dark, -0.13 V at the motor board. Put right, it works |
| `T1` and `T2` in each other's hole (`taps-crossed`) | alarm, no input beyond what it bears. Put right, it works |
| the middle cell the wrong way round (`cell-turned`) | dark |
| `T1`, `T2` or `BAT+` does not hold (`tap-1-loose`, `tap-2-loose`, `plus-loose`) | alarm within 2 s, or dark |
| solder joins `BAT-` and `MOT-` (`shunt-bridged`) | alarm a second after the fan takes more than an ampere |

| What breaks | What came out |
| --- | --- |
| a transistor of the motor board, in a run (`short-in-a-run`) | 148 A for less than 0.3 ms, then the switch is open; 12.9 V at most, and the program does not notice a dip |
| the same before the press (`short-from-the-start`) | 5 mA find it, the switch stays open |
| the switch does not open any more (`switch-stays-closed`) | the motor board stops by itself, alarm after each run |
| a leg of the thermistor (`thermistor-breaks`) | stops within 2.5 s, alarm |
| one of the thin wires (`thin-ground-breaks`, `order-wire-breaks`, `answer-wire-breaks`, `hold-wire-breaks`) | without `GND` it runs on; without `CMD` or `TELL` it stops within 0.5 s, without `HOLD` at once |
| the fan is blocked (`fan-blocked`) | stops, alarm; the next press tries again |
| the program hangs (`program-hangs`) | the fan stops after 0.3 s, the watchdog brings the program back within 8 s |

**Four weeks in a drawer** take 12 mAh of 3000. The simulation finds @17.6@ uA out of the cells (`drawer`), and by the data sheets that is

| | typical | at most | |
| --- | --- | --- | --- |
| controller asleep, CH32V003 | 9.1 uA | not said | WCH, CH32V003 data sheet V1.8, table 3-8, slow clock on |
| regulator, HT7533-1 | 2.5 uA | 4.0 uA | Holtek, HT75xx-1 |
| monitor switched off, BQ76920 | 0.6 uA | 1.8 uA | TI, SLUSBK2I, 7.5 |
| driver of the switch switched off, LM74502 | 0.9 uA | 1.5 uA | TI, SNOSDE2, 6.5 |

The rest are diodes, and the moments every 6 s in which the watchdog is fed. Not counted: what ceramic capacitors leak.

## Size and price

@size@

## What nobody has measured

- **Everything**, for a start: no board exists. Whoever builds the first one connects a laboratory supply with 0.5 A in place of the cells before anything else.
- **How warm the cells get.** The simulation leaves it out. By arithmetic with 20 to 30 mohm a cell, a run at full speed until the pack is empty makes them 30 to 45 K
  warmer if no heat leaves the handle, and 12 A for the quarter of an hour that the pack has them 60 to 90 K: the thermistor would end that run at 60 °C.
- **How fast it charges to the end.** The hours above are the charge of the cells over the current that the resistors set, and some more for the end, where the current sinks.
- Guesses in the simulation: 0.3 uH for the wires of the pack and as much for those of the motor, 110 uF on the motor board and that 5 mA lift them to
  1.5 V, 30 mohm by which the program judges a cell under load, and what the fan takes (k = 3.06e-9 Nm s2).
- A cell broken inside, a pack that falls, water, dust, sparks from a sleeve: nothing of that was looked at. There is no fuse beside the switch: `BAT+` has
  current as soon as it is soldered, and nothing opens what goes wrong before the two transistors, or when one of them has broken through and the motor board as well.
  Whoever makes more than one puts a fuse of 25 A into that wire, close to the cell.
- It has no approval for anything. A pack like this may not go by air without the tests of UN 38.3.
