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
   Then the five thin ones: `GND`, `CMD`, `TELL`, `HOLD`, `3V3`, each to its own name on the other board. **Cut every joint of that upper row to 1 mm** above
   the board: on its way into the handle the row passes 1.6 mm below the stem of the button, and a higher one gets stuck there.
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

**Charging takes about 5 hours** at a port and a cable that give 3 A, 8 hours at one of 1.5 A. Take one of these: at an old port of 0.5 A or
behind an adapter from USB-A, which all look alike to it, it takes 21 to 33 hours, and more in bursts than such a port has to give. More than 0.7 A would warm the cells in a closed handle for the two hours that it saves. It ends at 4.17 V a cell, 0.03 below full, which
costs 3 % of a charge and lets the cells live longer.

The charger takes less when its input sinks to 4.25 V, so a weak port or a long thin cable charges slower and does not break down. Without the resistor at
`VIN_UVSET` that border is 4.65 V: the 2 A that it takes lose 0.4 V in an ordinary cable of 0.2 ohm, and the simulation charged with 0.53 A instead of 0.72.

## What was simulated

    nihilo -C examples/blower/grip sim levels

The program that goes into the chip, the circuit with the inductance of its wires, the cells, the ports and a stand-in for the motor board
(`packages/my/drive`), in 53 scenarios of `hw/main.nhl`: all of them passed. Since then only one thing in `fw/` has changed: before the
monitor is awake its two wires are held low without ever being pushed high. Twelve were played again with that, and passed. The pack is two thirds full unless something else is said. Temperatures are those
that a part gets if it goes on for good, on this board in still air of 25 °C, without what the cells and the handle add.

| How somebody uses it | What came out |
| --- | --- |
| four levels, one press after the other (`levels`, `off-and-on`, `turbo`) | the fan runs as told 0.25 to 0.4 s after a press |
| full speed into an open tube (`full-speed`) | 6.2 A out of the pack: half an hour. The warmest part, the regulator for 3.3 V, gets 47 °C |
| 12 A for good (`twelve-amps`) | the two transistors of the switch get 33 °C. What the copper does is in "The way of 12 A" |
| 18 A for a second (`eighteen-amps`) | nothing opens |
| a full pack is switched onto the empty capacitors of the motor board, 160 uF (`switches-on-softly`) | 12 A at most, over after 0.34 ms |
| 27 A too much (`too-much`) | the switch opens after 1.3 s, the lights say so |
| the pack gets empty in a run (`runs-empty`) | when a cell is below 3.0 V under load for a second the lowest light blinks and the fan goes a level down, at the lowest one it stops: no sudden end |
| a press with an almost empty cell (`too-empty-to-begin`) | the fan does not start and the lowest light blinks; out of its sleep it starts for a moment, sees that and stops |
| cells of 56 °C and of 63 °C (`warm-pack-runs`, `hot-pack-does-not`) | runs, and does not |
| cells of -3 °C and of 50 °C at the plug (`too-cold-to-charge`, `too-warm-to-charge`) | no charge, all lights blink three times every 10 s |
| cells that get 47 °C while they are charged (`waits-until-it-is-cooler`) | stops, and goes on at 41 °C |
| it is charged to the end (`charges-to-the-end`) | five lights, and less than 15 mA through the cells; when they have lost some of it, it charges again with 0.67 A |
| ports of 3 A and 1.5 A, and an old charger of 0.5 A (`charges-at-3a`, `-1a5`, `-an-old-port`) | into the cells and out of the port 0.68 A and 1.9 A, 0.41 A and 1.1 A, 0.14 A and 0.38 A |
| button pressed and held while it charges | nothing |
| the plug goes in during a run (`plug-in-a-run`) | the fan stops, and it charges |
| the plug is pulled while it charges (`pulled-while-charging`) | the lights show the charge, then it sleeps. What the charger's pin `LX` does in that moment: below |
| it is pulled, put back and pulled again (`plug-pulled-and-put-back`) | the fan stays off until a press, and goes on at its level |
| cells so empty that the monitor would cut them off (`charges-an-empty-pack`) | 0.1 A until they have 3 V again |
| one cell higher than the others (`evens-the-cells`) | the monitor takes 1.5 mA from it until they are even |

| How somebody solders it | What came out |
| --- | --- |
| the plus wire scratches along its hole (`soldering-the-pack`) | 12.9 V at most, no swing |
| plus and minus in each other's hole (`plus-and-minus-swapped`) | dark, -0.13 V at the motor board. Put right, it works |
| `T1` and `T2` in each other's hole (`taps-crossed`) | alarm, no input beyond what it bears. Put right, it works |
| the middle cell the wrong way round (`cell-turned`) | dark |
| `T1`, `T2` or `BAT+` does not hold (`tap-1-loose`, `tap-2-loose`, `plus-loose`) | alarm after 1.5 and 2.3 s, or dark |
| the joint of `BAT+` gets bad in a run (`joint-gets-bad`) | with 1 ohm it stops, alarm. With 0.3 and 0.6 ohm, two trials beside the 53, the program goes down level by level. Such a joint gets hot, and nothing notices that |
| solder joins `BAT-` and `MOT-` (`shunt-bridged`) | alarm a second after the fan takes more than an ampere |

| What breaks | What came out |
| --- | --- |
| a short circuit across the supply of the motor board, in a run, also while the button is held (`short-in-a-run`, `short-with-the-button-held`) | 148 A for 0.08 ms, then the switch is open and stays open; 12.9 V at most, and the program does not notice a dip |
| the same with 20, 50 and 100 mohm left in it (`short-of-20-mohm`, `short-of-50-mohm`, `short-of-100-mohm`) | 125, 95 and 69 A, open after 0.2 ms |
| the same with 1 ohm left in it (`short-of-1-ohm`) | 11 A and 115 W in the motor board, which no limit of the monitor sees. The pack gives 3 A more than that board says that it takes: open after a second, alarm |
| a lower transistor of the motor board breaks half (`half-broken-transistor`, some 4.5 A more) | found the same way, open after 1.2 s |
| the same just before the switch closes, and while it does (`short-before-it-closes`, `short-while-it-closes`) | it does not close; 92 A for 0.15 ms, until the monitor opens it |
| a strand touches for a moment, again and again (`short-that-comes-and-goes`) | after the second touch the switch stays open |
| the same before the press (`short-from-the-start`) | 5 mA find it, the switch stays open |
| the switch does not open any more (`switch-stays-closed`) | the motor board stops by itself, alarm after each run |
| a leg of the thermistor (`thermistor-breaks`) | stops after 1.7 s, alarm. The monitor measures it every 2 s, so it may be a little more than 2 |
| one of the thin wires (`thin-ground-breaks`, `order-wire-breaks`, `answer-wire-breaks`, `hold-wire-breaks`) | without `GND` it runs on; without `CMD` it stops after 0.25 s, without `TELL` after 0.5 s, without `HOLD` at once |
| the fan is blocked (`fan-blocked`) | stops, alarm; the next press tries again |
| the program hangs (`program-hangs`) | the fan stops after 0.3 s, the watchdog brings the program back after 3 s, after 4 at the latest |

**What the transistor of the switch bears.** `nihilo` does not check the safe area of a transistor; this was done by hand, against diagram 3 of its sheet (Infineon BSC014N04LS, Rev. 2.7,
page 6). The rule: for every voltage add up the time above it, take the largest current meanwhile, and hold that against the line for that time. The last column is what the sheet allows
divided by what flows, at the tightest voltage and 25 °C at the case; in a handle of 60 °C three quarters of it are left.

| | current | energy | above 15 A | room |
| --- | --- | --- | --- | --- |
| a full pack closes onto 160 uF | 12 A | 10 mJ | - | 12 |
| short circuit there before the press | 10 mA | - | - | - |
| after the 5 mA have found nothing, before it closes | it does not close | - | - | - |
| while it closes, the worst of 13 moments | 92 A | 60 mJ | 0.15 ms | 2.0 |
| in a run, button held or not | 148 A | 10 mJ | 0.08 ms | 2.9 |
| in a run, with 20, 50 and 100 mohm left in it | 125, 95 and 69 A | 9, 5 and 3 mJ | 0.19 to 0.22 ms | 3.4 and more |
| a strand that touches again and again | 145 A, 134 A, then open | 8 mJ | 0.05 ms | 3.1 |

A short circuit of 5 mohm pulls the pack below 2.8 V, and the driver of the switch lets go; from 20 mohm on the monitor opens it. **The first circuit did not hold**: 1.4 ms after the driver
had let go it closed again, slowly, into the same short circuit, with 65 A, 96 mJ and a room of 0.65. Since then `dlet` holds the driver off as long as nothing stands at the output, and
only the program lifts it, with 5 mA, before each run.

Not played: a short circuit on this board itself, before the wires; one with a full or a nearly empty pack; a warm or a cold transistor; the monitor at the longest delay of its sheet, 0.105 ms
instead of 0.07, which by hand costs a tenth of the 2.0; a strand that touches more often; and a second fault, such as a transistor of the switch that is broken already. The cells bear 30 A
for good; what they bear for 0.1 ms their sheet does not say. The currents in this table are from runs with an earlier program. What was changed since acts before the switch closes or a second after it,
and these are over after 0.2 ms.

**A transistor of the motor board that breaks only half** leaks while its partner conducts, about half of the time, and the monitor, which waits for 22 A, does not see that. The motor board alone, in a
simulation of its own with every pulse, at 11.1 V, 16000 turns a minute and 1 ohm left:

| | out of the pack | what the motor board says that it takes | past the transistor |
| --- | --- | --- | --- |
| all sound | 2.16 A | 2.29 A | - |
| a lower one broken | 7.34 A | 2.28 A | 5.11 A, 53 W |
| an upper one broken, before that board looked for it | 7.7 to 7.8 A | 4.8 A | 5.23 A, 55 W |

- **A lower one the program of this board finds**: four times in a row, 250 ms apart, the pack gives 3 A more than the motor board says. The monitor does not measure more often, so it takes about a second. That
  ends the current; **it saves neither the transistor nor, perhaps, the solder under it.**
- **An upper one this board cannot be trusted to find**: it lifts what the motor board says as well, and only 2.9 to 3.0 A are left between the two. The motor board has to find it by its three currents, which
  then do not add up, and tells it as error 7.
- **Neither finds a lower one that leaks less than 3 A**, up to some 35 W in one place, as with 3 ohm left.

The motor board does not measure what it takes, it reckons it, by estimate to 5 %. When a first board has shown how good that is, the 3 A are the first number to lower.

**Four weeks in a drawer** take 13 mAh of 3000. The simulation finds 17.3 uA out of the two upper cells and 18.8 uA out of the lowest (`drawer`), and by the data sheets that is

| | typical | at most | |
| --- | --- | --- | --- |
| controller asleep, CH32V003 | 9.1 uA | not said | WCH, CH32V003 data sheet V1.8, table 3-8, slow clock on |
| regulator, HT7533-1 | 2.5 uA | 4.0 uA | Holtek, HT75xx-1 |
| monitor switched off, BQ76920 | 0.6 uA | 1.8 uA | TI, SLUSBK2I, 7.5 |
| driver of the switch switched off, LM74502 | 0.9 uA | 1.5 uA | TI, SNOSDE2, 6.5 |
| `rdown`, 2 Mohm across the lowest cell | 1.8 uA | 2.1 uA | 4.2 V at most |

The rest are diodes, and the moments every 6 s in which the watchdog is fed. Not counted: what ceramic capacitors leak.

## The way of 12 A

From `BAT+` through the two transistors to `MOT+`, and back from `MOT-` through the shunt to `BAT-`: a few millimetres each, on the component side. The other side has the signals and ground.
14 signals have to get past the four thick holes and the two transistors, and an area is what tracks leave over. So copper that no track can cut stands where the way is short:

- Each transistor brings a strip of bare copper beside its three sources (`packages/my/switch`), and the two strips face each other over 0.3 mm. Before, the wire between the two gates
  lay across that place, and all of the current went to the other side and back through one hole of 0.3 mm.
- `BAT-` and `MOT-` have a shoulder of bare copper towards the shunt, 2.2 mm wide.
- Ground says that it carries 12 A between `MOT-` and the shunt, so `MOT-` stands in full copper and not on four spokes. That joint takes a stronger iron, or a longer moment.

The table is of the layout of 28 December 2026, made with the currents and voltages of the scenarios. The narrowest place is the shortest cut that parts one end from the other. The kelvin are those of
IPC-2221 for a strip as narrow as that all along, by hand; the necks are 0.3 to 3 mm long and lie between large pads, and solved on the board all five together get 3 K warmer than the room at 12 A.

| | from | to | component side | other side | at 12 and 18 A | IPC-2221 | resistance | heat at 12 and 18 A |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `BP` | `BAT+` | first transistor | 3.3 mm | - | 3.6, 5.4 A/mm | 17, 43 K | 0.13 mohm | 19, 42 mW |
| `MID` | its sources | those of the second | 3.5 mm | - | 3.4, 5.2 A/mm | 16, 40 K | 0.02 mohm | 4, 8 mW |
| `OUT` | second transistor | `MOT+` | 2.7 mm | 2.7 mm | 2.2, 3.3 A/mm | 5, 12 K | 0.12 mohm | 18, 40 mW |
| `GND` | `MOT-` | shunt | 3.3 mm | - | 3.6, 5.4 A/mm | 17, 43 K | 0.03 mohm | 4, 8 mW |
| `BM` | shunt | `BAT-` | 4.4 mm | - | 2.7, 4.1 A/mm | 11, 27 K | 0.03 mohm | 4, 8 mW |

No hole between the two sides carries more than 0.6 A at 12 A.

`nihilo fab` also looks at what would be if the 12 A of ground came in at the USB socket or the clamp, and warns of that (`F029`). It is a guess. The scenarios show at most 8.7 A on average from
`MOT-` to the shunt, and 0.02 A at the socket. `nihilo fab --draft` does not know them, and tries other places because of that guess, for a quarter of an hour and more.

**What no copper of this board carries.** `nihilo fab` warns (`P013`) that nobody tells what flows in `C1M`, `C1P`, `C2P` and `C3P`, though they are made for 12 A. They are the ends of
the cells: the strips and wires within the pack. None of them has a pad on this board. What comes from them arrives through `BAT-` and `BAT+`, which are judged, and through `T1` and `T2`, 1.5 mA
while the cells are evened. It says the same of `VSYS`, made for 1 A: that is the output of the converter in the charger, on which here only two capacitors and the charger itself hang, so 64 mA are the most.

**27 A for a second** is what the monitor lets pass before it opens (`too-much`). The holes say 13 A for good, by estimate for wires of 0.75 mm2, so `nihilo fab` warns of them (`P012`); that
these wires bear a second of it is arithmetic: 21 mohm a metre make 15 W a metre, which warms copper of 6.7 g by 6 K.

## Size and price

20 x 102 mm, 1 mm thick, 5.2 mm with its highest part, 112 parts on one side. For one device at 100 pieces `nihilo fab --draft` counted 28.07 USD without
shipping and taxes, before the attacks added six parts, of 0.14, and six part numbers, of 0.09: 20.97 for the three cells, 4.56 for the parts on the board, 0.35 for thermistor and sheet, both estimates, and 2.19 for the bare board, its
assembly and the soldering by hand. Not in it: the wires, the strips that join the cells and the handle.

**70 um of copper** and not the usual 35, for the 12 A. Nihilo does not know what a factory asks for it, so **the price above is without that surcharge**.
Gold (`finish enig`) and 1 mm are what the slim board with its bare rings asks for; at some factories that takes the dearer kind of assembly.

## What is not proven

- **The attacks of `nihilo redteam` were all made once, in the night to 2 January 2027, and found faults of the board.** What was changed for them:
  - Plus and minus shorted or exchanged while the charger had just filled the 20 uF at `VOUT` sent 26 A through `qsafe` and `qchg`, which bear pulses of 20. `rsoft`, 0.1 ohm, is for that. It costs 56 mW while it charges
    with 0.75 A. `cshut` keeps `qchg` shut when a contact in the pack comes back.
  - A joint of the pack that opens under 20 A throws its ends 20 V below ground and 30 V above plus until the arc takes the current. 24 V then stood at gates that bear 20, and 31 V across a transistor of 30. `clow` holds the gates,
    and `q1` and `q2` are BSS84 of 60 V now, with half of the resistance of each thin wire on the side of the wire. At `T1` that is 600 ohm in all where it was 1 kohm, so that `q1` stays on while the monitor loads an empty cell.
  - With the wire `T1` off, leakage lifted an input of the monitor to 7.64 V, and it bears 7.2. `rdown`, 2 Mohm, holds it down for 2 uA of the lowest cell: 19 uA in the drawer where it were 17, and 20 are what `drawer` allows.
  - With a slow oscillator in it the watchdog took 10 s to end a program that hangs. It is set to 2.5 s now while the program is awake, 2.9 as a rule and 3.8 at the slowest; asleep it has its 7 s as before.
  - Controller and monitor have a clock each. With that of the controller 2.2 % fast, the program looked just before the first numbers were there, and the fan started 0.25 s later. It now asks the monitor whether it has new ones.
  - An alarm is told within a second and no longer in 1.2: with a clock that is 2 % off it came too late for `waits-until-it-is-cooler`.
  - With every tolerance at its upper end the pack gave 15.16 mA with five lights on, and 15 are promised. The lights have 300 ohm now and not 220: by that they shine about a quarter weaker, which nobody has looked at.
  - The stand-in for the motor board did not take the text that the attacks send into it, and might have anything from 20 uF to 1 mF. Its parts give 43 to 173 uF, and that is now its range.
    `runs-empty` tells levels apart that lie 10 mV from each other, as much as one monitor reads beside another, so it says that this one reads right, and `runs-empty-by-a-low-reading` has one that does not.
    **A motor board with 1 mF does not start**: 5 mA do not lift that much to 1.5 V within the 0.3 s after which the program takes it for a short circuit.
- **With the first cell reversed** the gates of `q1` and `q2` rested at -1.7 V, where one piece conducts and another does not (`R010`), and the resistors at CC1 and CC2 bear 7 kV for the moment of a spark of 8 kV; whether a 0603 made
  for 75 V survives that, nobody has told (`R020`). The contacts of the cells and of the motor board were not struck: they are bare copper inside the handle.
- **The whole `nihilo fab` was run twice on 28 December 2026, and gave no package.** The first layout had real faults: `MID` went through one hole, and bare pads of `MID`, `gate.GATE` and `PUMP` stood
  0.27 mm apart, where 0.65 are asked for. In the second run all scenarios and the seven attacks passed, and two errors were left, both of the judge and not of the board. 4.6 A in the narrow ground were
  the current of `shunt-bridged`: it goes through the drop of solder, from hole to hole, and the judge did not know the drop. Since then the drop is a part of its own. And 0.76 V as the low level of
  `BUS_SCL` is not one: the wire rests at 10 mV, and that is where each of the 1738 rises in `charges-at-1a5` begins. The program took for a level where a rise happened to be when the charger began a pulse. Nihilo has been
  repaired since, and the scenario now says 10 mV. The whole `nihilo fab` has not been through with it yet.
- **What the judge of copper does not see**, by hand and with this layout: of the current from `MOT-` a twelfth comes in by the thin ground wire beside it, 1 A at 12 A, and warms its way to the shunt by 0.1 K.
  When it charges 0.7 A go from the shunt through the narrow ground to the charger, 0.9 K, and 1.2 A from there to the socket, 0.1 K.
- **Ground is one point in the simulation, and is not one on the board.** Between `MOT-` and the clamp `tvs`, the controller and the charger ground is narrow, 0.3 mm in places and 34 mohm by the layout. The 0.7 A of the charger lose 17 mV there. But when
  the switch opens a short circuit the wires to the motor still carry 148 A, and what the two transistors do not take of it while they open goes on through the clamp and that ground, for some 10 us. By hand the ground of the
  controller then moves by a few volts against that of the motor board, 5 at the worst, and that copper gets a few kelvin warmer. The clamp cannot stand beside the holes, for there the shell has no room for it. Nobody has played this.
- **The two boards have never run together.** Here a stand-in answers for the motor board, and a broken transistor is a resistor that lies across its supply all the time. Error 7 of the motor board was not
  played here; the program treats it like its other errors, and of those the blocked fan was played.
- **The short circuits that were not played**, and that the safe area was judged by hand: above.
- **Inputs between their two levels.** Eight times `nihilo sim` warns (`S006`) that an input was for a moment where its sheet promises neither high nor low, and another piece might see it otherwise. Six times it is a
  pin of the controller in the moment in which the program lets go of it, and the program does not read it then. Once it is `TELL`, when the motor board loses its supply in a short circuit: a wrong letter there spoils a line, and the program drops
  lines that it does not understand. Once it is the input that lets the driver of the switch work, in the short circuit while it closes: another piece may let go a little earlier or later. That is an argument and no test.
- **The board in its jig**: there is no room for contacts on `T2`, `TELL` and, depending on the layout, `HOLD` or the 3.3 V beside it, so the test of a finished board does not reach them (`Q008`).

## What nobody has measured

- **Everything**, for a start: no board exists. Whoever builds the first one connects a laboratory supply with 0.5 A in place of the cells before anything else.
- **How warm the cells get.** The simulation leaves it out. By arithmetic with 20 to 30 mohm a cell, a run at full speed until the pack is empty makes them 30 to 45 K
  warmer if no heat leaves the handle, and 12 A for the quarter of an hour that the pack has them 60 to 90 K: the thermistor would end that run at 60 °C.
- **A port or charger of 0.5 A: slow, against the letter of the rule, and unproven.** 1 Mohm at `ISET` asks for 0.09 A, and what the pins of the controller leak adds up to 0.09 A
  more. The sheet of the IP2326 shows resistors for 0.5 to 1.5 A only, and does not say how it steps up with less. In its model it takes 0.4 A on average, in bursts of 1.2 A
  for some microseconds; an adapter with its capacitors bears them (`charges-at-an-old-port`), but USB 2.0, 7.2.1, calls the current of a port a limit and not an average.
- **The plug pulled while it charges.** The coil of the charger then swings, and without `dlx` its pin `LX` goes to 0.58 V below ground for 26 ns. The sheet (IP2326 V1.11, page 3) allows
  0.3 V and no time beyond. With `dlx`, a Schottky diode from ground to `LX`, it is 0.20 V, at 25 °C and with a capacitance at `LX` that is an estimate.
  It hangs on the forward voltage of the diode, which falls by about 1 mV for each degree: by that slope it would be 0.23 V in a blower at 0 °C. The diode is a PMEG3020ER of 2 A for a tenth of that: with a B5819W of 1 A it was 0.29 V,
  0.301 in an attack on the port, and beyond the limit in the cold. Nobody has simulated the cold, and the first board has to show it on an oscilloscope.
- **How fast it charges to the end.** The hours above are the charge of the cells over the current that the resistors set, and some more for the end, where the current sinks.
- Guesses in the simulation: 0.3 uH for the wires of the pack and as much for those of the motor, 110 uF on the motor board (40 to 180 in the attacks) and that 5 mA lift them to
  1.5 V, 30 mohm by which the program judges a cell under load, and what the fan takes (k = 3.06e-9 Nm s2).
- A cell broken inside, a pack that falls, water, dust, sparks from a sleeve: nothing of that was looked at. There is no fuse beside the switch: `BAT+` has
  current as soon as it is soldered, and nothing opens what goes wrong before the two transistors, or when one of them has broken through and the motor board as well.
  Whoever makes more than one puts a fuse of 25 A into that wire, close to the cell.
- It has no approval for anything. A pack like this may not go by air without the tests of UN 38.3.
