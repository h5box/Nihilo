# Review of examples/joint24

By somebody who had no part in the board, against the makers' datasheets and with a small simulation of the own.

Reviewed: branch `claude/nihilo-joint`, first at `df04a2e`, all line numbers for `c9eb6db` (24 Dec 2026, 12:31 UTC). The head
has since moved to `81c88ec`, which is a merge: board, firmware and packages of the joint are the same.
`main.nhl` = `examples/joint24/hw/main.nhl`, `main.c` = `examples/joint24/fw/main.c`, `joint.c` = `registry/firmware/foc/joint.c`.

Read for it: DRV8323 SLVSDJ3D, SN74LVC1G08, TCAN3414 SLLSFS8A, TLV702 SLVSAG6D, LMR16030 (ti.com); STM32G431 DS12589 Rev 6 and
RM0440 (st.com); Vishay SMBJ doc. 88392 (vishay.com). BSC014N06NS Rev 2.1, AS5047P v2-00 and the Amass XT30PW sheet were read as
the copies that the packages link to (LCSC): the makers' own addresses gave nothing. JST answered 403 for the GH sheet, so its
1 A per contact is the number of the package, not checked. Page numbers are those of the PDF.

"Calculated" means a small simulation of my own (motor with 49.4 mohm, 28.6 uH, 7 pole pairs, kt 0.0273; 310 uF on the bus: three
electrolytics of 100 uF and what is left of six ceramics at 24 V). None of it was measured, and nothing was built.

Certain = follows from source and datasheet. Likely = needs an assumption that is named. To be measured = I can only say where.


## Findings, the worst first

### 1. The emergency brake pumps the bus up: `brake()` is a boost converter

- **What.** After OVERVOLTAGE, UNDERVOLTAGE, ENCODER, ANGLE and TOO_HOT the joint shorts the motor with all low sides and switches
  all six transistors off for a period whenever a phase is above `amps_max` (20 A). Each time it does so the current of the
  windings flows through the body diodes into VBUS. Short, let go, short, let go: that is a boost converter, fed by the joint. The
  comment at joint.c:34-35 has the short for "where the supply must not get anything back"; it gives back, uncontrolled.
- **Where.** joint.c:36-41 (which faults), 254-263 (the chopping); main.nhl:57-59 (clamp).
- **Why.** The short circuit current of this motor is lam*7*w / sqrt(R^2 + (7*w*L)^2): 19 A at 3.7 rad/s of the joint, 46 A at 10,
  69 A at 20 (75-78 A peak at the start). So above about 3.7 rad/s it always chops. Calculated from 20 rad/s with a supply that
  takes nothing back: the bus rises from 32 V to the clamp (40.7-42.2 V) within 2 ms and stays there; without the clamp it is at
  77 V after 10 ms (driver: 65 V absolute, p.12; transistors: 60 V). Into the SMBJ33A go 1.7 J from the bare rotor, 4.5 J in 0.1 s
  with 0.02 kg m2 at the joint, 15.6 J in 0.36 s with 0.1 kg m2 (a forearm), 35.6 J in 0.6 s with 0.3 kg m2. That is about 44 W.
  The part is made for 600 W during 1 ms (Vishay p.1); its transient resistance is about 5 K/W at 0.1 s and 8 K/W at 0.3 s
  (p.4, Fig. 5): +225 to +345 K. A clamp that dies is a short across a 24 V supply without a fuse (finding 6).
  An energy balance by hand gives 60-100 W for the pump at full speed, which agrees.
- **When.** Where nothing takes the energy: a laboratory supply, a diode or an ideal-diode in the supply, a battery whose
  protection has opened - and the plug pulled at speed, which is UNDERVOLTAGE and thus the very path. With a battery that takes
  about 6 A back it does not happen.
- **What to do.** OVERVOLTAGE and UNDERVOLTAGE do not belong to the short: let `reaction()` return `wanted` for them as it does for
  SILENCE. DAMP goes through `drive()` and `supply()` (joint.c:154-169, 243-252), and that burns the surplus with up to 20 A along the
  magnets (1.5*R*I^2 = 30 W) and gives nothing back. Calculated from 32 V: the bus then stays below 33.9 V as drawn, 32.0 V with
  the repair of finding 2, for 0.02 to 0.3 kg m2. The price: 0.1 kg m2 goes from 20 to about 6 rad/s in a second instead of a third of
  one; who wants more needs a brake resistor with a transistor on the bus. TOO_HOT the same way (`amps_allowed` may be 0 there: it
  coasts). With an unknown angle (ENCODER, ANGLE) short only as long as no phase passes `amps_max`, and once one did, stay off
  while the bus is above `volts_soft`: at 20 rad/s the motor makes 9.5 V between two wires, less than the bus, so a coasting motor
  feeds nothing back. A short without any limit gives nothing back either, but is 78 A, and the driver trips at 0.13 V / 2.1 mohm =
  62 A when hot.
  Test that fails today: `test_fast_brake` (crates/nihilo-native/tests/joint/tests.c:634) looks at current and speed only. Add
  `B.gives_only = true` and look at `B.highest_bus`: the bench models the diodes already. With its own numbers (1000 uF, 600 rad/s,
  2e-3 kg m2, no clamp) I calculate 41 V after 2 ms and 146 V after 50 ms. I did not run the bench itself. Then set its 1000 uF
  (bench.c:32) to the 310 uF of the board.
- **How sure.** Certain that it pumps. Likely that the clamp dies (needs a supply that takes nothing back and more than about
  0.02 kg m2 at more than about 10 rad/s).

### 2. The bus voltage is read too late to protect anything

- **What.** The divider has a time constant of 0.64 ms and joint.c another 0.25 ms. The bus has only about 310 uF. The bus moves
  faster than both, up and down.
- **Where.** main.nhl:192-193 (100k / 6.8k with `csupply` 100 nF: 6.37 kohm x 100 nF = 0.64 ms); joint.c:528 (0.25 ms);
  main.c:43-44 (27 V, 32 V); main.nhl:60-62.
- **Why.** Braking with 8 Nm from 20 rad/s gives 160 W, of which 28 W stay in the copper: 132 W into 310 uF. Calculated, with a supply
  that takes nothing back: the bus peaks at 38.5 V, and the 32 V limit is noticed after 1.35 ms, when 38.4 V are there. That is an
  OVERVOLTAGE fault in ordinary use, and it leads straight into finding 1. From 10 rad/s: 33.7 V. With 1000 uF in total: still
  32.9 V and a fault.
  The hub falling silent at full speed does the same, since DAMP asks for 2 x 20 = 40 Nm and gets 8.
  Downwards: a supply that limits at 3 A, 8 Nm at 10 rad/s: the bus falls to about 4 V and is found low after 2.4 ms at 5.6 V, the
  level at which the driver locks out (p.17: 5.4-5.8 V); the buck converter stops at about 4 V (LMR16030 p.5). The driver goes out
  and the controller may reset, instead of the joint reporting UNDERVOLTAGE.
- **What to do.** `csupply` 4.7 nF (30 us; 1000 times the sampling capacitor, enough for the converter) and 0.05 ms in joint.c:528.
  Calculated: 31.0 V at 20 rad/s and no fault; downwards the fault comes at about 9 V and the bus stays above 7 V. 4.7 nF alone
  is not enough (33.2 V, fault). With 650 uF and 4.7 nF alone 31.3 V, no fault. The bench gives the firmware the true voltage
  (bench.c:118): let it pass the divider there.
- **How sure.** Certain (both time constants stand in the source; the rest is a calculation).

### 3. Nothing says that 20 A flow: the phases are laid as signals

- **What.** The nets of the phases (`drv.SHA/SHB/SHC`: two transistors, wire pad) and of the shunts (`drv.SPA/SPB/SPC`) have no
  name and no volts, so they are signals and get `track` = 0.2 mm. VBUS gets `power-track` = 0.4 mm. The board block has neither
  `rules` nor `copper 70um`, and the tool pours ground only (docs/FAB.md:234), so VBUS and the phases are tracks and nothing else.
- **Where.** main.nhl:136-188, 272-282; crates/nihilo-ir/src/design.rs:649-650.
- **Why.** Onderdonk: 0.2 mm of 35 um melts at 6 A (the current of the calibration, main.c:69) after 0.11 s, at 10 A after 41 ms, at
  20 A after 10 ms; 0.4 mm at 20 A after 41 ms. IPC-2221, outer layer, +20 K: 10 A amplitude (7.1 Arms)
  needs 2.9 mm of 35 um or 1.5 mm of 70 um; 20 A for good (14.1 Arms) 7.6 mm or 3.8 mm; 10 A of direct current (VBUS, or a phase at
  standstill) 4.7 mm or 2.4 mm.
  The judgement of the heat will complain about some of this, but at 4.88 A only: the scenarios ask for 2 Nm, for 0.1 s, and heat is
  the average of a scenario (docs/STATUS.md:232). At 10 A there is 4.2 times that heat, at 20 A 17 times.
- **What to do.** Name the nets (`PHASE_U` ..., `SOURCE_U` ...) and give them a voltage, or on top of `claude/nihilo-layers`
  `net PHASE_U amps 20A volts 30V`; `copper 70um`; 4 mm or more for phases and VBUS, on two layers with rows of vias where it can;
  better, let the tool pour areas for nets other than ground. A scenario with 10 A long enough to be hot, and one with 20 A.
- **How sure.** Certain for the source. How the finished layout looks I could not see.

### 4. The shunts have no sense lines

- **What.** `drv.SNA`, `SNB` and `SNC` are the net GND. The router may drop a via beside the pin into the ground plane, and then the
  amplifier measures shunt plus plane, and the planes carry the currents of the other two phases as well.
- **Where.** main.nhl:145, 163, 181 (and 144, 162, 180).
- **Why.** DRV8323 p.9: SNx "connect to the low-side of the current shunt resistor". 20 A give 20 mV on 1 mohm. Two inner planes of
  15.2 um are 0.57 mohm per square; 20 A spreading from 2 mm to 10-20 mm make 2.9-4.1 mV: 15-20 % error, different for each phase,
  so torque ripple and a wrong sum of the three. The project's own text says it for P008 (docs/DIAGNOSTICS.md: "its tap must not
  simply go into the ground area"), but P008 passes over shunts in the phases of a motor (docs/STATUS.md): nobody will tell.
- **What to do.** A shunt with four pads in its footprint (two for the current, two at the inner edges for sensing) with SNx and SPx as
  nets of their own to the inner ones. Until then at least a 0 ohm from SNx to ground directly at the pad of the shunt. Doubling the
  shunt halves the error, see 5.
- **How sure.** Certain that the source allows it; the size is an estimate until the layout exists.

### 5. Some boards will never start: offset of the amplifiers against a limit of 3.2 A

- **What.** The firmware refuses to run (JOINT_OFFSETS) if the zero of a channel is more than 0.1 x `amps_trip` = 3.2 A away. The
  amplifier may be off by 4 mV, which is 4 A on 1 mohm.
- **Where.** joint.c:560, main.c:41, main.nhl:110-111 (GAIN on DVDD, CAL on GND), 144, 162, 180.
- **Why.** DRV8323 p.17: V_OFF -4...+4 mV, drift 10 uV/K. p.45 (8.3.4.3): the driver trims its offset only when CAL is high for 100 us;
  here CAL lies on GND for ever. (The 4 mV are given for CAL = 3.3 V, so no smaller number is promised after trimming either: the
  trim helps, the limit has to change anyway.) How many boards: not published; if 4 mV are three sigma, 4.8 % of the boards, if
  four, 0.4 %. With 4 A of offset the amplifier is out of its linear range (0.25 V to VREF - 0.25 V: +-35 A) before the 32 A
  trip on one side. The model leaves offsets out (drv8323.c:8-9), so no simulation shows it.
- **What to do.** 2 mohm and GAIN open = 20 V/V (p.16). Same range of +-35 A, 4 mV become 2 A, below the limit; the error of finding 4
  halves; the amplifier settles in 600 ns instead of 1200 ns (p.16, finding 11c). 0.4 W per shunt at 14.1 Arms.
  `registry/passive/shunt` on `claude/nihilo-arm` has a 2 mohm part for 3 W; in main.c:17 SHUNT_GAIN becomes 20 (see that
  BOARD_SHUNT_U_MILLIOHMS is 2 then). In addition CAL to a pin of the controller, high for 100 us after waking up.
- **How sure.** Certain by the datasheet; the share of boards is unknown.

### 6. No fuse, no protection against reversed polarity, no limit for the inrush current

- **What.** The plug goes straight to VBUS, transistors and capacitors.
- **Where.** main.nhl:54-62.
- **Why.** Plugging in 24 V with 0.05-0.1 ohm of wire charges about 360 uF with 240-480 A; the contacts spark every time. The package of
  the plug itself warns of more than some 100 uF (registry/connector/amass/package.nhl:9-10). Reversed supply: the body diodes of
  the three half bridges and the clamp short it. Any transistor or clamp that fails (finding 1) has the whole supply behind it.
  XT30 is rated for 15 A, 30 A for a minute (Amass sheet p.2).
- **What to do.** A fuse of 15-20 A at the plug (or in the cable, then say so in the manual), and LM74502 or LM5069, both in the
  registry: LM74502 with two transistors keeps a reversed supply away, rises slowly with a capacitor at the gate, and lets current flow
  back into a battery (note in its package). Not an ideal diode (LM74700): it blocks what comes back and makes finding 1 the normal case.
- **How sure.** Certain.

### 7. The interrupt has no reserve in its longest period

- **What.** Everything has to be written before half a period (4250 cycles) has passed, or the duties count one period later than the
  controller believes (`.delay = 0.5`, main.c:37).
- **Where.** main.c:96-105 (two SPI frames in the interrupt), 149-190; registry/mcu/stm32/fw/hal_spi.c:30-36; hal_motor.c:201-215;
  docs/JOINT.md:162 ("1440 instructions, 1800 at most, of the 4250 cycles").
- **Why.** Converter about 580-680 cycles, entry and exit about 150, preparation 80, two frames of 16 bits at 5.31 MHz with gaps 1512: 2320-2420
  cycles are gone before `joint_step()` starts. 1650-1750 are left for 1440 to 1800 *instructions*, which are not cycles: flash with
  4 wait states behind a cache of 1 kB (RM0440 p.94, 98, 102), and divisions. The number in docs/JOINT.md counts `joint_step()` only.
  Late duties: calculated overshoot of the current 19 % instead of 0, settled after 14 periods instead of 6; it stays stable even
  if the inductance is half of what was calibrated. So: worse current control, not a crash.
- **What to do.** Start the encoder's transfer at the same time as the converter (by timer or DMA), and ask for the diagnosis every tenth
  period only. Measure with DWT_CYCCNT the longest time from trigger to the last duty, and let the firmware count late periods.
- **How sure.** Certain for the 2320-2420 cycles, likely for the longest period, to be measured for the ordinary one.

### 8. The electrolytics have to be chosen for ripple current, not for microfarads

- **What / where.** main.nhl:60-62, "100uF, volts: 50V" and nothing else.
- **Why.** The bridge takes up to 4.6 Arms of ripple from the capacitors at 10 A amplitude and 9.2 Arms at 20 A (worst modulation; at stall
  2.5 and 5.0). The six ceramics of 10 uF, 50 V, 0805 have about 2 uF left at 24 V each and take only a part. That leaves 1.5 to 3 Arms
  for each electrolytic, which an ordinary one of 100 uF does not stand.
- **What to do.** Hybrid polymer types, with at least 1.5-2 Arms at 105 C in the datasheet, and 330 uF or more instead of 100 (helps 2).
- **How sure.** Certain for the ripple; the part is not chosen yet, so likely for the rest.

### 9. The temperature limits are above what the parts bear

- **What / where.** main.c:45-46: warm 85 C, hot 105 C, measured by one thermistor that has no wish where it stands (main.nhl:194).
- **Why.** STM32G431CBT6 is suffix 6: ambient to 85 C, *junction* to 105 C (DS12589 p.71). TLV70233 in SOT-23-5: 249 K/W (p.4); 80-120 mA from
  5 V are 0.14-0.20 W = +34...51 K, junction limit 125 C (p.5): full at 75-90 C of the board. The slide switch ends at 70 C by its own package.
- **What to do.** warm 70, hot 85; `warm` near the transistors (`near lu.D within 5mm`) or say in the comment what it measures. For more:
  suffix 3 of the controller (130 C) and a regulator with a thermal pad.
- **How sure.** Certain by the ratings.

### 10. The board cannot be mounted

- **What / where.** main.nhl:272-282: 60 x 60 mm without `screws` or `hole`.
- **Why.** It sits behind the motor and the encoder in its middle looks at a magnet on the axis. AS5047P p.7: the +-1.2 degrees hold for a
  displacement of at most 0.5 mm and need 35-70 mT. (1.2 degrees are 8.4 electrical ones; the calibration of the encoder's error helps
  only if nothing moves afterwards.)
- **What to do.** `screws "M3" inset 4mm` or the holes of the motor, and the distance to the magnet as a number in the manual.
- **How sure.** Certain.

### 11. Smaller

- a. **Thermistor of the motor** (main.nhl:198-202): its wires come from inside a motor with 24 V windings and go straight to a pin of the
  controller, without series resistor or clamp; and they are to be soldered to test pads of 1 mm without a hole. 10 kohm between the
  wire (where `rmotor` ends) and the pin, the 100 nF and a clamp at the pin; two plated holes. Certain that it is unprotected; how
  often it hurts is open.
- b. **Ground of the bus plug** (main.nhl:234, 239): if the minus of the XT30 opens or mates later than plus, the whole motor current returns through
  P4 of the JST GH (1 A) and the cable to the neighbour or the hub. A PTC in P4, or an isolated bus; at least a line in the manual. Likely.
- c. **duty_max 0.95** (main.c:38-39): the comment counts 2.5 us for the amplifiers, but the sample is taken in the middle, 1.25 us after the
  edge, less dead time and delay; at 40 V/V the amplifier needs 1.2 us to 1 % (p.16). 2-5 % error at the highest duty. 0.93, or 20 V/V as in 5.
  Certain by calculation.
- d. **A joint in JOINT_FAULT keeps driving without limits**: joint.c:579-600 checks overcurrent, the sum of the shunts and the bus only in RUNNING
  and CALIBRATING, but DAMP and HOLD go on regulating after a fault. Only the driver's own trip (62-90 A) is left. Check them there too, and
  go to COAST. Certain.
- e. **The emergency stop is one channel** (main.nhl:118-127): one gate, one wire. A cut wire is safe; a wire that touches 3.3 V is not noticed,
  and the joint does not brake when stopped, the arm falls. Say it in the manual; no claim of a safety category. Certain.
- f. **Edges at the gate** (main.nhl:122-124): 10 kohm into the 80 pF of the ESD diode is a slope of about 0.5 us/V; SN74LVC1G08 wants 10 ns/V at 3.3 V
  (p.5). It may chatter while the line switches. A gate with Schmitt inputs avoids it. Certain against the datasheet; probably harmless.
- g. **cfly** (main.nhl:106): 100 nF, the datasheet asks for 47 nF (p.9, 36, 75). Certain; what it does is not said there.
- h. **Comment main.nhl:108** "260 mA up and 520 mA down": IDRIVE is connected nowhere, and open is 120/240 mA (p.15-16). The value itself is good for
  these transistors (p.65-66 uses it for 83 nC; Qg 89 nC): change the comment, not the board. Certain.
- i. **Model of the driver** (drv8323.c:37-40, 195-203): nFAULT goes low 50 us after ENABLE in the model. Fig. 8-35 (p.51) shows it high until up to
  400 us. The simulation trips the brake input earlier than the real part. With the diode at main.nhl:134 this does not matter any more.
  Certain.


## Repaired by the author while I was reading, and checked

- **Emergency stop through ENABLE alone** (in df04a2e). DRV8323 p.51: the inputs have to be low within 40 us of ENABLE, otherwise the gates float;
  nFAULT stays high up to 400 us and does not help; the firmware needs up to about 65 us. The diode `dbrake` at main.nhl:132-134 pulls the brake
  input of the timer down at once: 0.45-0.62 V from 85 to -40 C against V_IL = 0.99 V (DS12589 p.111). Works without firmware, in less than 1 us. A
  Schottky diode would give 0.3 V more margin.


## Checked and right

- DRV8323H: pinout (p.8-9), MODE (6 inputs), VDS strap 22k || 100k = 18.03 k = 0.13 V (p.17): trips at 90 A cold and about 62 A at 100 C, well above 32 A.
- Decoupling of DVDD, VM, VREF comes from the package (`need decoupling`); VCP 1 uF. Average gate current 6 mA. Dead time 200 ns plus handshake.
- Sign and scale of the currents; the ratio does not depend on 3.3 V, since VREF and the converter share it.
- Reset, no firmware, crash: 100k holds ENABLE low, the inputs have pull-downs, a crash resets the chip and the outputs of the timer go off;
  the watchdog bites after 150 ms; duties that stand still are caught by the driver's own trip and the brake input.
- A cut STOP wire stops the joint. PB12 is TIM1_BKIN (DS12589 p.62).
- STM32G431CBT6: pin table of the LQFP48, BOOT0 low, SWD and NRST reachable.
- AS5047P: 3.3 V wiring, frames, parity, SPI mode 1 at 5.31 MHz, gaps of 350 ns, 10 ms of start; a cut MISO is noticed.
- TCAN3414: pinout, STB and SHDN low, +-58 V on the bus, IEC ESD in the chip; bit timing for 1 and 5 Mbit/s from the crystal.
- TLV70233 pinout. LMR16030 bears 60 V. SMBJ33A stands off 33 V and conducts from 36.7 V (p.2).
- Formula of the thermistors, range of the divider (51.8 V), kt against 304 rpm/V.
- Reaction to a phase at ground and to a lost magnet, as far as the firmware goes.


## Could not be checked

- Parts that no branch had when I looked: `power/lmr16030` (Buck5), `diode/tvs` (Smbj33a), `crystal/smd3225`, the 100 uF / 50 V electrolytic, `Shunt(1mohm)`, `Ntc`.
  Since 12:44 UTC `claude/nihilo-arm` has `passive/shunt` (2 mohm, 3 W) and `passive/electrolytic` (470 uF, but 25 V: not for this board).
- The assignment of the pins: the functions bridge, spi and can are on branches that are not merged. One converter can take at most two of the three
  currents (hal_motor.c:52-63), and the allocator does not know that. Look at the result once by hand.
- The layout: there is none. Findings 3 and 4 and the loop of the half bridges depend on it.
- True cycles per instruction, flash writing and watchdog on the real chip.
- JST GH (403), and Infineon, ams and Amass at their makers (copies only).


## What I dropped after trying to refute it

- "Late duties spoil the measurement of the inductance": they do not, a whole period more does not matter for its pattern of four.
- "The pull-up at MISO defeats the check": both readings are found.
- "The gate current is wrong for these transistors": only the comment is.
