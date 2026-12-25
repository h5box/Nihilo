# Machine B, the board of the brushless joint, tried by somebody who has not built it

25 December 2026, `examples/joint24` of edd4fd5d9. The tester had the page docs/JOINT.md, the program, ngspice, the makers' datasheets, and nothing from those who built the board. The work goes on:
this is what is written down so far, and the report below it is the tester's own text. `mine/`, `own/`, `spice/`, `ds/` are places in the tester's directory; the changed copies of the device come here when they are done.

## What follows from it

| | what is decided | whose | by |
|---|---|---|---|
| H1, H2, W2 | A load of about 1 kohm on the stop line of every board, or something better, shown with both scenarios of the tester; the two scenarios stay in the source and are played from then on. The hub's contact and its series resistor are calculated again for six boards | `joint`; hub: `arm`; proof of the whole arm again: `dynamics` | ninth, else tenth |
| H3 | The firmware brakes as soon as the line opens, ENABLE goes some 0.2 s later by itself; no single part that fails may keep it up. Page: how far it turns on | `joint` | tenth |
| F1..F5 | The sentences say what is true; fault 15 is told for either way | `joint` | ninth, else tenth |
| W1 | Said on the page with the numbers, and the ideal edges of `phase-to-ground` named; a place for a diode only if it costs nothing | `joint` | tenth |
| W3 | Pin 4 of the bus plugs bears no motor current: what limits it at 32 V, or a sentence that this wire is not protected | `joint` | tenth |
| W4 | A free pin to EN/UVLO, so that the firmware can take a broken bridge off the supply | `joint` | tenth, if the board is laid out again anyway |
| W5 | A watchdog that bites within a millisecond while the motor turns, fed by the current loop | `joint`, with `stm32-motor` for the driver | tenth |
| W6 | Sentences | `joint` | tenth |

## The report

## Would burn or hurt

**H1. A solder bridge between two neighbouring pins of the controller, and the emergency stop does nothing any more, in neither of its two ways.**
`main.nhl` (at `rwatch`) says "one broken part between the line and ENABLE leaves that way, one in this way leaves the other". That is not so: both ways hang on the
same line through 10 kohm each, and the line has no load but 2 x 110 kohm. If PERMIT (PC13, pin 2 of the LQFP48; its neighbour, pin 1, is VBAT on 3.3 V)
is tied to 3.3 V, it feeds the open line backwards through `rwatch`: 3.3 V x 110k/(10k + 110k) = 3.0 V on STOP, 2.75 V at `edge.A`. The inverter lets go only
below 0.84..1.16 V at 3 V of supply (SN74LVC1G14, SCES218, table 5.5), which is 0.95..1.29 V at 3.3 V. So both ways read "closed".
*Shown* with `nihilo -C mine sim way-permit-high`: 2 Nm at a held shaft, PERMIT tied to 3.3 V at 170 ms, the contact in the line opens at 200 ms:
ENABLE stays at 3.299 V, the torque of the motor at 1.20 V = 0.12 Nm (2 Nm at the joint), the joint answers "running, fault 0" at 220 and at 260 ms.
The line is common to the chain: 10 kohm from 3.3 V hold it up for the neighbours too (6 joints: 3.3 x 10k/20k = 1.65 V, 1.5 V behind the divider, still above 1.29 V).
The device's own scenario `stop` cannot see it: it does not open the line, it drives it to 0 V with a source that has no resistance (`set chain.volts 0V`).
*Repair*: one resistor per board, `STOP -- rload: Res(1k) -- GND`: 0.3 V are then left on the line, 3.3 mA flow through whoever closes it, which a contact likes better than 60 uA.

**H2. The line of the stop touches CANH in the cable: the bus goes on working, nobody notices, and the stop is dead in every joint of the chain.**
While it is closed the line holds CANH at 3.3 V; the bus works like that (CANL follows through 60 ohm, a dominant bit pulls it down). When it opens, the
transceivers hold it: recessive 1.5..2.25 V, 1.9 V typical, out of some 7 kohm (TCAN3414, SLLSFS8A, table 5.8 and figure 7-3), hence 1.45..1.55 V at `edge.A`, above the 0.95..1.29 V at which the inverter lets go.
*Shown* with `nihilo -C mine sim way-stop-canh`: ENABLE stays at 3.299 V and 2 Nm go on after the contact has opened; commands and answers keep coming.
JOINT.md says that it is a single line, but not that this fault hides while everything works. (At the plug the neighbour of STOP is CANL: that short stops the bus at once, which is the good
direction; in a squeezed cable all four lie side by side.)
*Repair*: the resistor of H1 pulls a recessive CANH down to 0.3 V.

**H3. After an emergency stop nothing brakes: a joint at speed flies on, an arm that is held up falls. JOINT.md does not say it.**
*Shown* with `nihilo -C mine sim stop-speed`: the line opens at 19.4 rad/s of the joint; 80 ms later it has turned by another 1.51 rad (87 degrees) and still does 18.8 rad/s.
With an arm of 0.1 kg m2, 19 J and 0.19 Nm of friction at the joint, that ends after some 100 rad, which means at a wall or a person. Silence, heat and a lost encoder are braked with up to 8 Nm
(`silent = JOINT_DAMP`); the one case in which somebody has hit the red button is not. JOINT.md: "Open or cut takes the gates away", nothing more.
*Repair*: a stop that brakes first and lets go afterwards (category 1 of IEC 60204-1): the firmware damps as soon as it sees the line open, the way through ENABLE gets some 0.2 s
of its own delay (it has 10 us now). Until then a warning in bold in JOINT.md and in the first switch-on.

## Would not work

(not yet written)

## False statement

**F1. "One broken part between the line and ENABLE leaves that way, one in this way leaves the other"** (`main.nhl` at `rwatch`; JOINT.md, "The board"): see H1.

**F2. Fault 15 is "one of two ways to stop does not work"** (JOINT.md, table of faults). It tells the loss of one of them only. `period()` in `fw/main.c` counts
`open` where PERMIT reads low; if PERMIT never reads low, `unguarded` is never looked at. A cut or dead PERMIT therefore shows as fault 1
instead of 10 at the next stop, and nobody is told that only one way is left. *Repair*: `tripped` without an overcurrent while PERMIT reads high for 1 ms is 15 as well.

**F3. "It is within 5 % after five periods, 0.25 ms"** (JOINT.md, "Current loop"). With the page's own rule (gain 1/(1 + sqrt 0.5)^2 = 0.343, half a period of delay) the
error after k periods is (1 + k) x 0.4142^k: 14.7 % after 4, **7.3 % after 5**, 3.5 % after 6 periods. So 6 periods, 0.30 ms. (Recurrence written out in numpy, same numbers;
the page's own bench with a switching bridge says 0.35 ms.)

**F4. "10 A for good"** (`main.nhl` line 1, README). Not in a room of 40 C and not behind a motor.
The motor alone: 1.5 x 10^2 x 47 mohm = 7 W cold, 8.7 W hot, x (4.55 + 0.5) K/W (numbers of `motor/brushless`) = 84 C at the winding; the firmware takes current back from 65 C on,
so it settles at 8.9 A. The board: 2.7 W on 0.1 W/K is right for a disc with air on both faces (4.5e-3 m2 each, 11 W/m2K); behind the motor one face looks at a housing of 76 C from some 5 mm
(radiation 7 + air 5 W/m2K on 3.1e-3 m2 = 0.037 W/K): (2.7 + 0.037 x 76 + 0.05 x 40)/0.087 = 86 C, where the firmware gives nothing any more (`board_hot` 85). An estimate, +-10 K, but far from "for good".
JOINT.md says that nobody has calculated the motor beside it; the headline does not.

**F5. "Two of the same number .. neither can be reached"** (JOINT.md, first switch-on 3). Both are reached: both hear `0x101` and both obey, and their answers collide only if they start within the same
microsecond. Whoever writes `node` = 5 to number 1 renames both, and "calibrate" turns both motors. The advice (one at a time) is right, the reason given makes the wrong picture: it is dangerous, not deaf.
(By the page's own frames; not simulated.)

## Weak

**W1. A hard short of a phase to ground goes beyond the limits of the driver's pins before it is switched off.** The driver waits 4 us (tOCP, DRV8323 7.5). With half a metre of wire (0.5 uH, 15 mohm)
the current rises by 48 A/us; ngspice with the transistor fitted to its datasheet (`spice/short.cir`, 240 mA of gate current) says 270 A when the transistor opens, 64 V across it (it avalanches, 60 V part,
580 mJ allowed, about 0.5 mJ taken: fine), but -7 to -11 V at SHx and -4 to -7 V at SPx for some tens of ns; allowed are -7 V and -3 V for 200 ns (SLVSDJ3D, 7.1). It may survive or not. The program's own
scenario `phase-to-ground` has ideal edges and cannot see it. *Cheap help*: 10 ohm in series with SPx/SNx and SHx is not possible on SHx without moving the trip level; a footprint for a Schottky diode from SHx to
PGND near the driver, or accept it and say so.

**W2. The contact of the emergency stop switches 60 uA** (3.3 V on 55 kohm). Silver contacts want milliamperes; a wet connector with 100 kohm across the open contact leaves 3.3 x 55/155 = 1.17 V on the line, 1.06 V
at the inverter, which may stay closed down to 0.84 V. The resistor of H1 repairs this too.

**W3. A joint whose plug is wired the wrong way round, or whose minus is loose, in a chain that shares the bus.** The source says "a plug the wrong way round stays outside". The ground of the bus does not: pin 4 is at 0 V, the
board's ground at 24 V, between them only the resettable fuse. 24 V / (0.22 ohm + 0.1..0.2 ohm of contacts and AWG 28) = 60..75 A for some milliseconds through a contact made for 1 A; types with the same ratings are allowed 40 A
(Vishay PPTC1210E3050V30, doc. 29257: Imax 40 A at 30 V). At 32 V, while others brake, it is also above the 30 V that the fuse bears.

**W4. Nothing on the board can take a broken bridge off the supply**, although the part for it is there: `let_in` has an enable (EN/UVLO) that no output of the controller reaches. One small transistor from a free pin to EN/UVLO would let the
firmware open `guard` and `pass` when the gate driver goes on reporting a fault, instead of waiting for a fuse of 15 A in a cable.

**W5. The chip stands still.** The last duties stay until the watchdog bites, HAL_STORE_MS + 100 = 155 ms (146..168 ms with the tolerance of the slow clock). My own model of the motor (`own/hang.py`, dq equations,
50 mohm, 28.6 uH): from 300 rad/s 70 A are reached after 0.8 ms and the gate driver switches off; from 100 rad/s 63 A flow, which the driver lets pass, the joint stands within 4 degrees with up to 27 Nm in the gear (unsaturated),
three times `torque_max`, and 41 A stand in the winding until the reset. Nothing burns; a printed gear may break. A window watchdog of 1 ms that is fed by `period()` would end it earlier.

**W6. Small.** 120 ohm for the end of the bus is an 0603 of 0.1 W behind a switch rated 12 V, on lines that "may touch 24 V by mistake": 115 mA of a sending node make up to 1.6 W in it for as long as it sends.
The six 10 uF of 50 V in 0805/1206 have some 2 to 3 uF left at 24 V. No split termination, no choke in the bus.

## Friction

(not yet written)

## Tried and found good

(not yet written)

### The circuit against the datasheets (referee: the maker's PDF, read in `ds/`; my own arithmetic)

| part | what I checked | verdict |
|---|---|---|
| DRV8323H (SLVSDJ3D) | pinout; MODE to AGND = 6x PWM; IDRIVE open = 120 mA up, 240 mA down; GAIN open = 20 V/V; VDS strap 22k in parallel with 100k = 18.03k = 0.13 V; CAL used after wake-up; nothing at SPI; VREF 3.3 V | as the tables of the datasheet ask |
| its trip level | 0.13 V / 1.2..1.45 mohm = 90..108 A cold; / 1.8..2.2 mohm hot = 59..72 A; 20 A for seconds is 3 times below, trip of the firmware 32 A below it | good |
| its charge pump | 3 upper gates x 89 nC x 20 kHz = 5.3 mA of 25 mA | good |
| sense amplifiers | +-1.65 V / (20 x 2 mohm) = +-41 A; linear to 0.25 V from the rails = +-35 A; trip at 32 A lies inside | good |
| settling | tSET 0.6 us; low side on for 2.5 us at 95 % duty, sampled in the middle of it | good |
| dead time | driver's own handshake waits until the other gate is off (430 ns in ngspice), 200 ns of the timer lie inside it; ngspice: never both gates above 3 V, 260..297 ns between them | no shoot-through |
| BSC014N06NS (rev. 2.6) | 60 V at 33 V of supply; ngspice with the maker's charges: 43 V peak at 24 V and 20 A with 20 nH of loop, 44 V at 33 V with 10 nH | good |
| shunts 2 mohm | 20 A for seconds 0.8 W, 10 A 0.2 W, rated 3 W | good |
| hybrids 3 x 100 uF 50 V | ripple by Kolar's formula 4.6 A at 10 A of amplitude, 1.5 A each of 1.6 A at 125 C | good; at 20 A 3.1 A each, only for seconds |
| LM74502 | on 9.8 V (9.2..10.4), off 9.0 V (8.1..9.8); 60 uA into 22 nF = 2.7 V/ms = 0.98 A into 360 uF; VCAP 220 nF is more than ten times the gates; reversed plug: gate held at the source inside the chip | good |
| its transistor while the capacitors fill | 24 V x 0.98 A falling to 0 within 9 ms, 0.105 J; diagram 3 of the datasheet read off at 24 V: 5.9 A for 1 ms, 1.1 A for 10 ms (25 C) | margin about 2, about 1.4 at 70 C |
| LMR16030 | 0.75 V x (1 + 47/8.3) = 5.00 V; (42904/47)^(1/1.088) = 526 kHz (the comment in `main.nhl` has the bracket in the wrong place) | good |
| TLV70233 | 1.7 V x about 80 mA = 0.14 W, some 28 K above the board | good |
| AS5047P (v2-00) | 3.3 V mode: VDD joined to VDD3V3; SPI 10 MHz, mode 1, parity and error flag used; pull-up makes a cut data line invalid | good |
| TCAN3414 | STB and SHDN on ground = normal mode; 3.3 V; +-58 V | good |
| STM32G431CB (DS12589) | pins 7, 12..20, 25..36 against table 12 and 13: TIM1 CH1..3 on PA8..10, CH1N..3N on PB13..15, BKIN on PB12, FDCAN1 on PA11/12, SPI1 on PB3, PB5, PA6; 100 nF at NRST, pull-down at BOOT0 | good |

## What I could not try

(not yet written)

## Sources

(not yet written)
