# To be measured on the first one built

Every number of this machine comes from data sheets and arithmetic; nobody has measured one. These few replace the largest guesses.

**What it takes**: scales to 0.1 g, a kitchen scale, a thermometer that measures by infrared, two thin thermocouples, an adapter from USB to serial lines of 3.3 V. The motor board says on its
line to the handle, 115 200 baud, every 50 ms what it does: `s` turns a minute, `a` amperes out of the pack, `v` volts of the pack, `t` °C at its thermistor, `e` the error. Listen there; connect ground
and the receiving wire only.

Glue one thermocouple between the windings of the motor and one on the warmest place of the motor board, between the shunt in the middle and the transistor beside it,
before the stator goes in; their wires leave through the hollow vane with the others.

| | what | how | the sums say | where the number goes |
|---|---|---|---|---|
| 1 | the motor | before anything is ordered: diameter of its base, depth of its threads, where its wires come out, whether air gets through its base | 26 mm, 3 mm, above, yes | `base()` in `plan/blower/tube.py`; if no air gets through it, the motor gets much too warm: ask again |
| 2 | weight | wheel, spinner, washer and nut together; then the whole blower | 8.0 g; 325 to 340 g | `link wheel` in `hw/main.nhl`: `mass from body and` what it weighs more, or `mass` with numbers; `inertia` in `drive/packages/my/fan/package.nhl`, by the same share; "What is a guess" in [README.md](README.md) |
| 3 | the motor alone | on the stator, without its wheel, 26 400 rpm for ten seconds: `a` times `v` | 18 to 20 W | `drag`, `drag-speed` in `drive/packages/my/motor/package.nhl`; `DRAG`, `DRAG_SPEED` in `drive/fw/motor_heat.c` |
| 4 | speed and current | with the wheel, below the steel pot, each of the four levels and full speed: `s`, `a`, `v` | 60 to 75 W at 26 400 rpm | `k` in `drive/packages/my/fan/package.nhl` |
| 5 | thrust | blower on its side in a light stand on the kitchen scale, outlet up, inlet 15 cm above the pan: what the scale shows more | 1.5 N, 150 g, at 26 400 rpm | "Air for the motor board" and "The air" in [plan/blower](../../plan/blower/README.md) |
| 6 | the bell after 75 s and after 5 minutes at full speed | see below: stop, take the guard off, aim through the opening of the spinner within 20 s; the thermocouple in the windings all the time | 25 to 80 K above the room, windings 43 to 120 K | `k-w` in `drive/packages/my/motor/package.nhl`; `HEAT_K_W`, `WARMEST_ABOVE`, `WARMEST` in `drive/fw/motor_heat.c`; "How warm the motor gets" in plan/blower |
| 7 | the warmest place of the motor board | in the same run, beside `t` | 15 to 30 K above the room, up to 12 K above `t` | `WARM` in `drive/fw/main.c`, from which on the board takes less |
| 8 | no air | 12 000 rpm, a flat plate on the inlet, half a minute: `a` against that of line 4, and how fast the windings warm up | a third more torque | `shut` in `drive/packages/my/fan/package.nhl`; `HEAT_STILL_K_W` in `drive/fw/motor_heat.c`; whether the program can tell an empty bag by its load |

**For line 6** the program must not slow down, and by itself it does after some 38 s. For these runs only, set `WARMEST_ABOVE` and `WARMEST` to 200. Then the thermocouple in the windings is all that
protects the motor: watch it, below the steel pot, and switch off at 115 °C. Begin with 30 s, let it get cold, then 75 s, then five minutes. Set both numbers back afterwards.

**Stop at once** when the bell comes above 100 °C: nobody knows what its wheel bears there. If line 6 stays below 100 °C in the warmest room the blower is meant for, the limit of full speed may go; if not, it stays.
