# Machine B, the board of the brushless joint, tried by somebody who has not built it

25 December 2026, `examples/joint24` of edd4fd5d9. The tester had the page docs/JOINT.md, the program, ngspice, the makers' datasheets, and nothing from those who built the board. The report below the table is the tester's own text, finished at
05:47 UTC. Of the tester's directory only this is here: `tools/make_mine.py` and `tools/make_short.py` write the changed copies `mine/` and `short/` out of `device/`, a copy of `examples/joint24` of that commit laid beside them (`fix` as argument: with the load on the stop line). They write into directories that are there: `cp -r device mine; cp -r device short` first, `mine-fix` and `short-fix` with `fix`;
`own/` and `spice/` hold the tester's own models, `trace/` the smallest device that shows a watchdog biting inside an interrupt.

## What follows from it

| | what is decided | whose | state |
|---|---|---|---|
| H1, W2 | A load on the stop line of every board, larger resistors in front of the two pins that look at it, a load at whoever drives the line; the tester's fault stays in the source as a scenario | `joint` | on its branch: 10 kohm for each board, 47 and 100 kohm in front of the pins, 2 kohm at the hub (0.6 V at most are left, not 3.0 V) |
| H2 | The tester's scenario (line touches CANH, then opens) in the source, with the 2 kohm of the hub in the bench; for a hub and six joints the calculation on the page | `joint` | tenth |
| H3 | The firmware brakes as soon as the line opens, ENABLE goes some 0.2 s later by itself; no single part that fails may keep it up. Page: how far it turns on | `joint` | tenth |
| **H4** | While the encoder says that nothing moves, the firmware compares the voltage it gives with R x i: more than 1 V too much for some milliseconds is fault 6. `angle-frozen` in the source. Page: which magnet, and to pull at it before the first current | `joint` | tenth |
| F1..F5 | The sentences say what is true; fault 15 is told for either way | `joint` | F1 done, the rest with the ninth or the tenth |
| W1, W3, W6, W10, W13, W14 | Sentences with the numbers on the page; the place for a diode or 10 ohm only if it costs nothing. "Look at GLx and SPx of the first board at 20 A before you build the others" stands in the first switch-on | `joint` | tenth |
| W4 | A free pin to EN/UVLO, so that the firmware can take a broken bridge off the supply | `joint` | tenth, if the board is laid out again anyway |
| W5 | A watchdog that bites within a millisecond while the motor turns, fed by the current loop | `joint` | tenth |
| W7, W9 | A track of its own to VDRAIN, if the layout takes it; else the numbers on the page | `joint` | tenth |
| W8 | "No washers", or 4 mm free of copper around the screws | `joint` | tenth |
| W11 | An order holds for 20 ms, not for 100, and the page names the number | `joint` | tenth |
| W12 | After a loss of the supply the joint is off until somebody clears it; if that breaks the hub of the whole arm, a sentence in bold instead | `joint` | tenth |
| the page | Pins of the plug of the bus, who gives the 3.3 V of the line, to which number "save" goes, what sticks out towards the motor, the comments with wrong sums | `joint` | tenth |
| the watchdog that bites inside an interrupt | the simulated chip does not come back; seen again with the program of the eighth merge: `nihilo -C plan/accept-b/trace sim trace` gives one answer of two, with the loop in `main()` it gives both | `cortex` | tenth |
| a plug pulled under current and put in again: S020 | known, stands in docs/STATUS.md | | not now |
| `fab --draft` writes pictures only; `--wave` has no window | list "Next" | | not now |

## The report

How to read it: every finding says what is wrong, why it matters, how I know, what I would do. Proof is a command, a formula with its numbers, or a datasheet with its page or table.
`mine/` is my copy of `device/` with another bench around the same board (`tools/make_mine.py` writes it from `device/`; the board itself is untouched but for links that are open unless a scenario closes them);
`short/` the same with shorter scenarios (`tools/make_short.py`), `short-fix/` that with the resistor of H1, `trace/` one whose lamp tells how far the firmware has started, `board2/` the copy whose board I looked at. `nihilo -C short sim NAME` plays a scenario,
`python3 tools/show.py logs/FILE.json NAME` prints what the runs in `logs/` measured.
"The program" is `bin/nihilo`.

## Would burn or hurt

**H1. One chip or one solder bridge, and the emergency stop does nothing any more, in neither of its two ways.**
`main.nhl` (at `rwatch`) says "one broken part between the line and ENABLE leaves that way, one in this way leaves the other". That is not so: both ways hang on the
same line through 10 kohm each, and the line has no load but 2 x 110 kohm. A point that is tied to 3.3 V behind either resistor feeds the *open* line backwards and tells the other way "closed":
3.3 V x 110k/(10k + 110k) = 3.0 V on STOP, 2.75 V behind the other divider. The inverter lets go only below 0.84..1.16 V at 3 V of supply (SN74LVC1G14, SCES218, table 5.5), about 0.95..1.29 V at 3.3 V; PC13 reads 1 there as well.
Two such faults, both ordinary: the first inverter with its input shorted to its supply inside; and PERMIT (PC13, pin 2 of the LQFP48) bridged to pin 1 beside it, which is VBAT on 3.3 V.
*Shown* twice, 2 Nm at a held shaft, the contact in the line opens, the hub goes on asking: `nihilo -C short sim way-edge-high` and `nihilo -C mine sim way-permit-high`: ENABLE stays at 3.299 V,
the torque at 1.20 V = 0.12 Nm of the motor = 2 Nm of the joint until the end, the joint answers "running, fault 0". (In `short`, where all comes earlier, it even begins to push after the contact has opened.)
The line is common to the chain: 10 kohm from 3.3 V hold it up for the neighbours too (6 joints: 3.3 x 10k/20k = 1.65 V, 1.5 V behind the divider, still above 1.29 V).
*Why nobody saw it*: the device's own scenario `stop`, and the trial of which `nihilo explain status` says "the motor let go within 10 ms each time", do not open the line, they drive it to 0 V with a source without
resistance (`set chain.volts 0V`). A contact that opens leaves it alone.
*Repair*: one resistor per board, `STOP -- rload: Res(1k) -- GND`. 0.3 V are then left on the line, 3.3 mA flow through whoever closes it, which a contact likes better than 60 uA. And let the scenario open the line instead of driving it.
*Tried*: `short-fix/` is the same board with that resistor (`logs/short-fix-f1.json`). `way-edge-high`: the firmware sees the open line, says fault 15 and gives no pulse. `way-permit-high`, `way-stop-canh` and `way-stop-canl` (H2, the last in `logs/short-fix-f2.json`): ENABLE falls within the millisecond in which the contact opens, no torque comes, and the bus works on.

**H2. The line of the stop touches CANH (or CANL) in the cable: the bus goes on working, nobody notices, and the stop is dead in every joint of the chain.**
While it is closed the line holds CANH at 3.3 V; the bus works like that (CANL follows through 60 ohm, a dominant bit pulls it down). When it opens, the
transceivers hold it: recessive 1.5..2.25 V, 1.9 V typical, out of 13..25 kohm per wire and node (TCAN3414, SLLSFS8A, VO(REC) and RIN), that is 3..6 kohm with a hub and one joint, against a load
of 55 kohm per joint. That makes 1.7 V on the line and 1.45..1.6 V at `edge.A`, above the 0.95..1.29 V at which the inverter lets go: the way without firmware is dead.
PC13 sees the same 1.45..1.6 V, between the 1.23 V that are surely 0 and the 1.88 V that are surely 1 (DS12589, table of the I/O levels: 0.39 VDD - 0.06, 0.49 VDD + 0.26): the way through the firmware is left to luck.
*Shown* with `nihilo -C mine sim way-stop-canh`: ENABLE stays at 3.299 V and 2 Nm go on after the contact has opened; commands and answers keep coming.
JOINT.md says that it is a single line, but not that this fault hides while everything works. *CANL, the neighbour of STOP at the plug, is no better*, `nihilo -C short sim way-stop-canl` (`logs/short-b4.json`): as long as the line is closed it silences the bus (arithmetic: CANL at 3.3 V leaves no difference to CANH; no frame falls into those 10 ms of the scenario), and silence stops the joints after 100 ms, which somebody notices. But when the line opens (played), the bus is alive again,
ENABLE stays at 3.299 V, the joint takes orders and pushes with 2 Nm: a machine that works only while the stop is pressed.
*Repair*: the resistor of H1 pulls a recessive bus down to some 0.3 V (tried for both wires, H1).

**H3. After an emergency stop nothing brakes: a joint at speed flies on, an arm that is held up falls. JOINT.md does not say it.**
*Shown* with `nihilo -C mine sim stop-speed`: the line opens at 19.4 rad/s of the joint; 80 ms later it has turned by another 1.51 rad (87 degrees) and still does 18.8 rad/s.
With an arm of 0.1 kg m2, 19 J and 0.19 Nm of friction at the joint, that ends after some 100 rad, which means at a wall or a person. Silence, heat and a lost encoder are braked with up to 8 Nm
(`silent = JOINT_DAMP`); the one case in which somebody has hit the red button is not. JOINT.md: "Open or cut takes the gates away", nothing more.
*Repair*: a stop that brakes first and lets go afterwards (category 1 of IEC 60204-1): the firmware damps as soon as it sees the line open, the way through ENABLE gets a delay
of its own (it has 10 us now): from 20 rad/s an arm of 0.1 kg m2 needs 0.33 s with 8 Nm, 0.85 s on a supply that takes nothing back (W14). Until then a warning in bold in JOINT.md and in the first switch-on.

**H4. An encoder that goes on saying the same valid angle, such as a magnet that has come loose from the shaft, is not noticed: the arm runs on without control, and the joint says "runs, fault 0, speed 0".**
*Shown* with `nihilo -C short sim angle-frozen` (`logs/short-b3.json`): the angle stands from 175 ms on while the joint does 8.3 rad/s. 80 ms later: "runs, fault 0", speed 0.00, 8 Nm asked for, up to 25 A in a phase, and the torque that it reports swings from 6.1 to 9.7 Nm, the sign of a rotor that
still turns under a current that stands still. *By my own loop and motor* (`own/frozen.py`): the torque goes back and forth between +8 and -9 Nm (-13 at full speed), nearly nothing on average, so that the joint runs out by 120 degrees with the rotor alone and by 320 with an arm of 0.1 kg m2, 185 and 475 from 16 rad/s,
and is still moving after a second. The hub sees a speed of 0 and pushes harder.
The status page of the program says that such an encoder "looks like a blocked rotor"; JOINT.md says nothing, and its fault 6 (angle and induced voltage) did not come within the 85 ms that I played. A magnet is glued on by hand, five times.
*Repair*: a blocked rotor needs R x i = 1 V at 20 A and not more; one that turns at 8 rad/s of the joint adds 2.3 V that alternate. Fault 6 as well when the voltage misses R x i by more than 1 V for some milliseconds while the encoder says 0. And in the first switch-on: pull at the magnet.

## Would not work

Nothing found in the circuit that would keep the board from starting, talking or turning the motor. Pin by pin against the datasheets it is right (table below), the first three steps of the switch-on work on the simulated board, torque is what kt x I says.

## False statement

**F1. "One broken part between the line and ENABLE leaves that way, one in this way leaves the other"** (`main.nhl` at `rwatch`; JOINT.md, "The board": "It does so in two ways"): not for the two faults of H1.

**F2. Fault 15 is "one of two ways to stop does not work", "open the line now and then: a stop that is never used does not tell that half of it is broken"** (JOINT.md). It tells the loss of one half only.
`period()` in `fw/main.c` counts `open` where PERMIT reads 0; if PERMIT never reads 0 any more (pin stuck at 1), `unguarded` is never looked at. The next stop then shows fault 1 ("too much current, or the gate driver") instead of 10,
and the one after that has a single way left without a word. *Repair*: a trip without overcurrent while ENABLE was commanded and PERMIT still reads 1 is 15, too.

**F3. "It is within 5 % after five periods, 0.25 ms"** (JOINT.md, "Current loop"). With the page's own rule (gain 1/(1 + sqrt 0.5)^2 = 0.343 per period, half a period of delay) the
error after k periods is (1 + k) x 0.4142^k: 14.7 % after 4, **7.3 % after 5**, 3.5 % after 6. So six periods, 0.30 ms. (Recurrence written out in numpy, the same numbers.) Further down the page itself says "within 5 % after 0.35 ms" for the bridge that switches.

**F4. "10 A for good"** (README, first line of `main.nhl`) holds in a room of 25 C, not of 40 C. The motor alone: 1.5 x 10^2 x 47 mohm = 7 W cold, 8.7 W hot, times (4.55 + 0.5) K/W (numbers of `motor/brushless`) are 84 C in the
winding; the firmware takes current back from 65 C on, so it settles at 8.9 A (at 25 C at 10.6 A). The board 5 mm behind that motor stands at 76 C then, 82 C if 10 A were forced (`own/warm.py`: 2.7 W, one face on 40 C of air, the other on the
housing of 70 C by 5.6 W/m2K of air and 7 of radiation), not at the 66 C of the page, which says itself that nobody has calculated this; at 85 C the firmware gives nothing any more. All in free air: a closed printed joint is worse.
*Repair*: write "10 A in a room of 25 C, 8 A at 40 C, in free air".

**F5. "Two of the same number answer over each other .. neither can be reached"** (JOINT.md, first switch-on 3). Both are reached: the command comes from one sender, both hear `0x101` and both obey; only the answers can collide, and those only when both start within
the same bit (then both repeat them in step until they fall off the bus, which is the case that the page means). Whoever calibrates "number 1" turns both motors, whoever commands it moves both arms. The advice (one at a time) is right; the reason given makes a dangerous state look like a dead one. (By the page's own frames, not simulated.)

## Weak

**W1. A hard short of a phase to ground goes beyond the limits of the driver's pins before it is switched off.** The driver waits 4 us (tOCP, DRV8323 SLVSDJ3D, 7.5). With half a metre of wire (0.5 uH, 15 mohm)
the current rises by 48 A/us; ngspice with the transistor fitted to its datasheet (`spice/short.cir`, 240 mA of gate current) says 270 A when the transistor opens and 64 V across it (60 V part in avalanche, 580 mJ
allowed, about 0.5 mJ taken: fine), but -7 to -11 V at SHx and -4 to -7 V at SPx for some tens of ns; allowed are -7 V and -3 V for 200 ns (7.1). It may survive or not. The program's own scenario `phase-to-ground` has no wire and cannot see it.
*Cheap help*: footprints for a Schottky diode from each SHx to ground beside the driver, and for 10 ohm in SPx/SNx; or accept it and say in JOINT.md that a joint that has seen such a short gets a new board.

**W2. The contact of the emergency stop switches 60 uA** (3.3 V on 55 kohm). Silver contacts want milliamperes; and a wet connector with 100 kohm across the open contact leaves 3.3 x 55/155 = 1.17 V on the line, 1.06 V
at the inverter, which may stay "closed" down to 0.95 V. The resistor of H1 repairs this too.

**W3. Plus and minus swapped in the cable of one joint of a chain.** The source says "a plug the wrong way round stays outside". The ground of the bus does not: pin 4 is at 0 V, the board's ground at 24 V, between them only the
resettable fuse. 24 V / (0.22 ohm + 0.1..0.2 ohm of contacts and thin wire) = 60..75 A for some milliseconds through a contact made for 1 A; a fuse of the same ratings may see 40 A (Vishay PPTC1210E3050V30, doc. 29257: Imax 40 A at 30 V).
At 32 V, while others brake, it is above the 30 V that the fuse bears. (My scenario `reversed` turns the whole supply round, there the plug does what the source says.)

**W4. Nothing on the board can take a broken bridge off the supply**, although the part for it is there: `let_in` has an enable (EN/UVLO) that no output of the controller reaches. One small transistor from a free pin to EN/UVLO would let the
firmware open `guard` and `pass` when the gate driver goes on reporting a fault, instead of waiting for a fuse of 15 A in a cable. The page says so honestly; the repair costs 3 cents.

**W5. The chip stands still** (endless loop in the interrupt, clock stopped). The last duties stay until the watchdog bites, HAL_STORE_MS + 100 = 155 ms, 146..168 ms with the tolerance of its slow clock. *Shown* with `nihilo -C short-fix sim hang-run`,
10 A at stall: the torque stays at 0.259 Nm of the motor for 165 ms after the chip has stopped, then the reset takes the gates away. By my own model of the motor
(`own/hang.py`, dq equations, 50 mohm, 28.6 uH): from 300 rad/s of the motor 70 A are reached after 0.8 ms and the gate driver switches off; from 100 rad/s 63 A flow, at which the driver may let go or not (W7); if not, the joint stands within 4 degrees with
up to 27 Nm in the gear (without saturation), three times `torque_max`, and 41 A stand in the winding until the reset. Nothing burns; a printed gear may break. *Repair*: a second, window watchdog of some periods, fed by `period()`.

**W6. The stall is tested at the angle that is kindest to the board.** All stall scenarios hold the rotor at 0, where phase U carries nothing and V and W 0.87 of the amplitude (SOURCE_V, SOURCE_W = 34.8 mV = 17.4 A at 20 A). At 30 degrees further one leg carries
all of it: a third more loss in its transistors and shunt. For the temperatures of the page that is a few kelvin, but the number is the best case, not the worst.

**W7. Copper takes a third to a half of the trip level of the upper transistors.** The source says "0.13 V across a transistor that conducts are 60 A when it is hot". Between the two points at which the driver looks (VDRAIN beside the chip, SHx at the
drain of the lower transistor) lie on the drawn board also 0.4 to 0.8 mohm of supply and 0.15 to 0.4 mohm of phase copper (`tools/vds.py`): 41 A in leg U, 44 in V, 48 in W when hot, 53 to 75 A cold. Still above the 32 A of the firmware and the 23 A that flow at
most, but the datasheet gives no tolerance at all for the 0.13 V. It asks for "a dedicated trace to connect to the common point of the drains" where the way is long (SLVSDJ3D, 11.1); here VDRAIN and VM share the plane. *Repair*: that track (`sense drv.VDRAIN at hv.D`), or 0.19 V.

**W8. A washer reaches 24 V.** Around the four M3 holes 3.2 mm are free of copper. The washer of an M3 screw is 7 mm wide (DIN 125): it lies 0.3 mm over the copper, on two of the four screws that is VBUS (24 to 32 V, at 62/62 mm on the side of the motor,
at 14/62 mm on the other), with nothing but solder mask in between, and the screw leads to the motor. *Repair*: 4 mm free, or "no washers" in JOINT.md.

**W9. The ways to the gates are long, thin and change the layer**: 30, 31 and 42 mm of track as wide as a signal's (0.13 mm on my drawing, 0.15 mm by the source's rule) with 2 to 4 vias to the upper gates, 9 to 20 mm to the lower ones; the datasheet wants
the loop short and "layer changes and vias .. avoided" (11.1). With 120 and 240 mA it does no harm: some 35 nH there and back x 0.24 A / 20 ns = 0.4 V, and ngspice with 35 nH loses the same 1.09 + 0.44 W. But IDRIVE cannot be raised on this board to save switching loss.

**W10. When an upper transistor takes over 20 A, the current that the lower diode gives back breaks off at 1.5 to 2.7 A/ns** (`spice/hb.py`, `slope.py`, `bump.py`: 7 to 20 nH of loop, 5 to 35 nH in the gate's way). Over the inductance between its source and ground that
lifts the lower gate to 2.6..5.4 V for 6 to 18 ns, above the threshold of 2.1 to 3.3 V, and puts 1.5 to 2.7 V on SPx for each nH that the shunt has (allowed: 3 V for 200 ns); at 10 A 3.5 V for 4 ns and 1.7 V. The loss of it is in the 1.10 + 0.44 W above, nothing is destroyed by it in the model,
whose diode is harder than a real one. But it comes back 20 000 times a second, and the program's scenarios cannot show it ("Tracks are ideal while the device runs: no resistance, no inductance", `nihilo explain status`). *Do*: scope on GLx and SPx of the first board at 20 A before the other four are used; places for 10 ohm between shunt and SPx/SNx;
if it is ugly, IDRIVE one step down (60 mA up; the rise then takes 270 instead of 130 ns).

**W11. When the hub falls silent the last order holds for another 100 ms.** *Shown* with `silent-speed`: last order at 175 ms (go to 20 rad/s, 8 Nm), the joint runs on from 8.5 to 19.2 rad/s and turns by 1.67 rad, 96 degrees, before fault 9 comes and it brakes. At `speed_max` that is 2 rad. JOINT.md speaks of
`JOINT_SILENCE` and names no number; `patience_s = 0.1` stands in `main.c`. A hub that sends every 2 ms does not need fifty lost orders. *Repair*: 20 ms, and the number in JOINT.md.

**W12. After a loss of the supply the joint moves with the next order, without being asked whether it may.** Faults live in RAM: also fault 10 of an emergency stop is gone after switching off and on. The device's own `remembers` expects it ("the supply goes, comes back, and
the joint pushes as before"), and in all of my scenarios it starts from power-on by an ordinary order alone: it answers within 45 ms of the 24 V and pushes after some 120 ms. A hub that streams on through a dip of the supply gets its torque or speed back at once; only orders with a stiffness wait,
for they need a reference. A reset by the watchdog comes to the same. JOINT.md does not say so. IEC 60204-1 (7.5) wants no start by itself when the supply returns, if that is dangerous. *Repair*: begin with a fault "was without supply" that wants action 1.

**W13. A supply that is shorted** (a crushed cable, a broken bridge of a neighbour): the capacitors of every joint in the chain feed it through the open input switch. `power-again`, in which the source itself falls to 0 V: 220 A out of one joint, 44 A of it through the fuse in the ground of the bus (40 A and 30 V allowed, 74 V
seen), until the switch lets go below 9 V. The program then finds -255 V at the plug, which I do not believe: the clamp (53 V at 11 A) and the breakdown of `pass` (60 V, 580 mJ) hold it at some -55 V. The LM74502 bears -65 V there, so it is near its limit. The status page of the program says that this
is not covered; JOINT.md does not. *Repair*: a fuse per joint, and that sentence.

**W14. On a supply that takes nothing back, and that is every ordinary one, the joint brakes with 2 Nm, not with 8.** *Shown* with `takes-nothing` (source behind a diode): asked for a stop with 8 Nm at 15.4 rad/s, it gives 1.4 Nm, 80 ms later still 12.3 rad/s. By hand the same: 20 A burn 1.5 x 20^2 x 50 mohm = 30 W in the
winding, more cannot go anywhere; 30 W / 15.4 rad/s = 1.9 Nm. An arm of 0.1 kg m2 needs 0.85 s and 11 rad from 20 rad/s to rest instead of 0.33 s and 3.3 rad. That holds for silence, heat and every other reaction called `DAMP`. JOINT.md says that it "burns what comes in the winding", not what is left of the brake.
*Repair*: that number in JOINT.md, a battery or a brake resistor at the supply of an arm.

**W15. Small.** 120 ohm for the end of the bus is an 0603 of 0.1 W behind a switch rated 12 V, on lines that "may touch 24 V by mistake": the 115 mA to which a sending node limits itself, shared by the two resistors of a bus,
are 0.4 W in each during every dominant bit, 1.6 W where only one is closed.
Of the 10 uF of 50 V in their small cases some 2 to 3 uF are left at 24 V (typical curves for X5R/X7R of that size). No split termination, no choke in the bus. The firmware asks the encoder for a field that is too weak, not for one that is too strong (MAGH).

## Friction

- **The plug of the bus has no pinout in JOINT.md.** Only pin 4 is named. From `main.nhl`: 1 CANH, 2 CANL, 3 STOP, 4 BUS_GND. Whoever makes the cable from the page guesses, and a crossed cable puts the stop line on the bus (H2).
- **Nobody says where the 3.3 V for the stop line come from.** No pin of the board gives them. A hub on 5 V logic would drive it with 5 V (which the inputs of the inverters bear, PC13 behind 10 kohm and a clamp as well).
- **Step 3 of the first switch-on: to whom does one say "save"?** The number changes with the write itself, before anything is saved: the reply still comes from the old one (`0x281`), everything after that has to go
  to the new one (`0x205` for 5; `first` shows it). Who sends "save" to number 1, as the page reads, gets no answer, switches off, and has a board with number 1 again.
- **The magnet** is "0.5 to 2.5 mm above the encoder" without a strength or a size; the AS5047P wants 35 to 70 mT at the chip (datasheet, figure 6). One line with a type (say 6 x 2.5 mm, NdFeB N35H, diametral) saves an evening.
- **Pins that stick out.** Plug, wires and electrolytics are through hole; their ends point at the motor 1.5 to 2 mm behind the board. JOINT.md gives the height of the magnet, no distance for the rest of the board.
- **The board does not come out of its source in a time that one waits for.** `nihilo fab --help` says of `--draft` "a minute or two". Here (four cores that others use, too) the default of eight attempts was not through after 7.5 minutes of processor time and an hour and more on the wall:
  it finished the first round and went on with other places. `--effort 1` said three times "1 connections are missing; trying more room between the parts" and names neither the net nor the parts. With 0.127 instead of 0.15 mm the same source is through at the first attempt. The rule of 0.15 mm leaves no room
  for a change late in the day (such as the resistor of H1): try it tonight, not on the day of the order.
- `main.nhl`: the comment "42904 / 47^(1 / 1.088) = 526 kHz" gives 1246 as it stands; meant is (42904/47)^(1/1.088) = 526. "Reads as ones, which the parity does not let pass": sixteen ones have even parity and pass; it is the error flag (bit 14) that stops them, as the firmware says.
- `nihilo faults` names what may break but does not try it; the scenarios have to be written by hand, one by one.
- A `Short` between V3V3 and an open-drain net is refused (C021), so a wire that sticks high needs a trick (cut the wire, tie its far end).
- `nihilo sim --wave` writes some 30 MB per net and 0.3 s for anything that switches; a window (`from .. to ..`) is missing.
- `main.nhl` line 638 says of `ten-amps` "2.6 Nm at the joint"; the frame that it sends asks for 410 x 0.01 Nm = 4.1 Nm at the joint, that is 10 A (10 A x 0.0273 Nm/A x 15 = 4.1 Nm), as the table in JOINT.md says.
- **The simulator gives up when the plug is pulled while current flows and is put in again** (`comes-back`): error S020, "no solution after 0.148 s: its equations do not even hold for the next picosecond", with 51 nets and no hint. I went round it by switching the supply itself to 0 V and back (`power-again`).
- **Step 1 limits the supply to 0.5 A, the input switch lets in 1 A** (60 uA into 22 nF, 360 uF behind it). So the laboratory supply goes into its limit for some 10 to 20 ms and may dip below the 9 V at which the board lets go and tries again. Harmless by reckoning, but the page says
  "Anything else: switch off": one sentence would spare the fright. And nobody says in step 4 that the supply is off while the motor is connected.
- **`fab --draft` writes four pictures and nothing that another program could check**: no KiCad project, no Gerbers. Who wants a second opinion on the copper before the day-long `fab` has none.
- **The board does not say what its wires are**: the silk screen has TP3, TP4, TP5 for the phases, TP1 and TP2 for the thermistor, SW1 for the terminating switch, J1 and J2 for the bus without a mark for pin 1's name. Only the plug has + and -. U, V, W, NTC, 120R, and H L S G at the bus would fit beside them.
- **The simulated STM32G431 does not come back from a watchdog that bites while an interrupt hangs.** `nihilo -C short-fix sim hang-run` (endless loop in `period()` at 160 ms, reset at 324.8 ms): no answer until the end at 470 ms, core busy all the time. `trace/` is a copy that toggles the lamp after each step of `main()`:
  after such a reset `hal_motor_init()` never returns; after an endless loop in the main loop the same firmware starts through and answers after 20 ms (`logs/trace.json`). It looks as if the core kept its active interrupt over the reset, which a Cortex-M does not. Against what `explain S024` says ("starts again from the
  beginning"); so what a joint does after its most likely hang cannot be played today.

## Tried and found good

### What I tried, with numbers

- **One half bridge in ngspice** (`spice/hb.py`, transistor fitted to the maker's charges, RDS(on), capacitances and diode; 240 mA down, 120 mA up, 20 kHz): lost per cycle and transistor pair at 24 V
  20 A 1.10 W in the upper and 0.44 W in the lower transistor, 10 A 0.48 + 0.15 W, -10 A 0.15 + 0.49 W, 33 V and 20 A 1.44 + 0.44 W. The dead time is enough: the driver's handshake leaves 260 to 297 ns
  in which both gates are below 3 V. (While the upper transistor takes 20 A over, ringing lifts the lower gate for some ns: W10.) The pulse loses 310 to 340 ns; the page finds 391 to 406.
- **Loss of the whole board, 10 A at stall**: switching 1.03 W + driver and gates 0.67 W + conduction and shunts 0.33 W + the 5 V and what hangs on it 0.5..0.6 W = 2.6 W. The page says 2.7 W (0.4 + 1.8 + 0.6). Agrees, far within the 1.5 that I was asked for.
- **0.1 W/K for a free disc of 76 mm**: 2 x 4.54e-3 m2 x (5..6 convection + 5.5 radiation) W/m2K = 0.095..0.104 W/K. Right. 27 K, right.
- **Emergency stop, line opens** (own scenarios, a contact that really opens): ENABLE is low within the first millisecond, the current of 20 A gone within 4 ms, the supply rises by 0.6 V only; at full speed the same.
  Closed again: the joint stays in fault 10, nothing moves.
- **One way of the stop broken, output of the second inverter tied high** (`way-again-high`): ENABLE stays high, the firmware ends the pulses by itself, current gone within 4 ms. Good.
- **Encoder wires, by reading `main.c`**: angle and diagnosis are read in turn; all ones carry the error flag, all zeros lack the flag "offset ready". So a cut or grounded MISO, MOSI, CLK or CS is noticed within one period, not only MISO.
- **Plugging in 24 V**: 40.9 V peak at the plug by the simulation, 53 V at most by the clamp's datasheet, 60 V parts behind it.
- **A phase on the supply, two phases on each other** (own scenarios `phase-hot`, `phase-touch`, 10 A commanded, shorts of 1 mohm): the driver switches off within microseconds at 275 A and 94 A of peak current (the transistor bears 1028 A
  in a pulse), the bus dips to 17 V, sense pins see 0.59 V of the 1 V they bear, the joint says fault 1 in its next answer and stays off.
- **Supply the wrong way round, -24 V** (`reversed`): VBUS stays within 1.2 mV of zero, the controller stays dark. (The program objects to 24 V across the Zener `hold` for the microsecond in which 22 nF follow: harmless, some 10 uJ.)
- **First switch-on, steps 1 to 3** (`first`: no motor, no thermistor, no magnet, the line of the stop open): 3.3 V and 5.0 V are there, the lamp flashes once a second, writing `node` and saving it work, a command is refused.

### The ten faults of my own, one by one

S: played by the program with my scenario (its name in brackets); N: ngspice; O: my own model or arithmetic; R: read in `fw/main.c`, `main.nhl` or JOINT.md.

| fault | what motor and board do | a rating exceeded? | starts again by itself? |
|---|---|---|---|
| 1 line of the stop opens at full speed, at 20 A | S (`stop-speed`, `stop-twenty`): ENABLE low and no current within 1 and 5 ms, then it coasts for seconds (H3); VBUS 24.0 and 24.6 V at most | no | no: closed again, fault 10 stays until action 1 |
| 2 a part of the stop broken | table below, H1, H2, F2 | no | - |
| 3 hub silent at 8.5 rad/s with "go to 20 rad/s" as its last word | S (`silent-speed`): goes on with the last order for 100 ms, up to 19.2 rad/s and 1.67 rad further (W11), then fault 9 and a brake with 20 A, 8 Nm; VBUS 24.5 V at most | no | no, fault 9 stays |
| 4 MISO on ground at 8.5 rad/s | S (`miso-low`): fault 5 in the next answer, a brake through the lower transistors with 23 A at most, VBUS 24.9 V. O: at 240 rad/s of the motor that short alone would drive 4.4 V / 69 mohm = 63 A and 18 Nm at the joint; the firmware lets go at 32 A, 13 Nm. R: the other wires, below | no | no |
| 4 the same angle for ever, at 8.3 rad/s | S (`angle-frozen`), O (`own/frozen.py`): **H4**: "runs, fault 0, speed 0", 20 to 25 A, torque back and forth, the joint runs out by 120 to 475 degrees | no | no, it never stops trying |
| 5 phase to ground | N (`spice/short.cir`): driver off after 4 us, 270 A, 64 V at the transistor | **SHx, SPx: W1** | no, fault 1 |
| 5 phase to supply, phase to phase | S (`phase-hot`, `phase-touch`): off within microseconds, 275 and 94 A | no | no, fault 1 |
| 5 a phase open | S (`phase-open-speed`, 8 Nm at 8.5 rad/s): the other two rise to 34 A, fault 1 within 10 ms, then it coasts. O (`own/loop.py`): the same from 16 A asked on; below, torque that pulses between 0 and twice what is asked and no fault (12 exists only in the calibration); at stall nothing if the open one carries none | no | no, fault 1 |
| 6 sag to 15 V | R, O: works on. `volts_min` is 10 V, and 15 V x 0.95 / sqrt 3 / (7 x 0.0026 Vs) are 452 rad/s of the motor, 30 of the joint, above the `speed_max` of 20. Below 10 V fault 4, below 9.0 V (8.1..9.8) the input switch lets go | no | after 15 V there is nothing to start |
| 6 supply gone and back | S: 100 ms without supply, 3.3 V last some 50 ms longer than the 24 V, everything dark, answers again within 70 ms. What it knew is gone, faults too: like after switching on it is "off" and moves with the next order that needs no reference (W12) | no with a plug that is pulled; a supply that is shorted: W13 | **yes**, W12 |
| 6 wrong way round | S (`reversed`): dark, VBUS within 1.2 mV of zero | no (the bus: W3) | - |
| 6 33 V | S (`thirty-three`, 24 V jump to 33 V at once, joint at 4 rad/s): 82 A for microseconds into the capacitors, VBUS 34.2 V at most; the gate driver reports a fault and the joint is off with fault 1, not 3. Why the driver does that I could not find out; a real supply rises more slowly. R: `volts_max` is 33 V, so the 1 % of the dividers decide whether it runs at 33 V; nothing is fed back above 32 V. Clamp still closed, transistors for 60 V, driver for 65 V | no | no |
| 7 plug pulled at 240 rad/s of the motor, then a stop | S (`pulled`): **no result**, the program gives up 1 ms after the plug (S020), as its status page admits. S (`takes-nothing`: the same behind a diode, brake at 231 rad/s): VBUS 31.4 V at most, no part beyond a limit; it brakes with 1.4 to 2.0 Nm only (W14). O (`own/pulled.py`: my loop, my motor, the page's rule, 360 uF): 32.0 V, 33.2 V with four periods of delay; without that rule 39 V after 2 ms and rising. So the page's "30.6 V, below 34" is right | no | as after 6, W12 |
| 8 chip stands still | S (`hang-run`, 10 A at stall): current and torque stay for 165 ms (155 by the setting of the watchdog), then the reset takes the gates away. O (`own/hang.py`), at speed: W5: the gate driver ends it within 1 ms, or the joint stops within 4 degrees with up to 27 Nm | the gear: W5 | S (`trace`): the chip starts again and answers 20 ms after the reset; then as after switching on, W12. (Out of a hung interrupt the simulated chip does not come back, see "Friction"; a real one does) |
| 9 calibration of another motor | the device's own `wrong-angle`, not played again by me: field turned by half a turn, free shaft, 1 Nm: fault 6 after 140 ms at the latest. O: by then 48 rad/s of the motor and 13 degrees of the joint, backwards; at 8 Nm sooner and less | no | no |
| 9 two phases swapped after the calibration | S (`swapped`, 2 Nm asked for) and O (`own/loop.py`): the field turns the wrong way round, so there is no torque but a notch: the joint moves by 0.18 degrees (S), 1.3 at most (O), and stands with all the current that was asked for, "runs, fault 0". No runaway | no | it never moves |
| 10 two joints with number 1 | R: both obey one command, only their answers collide (F5) | no | - |

### Every part of the two ways of the emergency stop, open and short (line opens; what is left?)

By the circuit in `main.nhl`; those marked S are played in my copy as well.

| part | open | short |
|---|---|---|
| `rstop` 10k | stop for good (fault 1): seen at once | works, without its filter |
| `ropen` 100k | works: `rwatch` and `rlost` pull the line down | stop for good |
| `cstop`, `dstop` | works, more easily disturbed | stop for good |
| `edge` | input open: undefined, firmware way left | input to 3.3 V: **both ways dead, H1** (S); input to ground: stop; output stuck low: firmware way left, fault 15 (S); output stuck high: stop |
| `again` | firmware way left, fault 15 | output stuck high: firmware way left (S), stuck low: stop |
| `permitted` | input open: firmware way left | output stuck high: firmware way left, fault 15 (S) |
| `rwatch` 10k | stop for good, fault 15 | works |
| `rlost` 100k | works: the line's other branch pulls down | stop for good |
| `cwatch`, `dwatch` | works | stop for good |
| PC13 of the controller | stuck at 1 inside: hardware way left, **not told, F2** | to VBAT beside it: **both ways dead, H1** (S) |
| `renable`, enable pin | the line's own input of the AND still works | same |
| `dbrake` | gates off by ENABLE; the timer hears nothing: false fault 15 after 4 ms (S) | ENABLE and nFAULT are one net: the stop works, a fault of the driver is not told to the timer |
| `rfault` | stop works, spurious trips | FAULT cannot fall: firmware way left, fault 15 |
| the line itself | stop | to 3.3 V: dead; to CANH: **dead and hidden, H2** (S); to CANL: the bus is dead while the line is closed, and **the stop is dead** when it opens, H2 (S); to ground: stop |

### The drawn board

*Which board*: `fab --draft` as it is (eight attempts) did not end within 7.5 minutes of processor time and what this busy machine gave it in two hours; `--effort 1` on an exact copy left one connection open three times in a row. So I drew `board2/`, a copy with
tracks and gaps of 0.127 instead of 0.15 mm and vias of 0.2 instead of 0.3 mm drill: through at the first attempt, nothing open. Places of all power parts, screws, layers and the rules for high currents are those of the source. What follows is measured on that board with
my own programs (`tools/fromjson.py`, `power.py`, `rest.py`, `vds.py`, `encoder_field.py`: the copper of all four layers as resistive sheets on a grid, checked on a strip whose resistance is known).

- **KiCad's own rule check** (7.0.11, `tools/tokicad.py`: all 864 tracks, 620 vias and 25 pours, without the pads): no gap too small, no short, no hole too near at 0.127 mm. The same check finds 499 gaps at 0.16 mm, so it does look.
- **Hot loop** of a leg: capacitor `cu1` beside the drain tab, 14 mm down to the ground pad of the shunt and back in the plane 0.21 mm below: about 1 nH of copper, with two packages, shunt, capacitor and its one via 5 to 7 nH by estimate. The 10 to 20 nH that I gave
  ngspice are more than that.
- **20 A in the copper of a phase**, transistor to wire: 0.97, 0.70 and 0.75 mohm in U, V, W, that is 0.2 to 0.4 W at 70 C; at 10 A a quarter. Narrowest place: phase U beside the pad of its wire, half a millimetre on top, helped by 100 mm2 below. By hand, with the formula behind the
  curves for outer layers (IPC-2221, I = 0.048 dT^0.44 A^0.725): the worst leg is as good as a strip of 4.2 mm on both faces, 0.30 mm2, 8 K at 10 A and 37 K at 20 A if it were for good; for some seconds a few kelvin. The most that one via carries is 2.7 A at 20 A (0.2 mm drill, 20 um of
  plating, 2.2 mohm: 16 mW). Supply, input switch to the farthest leg: 1.3 mohm, 0.13 W at 10 A. Ground, shunt to plug: 1.8 mohm.
- **Field at the encoder**, Biot and Savart over that solution, 20 A through the shunt that lies right above it: 0.33 mT that turn with the angle while the lower transistors are on, 0.16 mT in the mean. Against 35 mT of the magnet 0.27 degrees of the rotor, 1.9 electrical,
  0.02 at the joint. Harmless.
- **Kelvin taps**: each SPx leaves the inner end of its shunt's pad on a track of its own and passes through the ground plane by a via; each SNx begins at the ground pad of the shunt, cut out of the pour. Right.
- **Heat of the transistors at 10 A for good**: 0.48 + 0.15 W in a leg (ngspice) on 70 to 100 mm2 of copper on both faces, some 20 K/W to the board: 13 K above the board. 40 + 27 + 13 = 80 C. The program names the driver as hottest with 76 C. Agrees.
- **Hands**: probe pads of 1.6 mm at 2.54 mm on the side of the motor, wires in holes, a QFN of 0.5 mm that only a machine solders. A head of 5.5 or 6 mm on an M3 screw touches no copper (3.2 mm are kept free), a washer does: see "Weak".
- **Pins on the copper**: plug with plus on the left, minus on the right, pegs 11 mm apart and 10 mm in front, as in KiCad's own footprint AMASS_XT30PW-M; gate of the transistors at the right of the three sources with the drain up (Infineon, PG-TDSON-8); the pins
  on two sides of the driver in the order of SLVSDJ3D (VM, VDRAIN, GHA, SHA, GLA, SPA, SNA, SNB, SPB, GLB, SHB, GHB, GHC, SHC, GLC, SPC, SNC, anticlockwise); the encoder on the other side with its row of VDD at the left, that is mirrored, as it has to be.
- **Driver's supply**: 100 nF at the pin, 10 uF (`cbuck`) 5 mm away on the same copper: the datasheet wants 0.1 uF at the pin and 10 uF of bulk.

### The circuit against the datasheets (referee: the maker's PDF, read in `ds/`; my own arithmetic)

| part | what I checked | verdict |
|---|---|---|
| DRV8323H (SLVSDJ3D) | pinout; MODE to AGND = 6x PWM; IDRIVE open = 120 mA up, 240 mA down; GAIN open = 20 V/V; VDS strap 22k in parallel with 100k = 18.03k = 0.13 V; CAL used after wake-up; nothing at SPI; VREF 3.3 V | as the tables of the datasheet ask |
| its trip level | 0.13 V / 1.2..1.45 mohm = 90..108 A cold; / 1.8..2.2 mohm hot = 59..72 A; 20 A for seconds is 3 times below, trip of the firmware 32 A below it; copper in the loop takes a third to a half of that, W7 | good |
| its charge pump | 3 upper gates x 89 nC x 20 kHz = 5.3 mA of 25 mA | good |
| sense amplifiers | +-1.65 V / (20 x 2 mohm) = +-41 A; linear to 0.25 V from the rails = +-35 A; trip at 32 A lies inside | good |
| settling | tSET 0.6 us; low side on for 2.5 us at 95 % duty, sampled in the middle of it | good |
| dead time | driver's own handshake waits until the other gate is off (430 ns in ngspice), 200 ns of the timer lie inside it; ngspice: 260..297 ns in which both gates are below 3 V | no overlap; the lower gate is lifted by ringing, W10 |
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

- **Nothing here is measured**: no board, no motor, no chip. All of it is arithmetic, two simulators and datasheets.
- **The board as it would be ordered I have not seen.** Its layout did not end in the time (see "Friction"); what I say of copper comes from the copy with 0.127 mm rules. The places of the power parts are the same, the thin tracks are not.
- **KiCad's rule check saw copper, holes and the edge, not the pads, masks and silk screen.** `fab --draft` of the copy ended (4.5 minutes of processor time) and wrote four pictures, no KiCad project and no Gerbers: those come only out of the whole `fab`, which I was not to run. So nobody but the program has
  checked pad against track, solder mask between the pins of 0.5 mm, or the Gerbers.
- **The second after a fault**: I played 40 to 300 ms after each fault, not a whole second; what follows (heat, coasting) is reckoned.
- **Two joints with number 1** I judged from the frames of the page; the bench has one board.
- **A plug that is pulled while current flows** (`comes-back`, `pulled`): the simulator gives up (S020). `takes-nothing` and `power-again` come near to it.
- The datasheets of PESD2CAN, SMBJ33A and the hybrid capacitors were refused by their makers' servers; what is said of these parts rests on `nihilo explain` and on parts of the same type.
- Written but not played, for want of processor time: `sag`, `phase-open` (at stall), `phase-bare` (a short in ngspice instead). In the shortest runs of `short/` (175 ms) the joint begins to push only as the line opens; `mine/` has `way-permit-high`, `way-stop-canh` and `way-again-high` with a joint that pushes before.
- The whole `fab` (factory package, enclosure, test jig) I did not run, as told.

## Sources

Datasheets, read as PDF in `ds/`:

- [TI DRV8323, SLVSDJ3D](https://www.ti.com/lit/ds/symlink/drv8323.pdf), [LM74502, SNOSDE5A](https://www.ti.com/lit/ds/symlink/lm74502.pdf), [LMR16030, SNVSAH9B](https://www.ti.com/lit/ds/symlink/lmr16030.pdf), [TLV702, SLVSAG6D](https://www.ti.com/lit/ds/symlink/tlv702.pdf),
  [TCAN3414, SLLSFS8A](https://www.ti.com/lit/ds/symlink/tcan3414.pdf), [SN74LVC1G14, SCES218AA](https://www.ti.com/lit/ds/symlink/sn74lvc1g14.pdf)
- [ST STM32G431CB, DS12589 rev. 6](https://www.st.com/resource/en/datasheet/stm32g431cb.pdf)
- [Infineon BSC014N06NS, rev. 2.6](https://www.infineon.com/assets/row/public/documents/24/49/infineon-bsc014n06ns-datasheet-en.pdf), [AS5047P, v2-00](https://www.infineon.com/assets/row/public/documents/30/49/infineon-as5047p-datasheet-en.pdf)
- Vishay PPTC1210, doc. 29257, for a resettable fuse of the same ratings

Referees: ngspice, KiCad 7.0.11 (`pcbnew`), numpy and scipy with my own solvers for sheets of copper, fields, the motor and its current loop. IPC-2221's formula for copper and the clauses of IEC 60204-1 are quoted from memory.
Everything else that is said of a part comes from `nihilo explain` (kept in `notes/`) and is marked by the words "the program says".
