# Four boards, read by the one who has to switch them on

Read by somebody who wrote none of them: `examples/arm6/hub` and `examples/arm-driver` at c3fb3a05, `examples/joint24` at 6efbe819, `examples/brain`
at 6082d317, 24 December 2026: sources, firmware, READMEs, netlists of `check --netlist`, makers' datasheets. **None of the four had a layout yet**,
so this is a review of circuits, not of boards. Files are named from `examples/<board>/`; "p." is the page of the PDF.
"certain" = document and line named; "likely" = the reader's own calculation or an estimate is in it; "ask" = a question to the authors.

Whoever repairs a line writes a promise, a scenario or a check that fails without it where one can be written, and strikes the line here or says why it holds no longer.

## What is settled for all boards on the 24 V rail

1. **The rail may stand at 32 V while the joints brake.** Joints give energy back in full until 27 V and nothing from 32 V on, as `foc/joint.c` does. Every
   other board on the rail works up to 33 V: nobody opens a switch and nobody's clamp conducts below that. Clamps are SMBJ33CA (53 V at their
   peak), parts behind them bear 60 V. Comments and READMEs say the same numbers.
2. **Pin 4 of the CAN plugs is no path for power.** Each joint has a resettable fuse of 1 ohm at most between pin 4 and its own minus.
3. **One stop line has one source.** Hub or brain, not both; it stands beside both plugs.
4. **New joints are numbered one at a time.** Alone on the bus: number, save, next. The hub names a number that answers twice.
5. **Each board can be written and measured on the bench**: a row of pads SWDIO, SWCLK, NRST, 3V3, GND, and one page "first switch-on" with the voltages to expect.

| whose | first (A, sixth train) | then (B, 08:00 UTC) |
|---|---|---|
| `arm` | A1, A2, B1, H2, H4, A3 | H1, H3, H6, H7, B4 with `machine`, B5, B6, A4 |
| `joint` | J1, B1 (comments), B2, J2 | B3, B5, J4 |
| `layers` | R1, R2, R3 | R4, R5, R6, B5, B6 |
| ~~`parts-io`~~ | | ~~the comment "as in Molex's series" in `connector/spox` (H5)~~ |

H1 is the most serious one: the board whose only task is to cut the 24 V can lose that ability without anybody noticing. Until it is repaired, the README of the
hub says so in its first lines, with "never on a battery without a fuse of its own".

## 1. Between the boards

| | Finding | How sure | Evidence | On the bench | Change |
|---|---|---|---|---|---|
| B1 | Three boards on one 24 V rail disagree how high it may go: joint24 gives braking energy back until **32 V**, hub and brain hang an SMBJ**24**CA on the same rail | numbers certain, burning likely | `foc/joint.c:172` full=(bus-27)/(33-1-27), joint24 `fw/main.c:48-49`; its own trial with the plug pulled reached 30.6 V (docs/JOINT.md); the comments "27 V" in joint24 `hw/main.nhl:102` and hub `:120` are wrong; hub `:99`, brain `:113`; Vishay 88392 p. 1-2: conducts from 26.7..29.5 V, 5 W for good on an ideal heat sink. The model takes the highest breakdown, 29.5 V: no scenario sees it. Hub opens at 29.0..33.2 V (LM74502 p. 6 x 24.92) | A supply that takes nothing back: the clamp of hub or brain is the brake resistor. Some 2 W at the hub's 2 rad/s, harmless; with fast moves it dies as a short, then the hub's 15 A fuse blows; the brain has no fuse. Or the hub's switch opens at 29 V in the middle of the braking and the arm falls | SMBJ33CA on hub and brain; one table of thresholds, joints fade out below what hub and brain (eFuse opens at 31..34 V, SLVSDG2G p. 7) bear. **Done for joint24:** comments and docs/JOINT.md say 27 to 32 V, 33 V for all others (joint) |
| B2 | Power minus (XT30) and pin 4 of the thin CAN plug are one net on hub, joints and brain | circuit certain, burning likely | hub `:98,:226`; joint24 `:74,:321,:326`; brain `:74,:97`; JOINT.md has a sentence about it, no part | The minus of one joint's XT30 or of the splitter opens: up to 10 A take the 1 A contacts and thin wire of the whole CAN chain; the 15 A fuse stays | A resettable fuse in pin 4 of each joint, or measure the missing minus; two minus wires in the splitter. **Done for joint24:** `thin`, 0.5 A and 30 V, in pin 4; every scenario feeds the minus both ways (joint) |
| B3 | Every joint24 leaves the programmer as node 1 | certain | joint24 `fw/main.c:37`; neither JOINT.md nor the hub's README says how three get their numbers | Three new joints on one bus answer with one identifier: errors, bus-off, "nothing works" | Write: one joint at a time on the bus, set 1, save, next. Hub reports a doubled node. **Done for joint24:** docs/JOINT.md, "First switch-on", step 3 (joint); the hub is open |
| B4 | One XT30 at the hub, one in each joint: the splitter for three joints is described nowhere | certain | hub `:122`; joint24 `:71` "The cable brings a fuse of 15 A"; only a trial with one joint names a wire (plan/repro/arm-one-joint, 1.5 mm², no fuse) | Wire by luck; the cable of a bench supply fits a joint directly, and then there is no fuse at all | Draw the harness: gauge, length, fuse of each branch; "never without fuse" beside the plug |
| B5 | How an STM32 gets its first firmware on the bench is written nowhere, and no pad is ground (only the pins of the XT30) | certain | pads: supplies, SWDIO, SWCLK, NRST (netlists); BOOT0 10k down and not reachable, and an empty STM32G4 does not start its USB loader by itself (RM0440 p. 91, AN2606 p. 36-37); the jig of `fab` does not exist yet | One solders the probe's ground to a capacitor | Row SWDIO, SWCLK, NRST, 3V3, **GND**; on the hub a pad from BOOT0 to 3.3 V: then USB alone writes it; a page "first switch-on" with the voltages to expect. **Done for joint24:** a row of five pads with ground and that page (joint); the others are open |
| B6 | hub (5 V, 680 Ω) and brain (3.3 V, 470 Ω) both feed the stop line | circuit certain; meant? ask | hub `:144`; brain `:232` | Both on one cable: one button leaves some 3 V, **nobody stops**; and the bus has 120 Ω three times | Say "one or the other" at both plugs **`brain`:** printed on the board and in its README. |

## 2. Hub of arm6

| | Finding | How sure | Evidence | On the bench | Change |
|---|---|---|---|---|---|
| H1 | Nothing limits the current when the hub closes its switch into a short of the cable to the joints, and it closes by itself at power-up and at each release of the button (`fw/main.c:75`) | likely, serious | LM74502 p. 19: against a short at the output "use a power supply having overload and short-circuit protection"; gate 60 µA into 20 nF = 3 V/ms: for some 0.3 ms the transistor is between off and on with 1..3 kW in it (my calculation, 50 mΩ of source and cable); the fuse needs 98 A²s. arm-driver guards against just this (its `fw/main.c:18-20`) at half the voltage | `qswitch` dies as a short: **the button no longer cuts the 24 V**, and nobody notices (H3). The README names the consequence, not this way to it | Shunt and INA226 as on arm-driver (8 A while closing), or a hot-swap controller with power limit; "no battery without its own fuse" in the README |
| H2 | No Zener diode between GATE and SOURCES, though the slope capacitor hangs from the gate to ground | certain that TI asks for it, damage possible | hub `:118-119`; LM74502 p. 18 asks for the diode where a short can pull the output down, p. 4 bears 15 V; joint24 has it since bcb98f22 (`:98-100`, 20.6 V in its scenario). My calculation for a short while closed, without whatever the chip itself holds: above 20 V after 60..100 µs, up to 23..26 V | A hard short behind the closed switch may damage both gates and the driver; the end is that of H1 | Zener 12 V as on joint24, also on arm-driver (19 V there) |
| H3 | The hub measures no voltage and no current, and its lamp says two things at once | certain | netlist of `mcu`: PC13, PD2, PC1, PC4, PA11/12, PA13/14, PB5, PB6, PB8; `fw/main.c:69,:94`: steady = arm held or never started, dark = ready or dead | Supply missing, fuse blown, switch stuck, 12 V missing: one and the same picture, no message | Dividers for VIN, V24, VSERVO to ADC pins; V24 has to fall after each opening, else refuse to close; a heartbeat as on joint24 |
| H4 | `rin` 22 Ω, 0603, takes the hot plug of the logic supply | likely | `:172`; 26 W peak, 55..160 µs equivalent; Vishay 20035 p. 5, comparable part: 20 W for 10 µs, 8.5 W for 100 µs | Opens after some plugging: hub dead, arm without power (safe side) | 1210, 2512 or a pulse-proof type |
| H5 | Order of the servo header, here and on arm-driver, hangs on a drawing I could not read | ask, probably right | Feetech specification p. 4, 6, 8: signal at the bevelled corner, then 12 V, ground. KiCad's Molex drawings fit: the bevel of 5267-03A is at Molex's pin **3**, and pin 3 of the lying 5268-03A lies where pad 1 lies here; so the comment "as in Molex's series" in `connector/spox` is wrong, the pads need not be | If it were reversed: motor current through signal wire and logic, servos dead | Before the first servo: loose lead in the header, black = GND, red = 12 V. Put it into the README |
| H6 | The raw stop line goes into a gate without Schmitt input and without filter | certain against the datasheet, minor | `:153-159`; SN74LVC1G08 p. 5: 10 ns/V at most; real edges 50..500 ns/V | Sparks open the switch for 0.3 ms or make a stop nobody ordered | 10 µs and SN74LVC1G14 as on joint24 |
| H7 | Small | mixed | Coil of the 5 V converter saturates at 2.5 A, LMR16030 p. 20 wants more than its limit (3.8..5.7 A); SS210 of the 12 V converter some +88 K at 3 A (estimate); PA9 open can switch 5.1 kΩ to ground at PB6 = CAN TXD after reset (STM32G474 p. 72, note 6); fuse breaks 300 A at 24 V only: arm-driver's README says so, the hub's does not | shows at faults and in the heat | 4 A coil, larger diode, PA9 to ground, one sentence |

## 3. joint24

| | Finding | How sure | Evidence | On the bench | Change |
|---|---|---|---|---|---|
| J1 | `rswing` 2.2 Ω, 0603, takes the whole hot plug at the XT30 | over the limit of a comparable part: certain; failure likely | `:82`; 24²/2.2 = 262 W peak, 5..11 µs equivalent at every plugging under voltage; Vishay 20035 p. 5: 0603 20 W, 2512 230 W for 10 µs | Opens, nobody sees it; from then on the plug rings to twice 24 V undamped, just inside the ratings | Pulse-proof 2512s in parallel, or SMBJ33CA at VIN. **Done:** a clamp for both directions, scenario `pushed-in`: 40.7 V (joint) |
| J2 | The lamp is steadily on when the joint runs and also when SPI, CAN or motor timer failed to start (as on the hub, H3) | certain | `fw/main.c:279`, `:317-322` | A dead board looks like a running one | A pattern of its own. **Done:** ten flashes a second, tests `the_lamp_*` (joint) |
| J3 | Does not compile on its own branch | certain, known to its author (79a9ff43) | `check`: E030 `passive/shunt`, `power/lmr16030`, E031 `Stm32g431cb takes no arguments`; with the registry of nihilo-arm 0 errors | No factory files from this branch | Merge, then run everything again. **Done:** compiles since 258c3eea (joint) |
| J4 | Small | certain | VCAP 100 nF for two gates, LM74502 p. 15 wants 10 x Ciss = 130 nF; no README; no pads for GND, VIN, phases, currents; no fuse on the board | nothing to clip a probe to | 200 nF as on the hub, pads, README. **Done:** 220 nF, README, pads (joint); the fuse stays in the cable |

## 4. arm-driver

| | Finding | How sure | Evidence | On the bench | Change |
|---|---|---|---|---|---|
| A1 | Only the stub before the fuse is declared for 8 A; VIN, SOURCES, SWITCHED, VSERVO carry the same and say nothing | certain | `:39` against `:40,:44,:64,:71`; `rooms.rs:64` and FAB.md:265 make areas only for nets with `amps` | Tracks of 0.4 mm (some 1.2 A for +10 K) for 8 A; an earlier `fab` said +84 K and +259 K (P003) | `amps 8A` on all, as the hub has 11 A; order no board before |
| A2 | The harness feeds behind plug and fuse | certain | `supply.P -- VIN` (`:256`); the hub feeds `supply.PLUS` | No scenario says anything about plug, fuse and INPUT | Feed the plug |
| A3 | 12 V on the data wire of a servo kills the 3.3 V side; USB D+/D- reach the module without clamp or resistor | certain, the first is known | STATUS.md:459-460; the hub has both cures: BSS138, TPD2S701 with 22 Ω | A frayed servo cable or a spark at the USB plug costs the board | Take them over |
| A4 | Small | certain | STATUS.md:459 still says "there is no fuse"; IO9 only as pad `tboot`, no ground pad: a module that hangs is flashed by holding it to ground while plugging USB, nobody says so | first flashing | a sentence and a pad |

## 5. brain

| | Finding | How sure | Evidence | On the bench | Change |
|---|---|---|---|---|---|
| R1 | ~~"It works from 15 to 33 V", but the clamp at the plug is an SMBJ**24**CA with no fuse in front~~ | certain | README; `:113`; Vishay 88392 p. 2 | 28 V, or 7 cells at 29.4 V, can burn the clamp (28.1 V is the middle of its range); nothing protects the wire | SMBJ33CA (53 V; TPS26600 bears 60 V) and a fuse **Done:** `TvsBoth33` (SMBJ33CA) and a fuse of 5 A; the scenario `brakes` promises 32 V and 33 V. |
| R2 | ~~The lines for `config.txt` cannot work together: SPI0 and SPI3 both claim GPIO7; and the console stays mute~~ | certain | rpi-6.12.y: `rp1.dtsi:932-934` (SPI0 takes gpio7, gpio8), `:954-956` (SPI3 takes gpio5..7), `pinmux.c:133-139` refuses the second; `bcm2712-rpi.dtsi:124` console = uart10, overlays/README:464 | Either bus `left` or the inertial sensor is missing, dmesg "pin gpio7 already requested"; nothing at `talk` after the boot loader | `dtoverlay=spi0-1cs` in place of `dtparam=spi=on`; add `dtparam=uart0_console` **Done:** README has `spi0-1cs` and `uart0_console`, and says why. Nobody has tried it on a board. |
| R3 | ~~The 40 MHz crystals of both CAN controllers have no reserve to start~~ | numbers certain, failure of some boards likely | `:43-50`; MCP2518FD p. 79: 2.04..3.06 mA/V; ST AN2867 p. 13: gm_crit = 4 ESR (2πf)² (C0+CL)² = 2.75 mA/V with 40 Ω, 3 pF, 13.5 pF: margin 0.7..1.1, wanted 5 (15 Ω: 2..3) | "Timeout waiting for Oscillator ready", cold or with one crystal of a reel | One 40 MHz oscillator for both OSC1 (p. 79 allows it); a crystal of 8 pF and 25 Ω reaches only 2.7..4 **Done:** One OT322540MJBA4SL for both. Its sheet ends at 3.3 V and the module makes up to 3.465 V: C003 warns, the README says it. |
| R4 | ~~New in 6082d317: 22 kΩ in the console and at GPIO23 fight the pulls inside the chips~~ | certain against the datasheet, may work by luck | `:239,:273,:274`; CM5 p. 26-27: pull 37/55/86 kΩ up, 35/55/98 kΩ down, VIL 0.8 V, VIH 2.0 V; the kernel pulls GPIO15 up (`rp1.dtsi:502-505`): low is 0.7/0.9/1.2 V; GPIO23 with a pull-down (default of this pin: ask) 1.8/2.1/2.4 V | Console deaf or with errors; "stopped" though nobody pressed | In all three what the hub does with its stop line: a BSS138 with its gate at 5 V, behind it 4.7 kΩ **Done:** Three BSS138 with 4.7 kohm. `wakes` and `hears` hold the levels against the strongest pulls and fail with 22 kohm. |
| R5 | ~~VBUS of the USB socket has no load and is lifted through the USBLC6 by the module's D+ pull-up~~ | likely, ask | `:171-184`; some 2.7 V, vSafe0V is 0.8 V | A computer with USB-C may never give 5 V: module cannot be written; USB-A cable, or USB before 24 V, helps | Pin 5 of the clamp to V5 instead of VBUS; and 10 kΩ from VBUS to ground as arm-driver has (alone too weak) **Done:** Pin 5 at V5, 10 kohm from VBUS to ground. |
| R6 | ~~Small~~ | certain | `net V5` carries 2.5 A without `amps` (0.15 V lost in 50 mm of 0.4 mm track, the module's floor is 4.75 V); PWR_BUT not brought out: after `poweroff` only new 24 V start it; the error C011 "gate.UVLO floats" of older tools is a false alarm (SLVSDG2G p. 5), 865b6ec8 repairs it | | `amps 3A`, a button **Done:** `amps 3A`, and the button `power`. |

## 6. Looked at and right

- Plugs: CANH, CANL, STOP, GND in the same order everywhere; XT30 male in, female out, poles as in KiCad's footprints; 120 Ω at hub and brain, by switch on the last joint.
- Stop line at the joint's Schmitt input: hub 2.72..2.77 V, brain 2.54..2.67 V with 0 to 6 joints, needed 2.04 V (SCES218AA p. 7, between 3 V and 4.5 V); a cut cable falls below 0.5 V: stop. Hub or module without supply: stop. 24 V on the line: stop.
- 24 V the wrong way round gets no further than the input switch on any of the four: back-to-back transistors (LM74502 p. 4: VS bears -65 V), TPS26600 (-60 V), clamps for both directions.
- After a stop joints coast, their motors induce 9.5 V at most: no energy comes back. Chip reset in motion or empty: joint24 has all gates off, hub and arm-driver open their switch.
- hub: LM74502, LMR16030 (11.8, 5.0 V), TPD2S701, TCAN3414, crystal (0.34 of 1.5 mA/V, on joint24 as well), all STM32G474 functions; USB before 24 V feeds nothing backwards.
- joint24: all 40 pins and straps of the DRV8323H, fault path, TIM1, FDCAN1, SPI1, bulk 4.6 A ripple, clamp 53 V under 60 V parts; trip at 32 A inside the linear ±35 A of the amplifiers; sampling just fits (some 0.7 µs for the 0.6 µs of SLVSDJ3D p. 16, my calculation); gates 120/240 mA with the driver's own guard against shoot-through; V_DS 0.13 V = 60..110 A. Without a motor, or with two motor wires touching, the first calibration (voltage from zero in half a second) ends in JOINT_NO_MOTOR, nothing breaks.
- arm-driver: ESP32-C3-MINI-1 pads and boot pins, OR of the supplies, over-voltage at 14.2..16.2 V, INA226 (its I2C pull-ups of 12 kΩ are added by the compiler), servo buffer, L78M05, 24 V plugged in stays off. The findings of both older reviews are repaired in the source.
- brain: all 200 pins of the CM5 and the place of sockets, holes and antenna against its tables and Figure 4; TPS26600 straps (1.76 A, 4 ms), 5.01 V; MCP2518FD, LSM6DSV16X, USBLC6 pins; SPI pins against RP1.
- Pads of 31 chips, plugs, diodes, fuse and crystal compared by a program with KiCad's footprints of the same cases: same numbers at the same places within 0.4 mm, none mirrored; pad 1 is the cathode of every diode.

## 7. What nobody looked at

- Layouts, copper, heat, EMC, antenna: no layout exists. Mechanics, harness drawings, Linux on the module, a real servo's levels.
- Two motor wires of joint24 that touch in full run: the DRV8323H reacts after 4 µs (SLVSDJ3D p. 18); by my calculation 460..1100 A flow by then (60..200 nH, 12..20 mΩ), the transistor bears 400 A for a pulse, the sense pins 1 V = 500 A (p. 12).
- Pads of the servo header (H5), shunts, coils, electrolytics, buttons and switch: not compared.
- Refused by the makers' sites, so unread: JST GH/XH, Molex SPOX and its copy HC-5264 (H5), Littelfuse 0451 (H1), Infineon BSC014N06NS (safe operating area, H1; gate limit taken as 20 V from joint24), AS5047P (only a web page came).
