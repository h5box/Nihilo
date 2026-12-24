# Review of examples/arm-driver

Reviewed: branch `claude/nihilo-arm` at `8b9af5d` (24 Dec 2026, 12:51 UTC); all line numbers are of that commit. The head has since moved to
`c270f08`; the board, its firmware, its tests and the parts that it uses are the same there.
`main.nhl` = `examples/arm-driver/hw/main.nhl`; `guard.c`, `guard.h`, `main.c` = `examples/arm-driver/fw/`.

Read for it, pages are those of the PDF: LM74502 SNOSDE5A, INA226 SBOS547C, SN74LVC2G241 SCES210P, SN74LVC1G08 (ti.com); ESP32-C3-MINI-1 datasheet
v2.3, ESP32-C3 datasheet v2.5 and TRM v1.4 (espressif.com); L78M DS0425 Rev 24, AP2112. BSC014N04LS Rev 2.7, SMBJ14A, SMBJ24CA, SMF5.0A, ESD5Z5.0,
B5819W, the shunt, the electrolytic, the HC-5264 socket, the Amass XT30PW and the STS3215 were read as the copies that the packages link to. Beside
them the README of TheRobotStudio/SO-ARM100, LeRobot v0.4.2, `cdc-acm.c` of Linux 6.12 and Waveshare's memory table of the ST servos. EAO's sheet of
one emergency stop, 84-5330.0040, for its contact. JST answered 403, so the XH plug is not checked.

"Simulated" means the program of this branch with scenarios of my own on a copy of the example, and 128 of the 572 attacks of `redteam` (supply,
sparks, four wrong wires; all of them take more than half an hour). "Calculated" means by hand or with a few lines of my own. Nothing was measured and
nothing was built.

Certain = follows from source and datasheet. Likely = needs an assumption that is named. To be measured = I can only say where.

**In short.** The drawing is sound: pins, levels, thresholds, bus and supply chain hold against the documents (list at the end). It is what comes in
over the cables that nothing holds off (8, 14). What would go wrong first is what the guard does *after* it has stopped the arm (2, 3, 4, 10, 12),
servos that are not those of the source (1), and what a strong or a weak supply does in a short circuit (4 to 7). Findings 2, 3, 4, 10, 12 and half of
1 and 5 are repaired in firmware.


## Findings, the worst first

### 1. The SO-101 of the parts list has servos for 7.4 V, and this board gives them 12 V

- **What.** The parts list of the arm (README of SO-ARM100) names the 7.4 V servo C001 for the follower and a 5 V supply; the 12 V servo is the option
  for whoever wants "more powerful motors". Same plug, same protocol, same numbers. The board starts above 8.8 V only and passes on what it gets.
  Neither the source nor STATUS nor the board says "12 V servos only", and nothing notices the wrong ones.
- **Where.** main.nhl:34-35, 175-191; guard.h:69-71; guard.c:129-130 (a servo that reports a wrong voltage: HOLD, and the supply stays on);
  guard.c:107-117, 407 (a supply of 5 V: off, without a reason).
- **Why.** Servo document p.3: 4 to 7.4 V. Simulated with 8 V in register 14, as the package says of the C001: all six report a wrong voltage at 237
  ms, the board says "holding: servo 2 reports a fault", and VSERVO stays at 11.99 V for good. guard.h:70 says of 5 V "nobody has a supply like that";
  this arm comes with one. Simulated with 5.2 V: "board off" and no word why. That is an invitation to try 12 V.
- **What to do.** (a) As soon as the switch is closed the guard asks the numbers 1 to 9 itself and reads register 14; lower than the supply: open at
  once, with a reason of its own. (b) The voltage bit of a servo while the supply is good leads to `cut()`, not to `hold()`. (c) A supply between 5
  and 8.8 V gets its reason, too. (d) "12 V servos only" beside the sockets and in the first lines of the manual. (e) A scenario with `volts_max: 8V`.
  The check itself knows the rule: with `Sts3215C001` in the source it says C003 six times.
- **How sure.** Certain that it is neither said nor noticed. Likely that it kills them: no document says how long they bear 12 V.

### 2. After a stop the arm jumps to where the program is by now

- **What.** HOLD drops the goals, but the program goes on. When somebody presses the button, the next goal is passed on however far away it is. After
  a pulled cable nobody has to press anything: it goes on as soon as USB is back. After OFF LeRobot ends with an error, for nobody answers it; a
  program that only writes goes on, and a goal that is written switches the torque on: an arm that has fallen rises at once.
- **Where.** guard.c:142-157 (`clear`), 249-266 (`forward`), 403-404 (clears by itself); sts.h:224-242.
- **Why.** Simulated: stopped at 2.0 s, button at 3.0 s: all six joints run at 243 to 287 degrees/s over 40 to 60 degrees, where the same program
  moved them at 56 to 110 before. That is about 2 m/s at the gripper, and somebody's hand has just been at the button. After the cable: 145 to 222
  degrees/s, 54 to 106 before. LeRobot sets no speed of its own (acceleration 254, speed without limit), and its `max_relative_target` is off unless
  one asks for it.
- **What to do.** After every clear pass goals on only when each is within about 5 degrees of where its servo is, and say so with a reason of its own
  until then; or let the arm go there with a limited speed (register 46) until it has arrived. No clearing by itself after a stop in motion. A test:
  no joint faster after `clear` than before the stop.
- **How sure.** Certain.

### 3. HOLD is not watched: a servo gets hot until it lets go, and the arm falls

- **What.** After a stop by the button or a program, a pulled cable, a lost or garbled servo, a servo's fault or a silent monitor the arm holds its
  weight, and nobody looks at temperature, currents or supply any more. `gets_worse()` knows four other reasons only, `about_servo()` and the limits
  of the supply work in RUN only.
- **Where.** guard.c:134-140, 121, 113-116, 411.
- **Why.** guard.h:76 says it itself: "at 70 the servo lets go by itself, and the arm falls" (servo document p.5). Simulated: shoulder at 64 C, button
  at 2.0 s, air at 100 C from 2.1 s on in place of hours of holding: in 14 s it never sinks. The same without the button: "board sinking" at 8.7 s.
- **When.** Somebody presses the button so that the arm rests, and walks away. That is what the button is for.
- **What to do.** `gets_worse()` for every reason: temperature, current of a servo, current and voltage of the supply. And a longest time in HOLD
  after which it sinks (minutes). The two scenarios above are the test.
- **How sure.** Certain.

### 4. A short circuit on a supply that gives up restarts for ever, and is never named

- **What.** The kits bring 12 V 5 A. Such a supply delivers neither the 20 A of the monitor nor the 13 A of the firmware: it drops out. Below 5 V for
  100 ms counts as "the plug is out", which clears the reason; when the supply comes back the board closes the switch again by itself, into the short.
  No limit of the board ever acts, and nobody hears why. Six blocked servos on such a supply do the same: the arm loses its supply and gets it back,
  without a word why.
- **Where.** guard.c:107-110, 407-410; packages/arm-bench/package.nhl, `Mains`: an ideal source with 50 mohm, though its text says "12 V 5 A".
- **Why.** Simulated with a supply that falls to 1 V with the short and comes back after 0.2 s: "board off" without a reason, closed again by itself
  into the short, and only then "short circuit", because now the ideal source gives 106 A. In the example's own `shorted` it gives 77.6 A.
- **What to do.** A supply that falls below 5 V while the switch is closed and more than about 5 A flowed in the last milliseconds is no pulled plug:
  OFF with a reason of its own, and the button. Two starts within ten seconds: stay off. A `Mains` that has a limit and gives up above it, and
  `shorted` and `all-blocked` with that one as well.
- **How sure.** Certain for the firmware. How a given adapter gives up differs.

### 5. One dead transistor, and neither the emergency stop nor the monitor can take the supply away; nobody notices, and there is no fuse

- **What.** Only `qswitch` can open the way: the body diode of `qpolarity` points forward. Shorted from drain to source, the usual death of a MOSFET,
  it leaves the servos on 12 V less one diode, whatever EN, OV, ALERT, the stop contact and the firmware say. The board could see it, for the shunt
  still measures, but in OFF nobody looks. The cable stays connected to the supply without any fuse.
- **Where.** main.nhl:50-61, 99-118; guard.c:104-117, 407-410.

  | Single fault | Does the stop still work | Does the board notice |
  |---|---|---|
  | stop cable cut or unplugged, no 3.3 V, hung firmware, `dstop` shorted | yes, it opens | yes, or it does not matter |
  | the two wires of the stop cable touch (crushed) | **no** | **no** |
  | `both.Y` stuck high, gate driver stuck | **no** | **no** |
  | `qswitch` shorted | **no** | **no**, though it could |

- **What to do.** (a) 300 ms after opening and before the first closing: more than 20 mA through the shunt, or a servo that answers, means that the
  switch does not open: a reason of its own that no button clears. It costs no part. (b) A fuse of 15 A in the plus wire behind the plug; `registry/`
  has none yet. (c) The manual says: one channel, no safety category, try the stop before each use. A second contact that lets OV rise would cover
  cable, gate and firmware, for OV closes the gate by itself (LM74502 p.13, 18-19); it does not cover the transistor.
- **How sure.** Certain.

### 6. Closing onto a short is at the edge of what the transistor bears

- **What.** The slope that keeps the inrush small also closes slowly onto a short. Until ALERT opens it, `qswitch` is a linear regulator, and how long
  that lasts depends on where in its conversions the monitor happens to be.
- **Where.** main.nhl:71-74, 80-83; main.c:50-54.
- **Why.** Simulated with the harness's short of 0.1 ohm and with a third of that, USB there already, the supply arriving at seven moments 2 ms apart,
  which shifts the phase of the monitor. At the worst one 25 A flow at 8.3 V for 0.51 ms, and 39 A at 8.6 V for 0.33 ms (0.12 J, up to 56 A). The
  diagram of the BSC014N04LS (p.6, diagram 3, read by eye, case at 25 C) allows about 21 A and 33 A there. That is with typical parts: the driver may
  give 77 instead of 60 uA (p.5), and the transistor may still be warm from the last attempt. With a battery (30 mohm, short of 15 mohm) I calculate
  102 A at 7.4 V for 0.39 ms against 35 A. A transistor that dies of it is finding 5.
- **What to do.** Two things, and only together: twice the capacitor at `rslope`, and the limit of the monitor at 8 A for the first 20 ms after
  closing. Simulated with both, at the worst moment: 12 A against 21, and 19 A against 31; the normal start then takes 1.5 A. The capacitor alone
  makes it worse (18 A against 13, for the 20 A come later). `registry/` has neither 22 nF nor 220 nF (E032): two of 10 nF, and two of 100 nF for 16a;
  tried, eight of the scenarios pass with them. Conversions of the shunt alone while closing (INA226 p.24) shorten it further. TI asks for "a power
  supply having overload and short-circuit protection" (LM74502 p.19): that belongs in the manual.
- **How sure.** Likely; the diagram is read by eye and holds for a single pulse.

### 7. Opening a short from a strong source: avalanche in the transistor, more than 40 V at the monitor

- **What.** 9 to 12.6 V is exactly a battery of three lithium cells. When the monitor opens a short from one, the inductance of the cables keeps the
  current going.
- **Where.** main.nhl:54, 56-61, 82-90.
- **Why.** Calculated at the moment of opening: 141 A (50 mohm source, 30 mohm short), 218 A (30 + 20), 343 A (20 + 10). SMBJ24CA clamps at 38.9 V
  with 15.5 A (p.2) and takes 22 to 50 A at the 43 V at which the transistor breaks through; the rest, 90 to 300 A, goes through `qswitch`, rated for
  an avalanche of 50 A (p.3; 40 V, p.1). LOGIC, and with it the bus pin of the INA226, follows VIN: 40 V absolute (p.4). On the other side VSERVO
  swings below ground and takes IN+ and IN- along: -0.3 V absolute. TI warns of just that and puts 10 ohm into each input (p.14).
- **What to do.** Transistors for 60 V (`transistor/mosfet` has the BSC014N06NS), two to four ceramics of 10 uF, 50 V right at `qswitch.D` (no
  electrolytic: the supply may be the wrong way round), SMCJ24CA; `monitor.VBUS` through 1 kohm with 100 nF (0.12 % error with its 830 kohm); 10 ohm
  in IN+ and IN-.
- **How sure.** Likely with a battery. With a 5 A adapter it does not happen.

### 8. The data wire of the servos lies beside 12 V, and one touch kills the whole 3.3 V side

- **What.** In every plug contact 1 is the data and contact 2 the 12 V, in cables that bend with every joint; a servo that burns inside can join the
  two as well. The bus goes straight to `buffer.1A` and over 47 ohm to `buffer.2Y`, with a clamp for 5 V as the only protection. The tool says it
  itself, but nobody has heard it: `fab` ends with P003 (11) before it gets to the attacks.
- **Where.** main.nhl:160-173.
- **Why.** `redteam 'miswire j1.P1 to VSERVO (12V) for good'`: R003, 3.3 V rises to 9.6 V, the controller bears 3.6 V; buffer, gate and monitor go
  with it; `dbus` takes 43.7 W and bears 0.5 W. SN74LVC2G241 p.4: 6.5 V absolute at every pin. And R002: a spark of 8 kV into the bus drives 8.3 A
  through `buffer.1A`, made for 1.3 A.
- **What to do.** A small N-channel transistor in series with the bus (`Bss138`, 50 V), source at the buffer, drain at the sockets, gate at V5: it
  passes 3 V both ways and keeps 12 V off. `dbus` on the side of the sockets as a clamp that stands off 15 V. Tried without `dbus`: the same attack
  leaves everything unharmed, and the arm follows as before. The tool then objects that the gate rests 1.49 V above the source (S002). In a transistor
  that passes a signal that is harmless, for both sides are at 3.3 V then: the rule needs an exception.
- **How sure.** Certain that the 3.3 V side dies of it. How often it happens depends on the cables.

### 9. The whole arm hangs on one contact of 3 A

- **What.** Eight sockets, but an SO-101 is a chain: LeRobot's guide connects each motor to the next one and the first to the board. The firmware
  allows six times just under 2 A, that is 12 A for good through one contact.
- **Where.** main.nhl:175-191, 196; guard.h:73-75. The servos hang on the net VSERVO, on no socket (main.nhl:198-209), so no check and no scenario
  sees it.
- **Why.** Drawing of the HC-5264: 3 A, 20 mohm at most. 12 A make 2.9 W in one contact. Simulated: `all-blocked` 15.6 A peak and 10.0 A in its worst
  second; the ordinary movement `path` 3.2 A peak and 0.53 A in its worst second.
- **What to do.** Beside the quick limit a slow one: more than 3 A in the mean square over 10 s leads to HOLD, unless a register says that the arm is
  spread over several sockets, for the board cannot know. The same contact sits in every servo of the chain, so the limit protects them, too. The
  quick limit from 13 A down to 6 to 8 A. Print at the sockets what one of them bears. In the source the servos hang on named sockets.
- **How sure.** Certain for the rating, likely for the damage.

### 10. To let the arm down, the guard first gives the gripper twice its strength

- **What.** LeRobot sets the gripper's largest torque (register 16) to 500 of 1000 "to avoid burnout"; the servo copies it to register 48 when it is
  switched on. `weaken()` writes 48 as a share of 1000: 984 in the first step, and more than 500 for the first 1.5 of 3 s. Whatever the gripper holds
  is squeezed.
- **Where.** guard.c:80-86. The model of the servo does not copy 16 to 48 (sts.h, `sts_wakes`), so no test can see it.
- **What to do.** Remember what stands in 48 (it is among the registers that `poll()` reads) and go down from there; copy the register in the model.
- **How sure.** Certain by the code and the memory table (register 16: "assigned to address 48 at power-on"). Whether the servo caps 48 at 16 stands
  nowhere.

### 11. The copper, as the tool says itself, but only half of it is in STATUS

- **What / where.** `fab` stops with P003: VIN 7.8 A/mm, +84 K, and **SOURCES 15.6 A/mm, +259 K** (main.nhl:55). STATUS speaks of the 84 K only. `net
  SOURCES` has no voltage and is therefore laid like a signal. `fab` warns of P002 (VIN loses 0.38 V) and P005 (SERVO 44 and COMPUTER_DP 56 dBuV/m at
  37 MHz, 40 are allowed), too, and STATUS does not say so.
- **Why it matters more than heat.** 141 A for 0.3 to 0.46 ms are 6 to 9 A2s. A track of 0.2 mm in 35 um melts at 4 A2s, one of 0.4 mm at 16
  (Onderdonk): in a short the track may be the fuse.
- **What to do.** `net SOURCES 12V`; areas for VIN, SOURCES, SWITCHED and VSERVO.
- **How sure.** Certain, and known in part.

### 12. HOLD does not hold a servo that turns like a wheel, and moves one in step mode

- **What.** `learn()` writes the position into register 42. In speed and PWM mode the servo does not look at it and turns on. In step mode the goal is
  a distance: it moves on by as many steps as its position has, up to a whole turn. LeKiwi has three wheels in speed mode, numbers 7 to 9, on the same
  bus as this arm.
- **Where.** guard.c:304-305; sts.h:235-238, 302-307; LeRobot, `lekiwi.py`.
- **What to do.** Read register 33 when a servo is met. Not 0: speed 0, or torque off.
- **How sure.** Certain by reading, not simulated.

### 13. A program that loads firmware resets the board, and the arm is without a supply

- **What.** RTS set and DTR clear reset the ESP32-C3 in hardware (TRM p.766, table 30.3-2; p.193, cause 0x15). Firmware cannot refuse.
- **Why.** Simulated with the harness's own `pc.restart` for 10 ms: the servos lose their supply, 0.32 s later "board running", and the arm goes on by
  itself, without a word why. No scenario of the example uses `pc.restart`.
- **When.** Not with LeRobot on Linux: the driver sets both lines together, pySerial leaves both set. Tools that load firmware do it, some serial
  monitors too. Windows and macOS: to be measured.
- **What to do.** After any reset that is no power-on stay OFF with a reason until the button; a scenario with `pc.restart`; a line in the manual.
- **How sure.** Certain for the chip.

### 14. The cable of the emergency stop ends at a pin of the controller, and its contact carries next to nothing

- **What / where.** main.nhl:101-107: CLOSED goes straight to IO4 and to the gate, with `dstop` as the only protection. Through the contact flows 3.3
  V / 11 kohm = 0.3 mA.
- **Why.** ESD5Z5.0 begins at 6.2 V and stands at 11.6 V with 9.4 A (p.3). The pin bears VDD + 0.3 V = 3.6 V (module p.21), the gate 6.5 V. And even a
  stop button with gold-plated contacts is recommended for 1 mA at least (EAO 84-5330.0040, p.3), and plain silver usually needs more: with less a
  film on the contact opens the circuit now and then, and the arm falls for nothing.
- **What to do.** 1 kohm between the clamp and the pin, another before `both.A`; `rstop` 150 ohm and `rclosed` 1 kohm: 2.9 mA, and 2.9 V at the gate.
- **How sure.** Certain for the current and the spark (R002: 8.1 A through IO4, made for 1.3 A, and through `both.A`). The rest depends on the button.

### 15. Nobody reads back whether the monitor still guards

- **What / where.** ina226_drv.c writes limit and mask once. If the chip loses them (its own dip of the supply, a discharge), it goes on measuring
  with ALERT off (p.27), and the only thing that opens the switch in a short is gone. What is left is 13 A for 500 ms, and that leads to HOLD: the
  switch stays closed.
- **What to do.** `guard_supply()`: above 20 A `cut()` at once. Read registers 6 and 7 back once a second.
- **How sure.** Certain by reading, rare.

### 16. Smaller

- a. **cpump** (main.nhl:71): 100 nF; TI asks for ten times the gate capacitance (p.15), two transistors make 120 to 170 nF, and takes 220 nF in its
  example. Certain.
- b. **IO2 is open.** Module p.13: a pull-up is recommended because of glitches. 10 kohm, as the package has at IO8; it belongs in the package.
  Certain.
- c. **A program that only writes is not guarded:** servos are met by their answers (guard.c:352-355), and SYNC WRITE has none. Learn the numbers from
  what is written, too, or ask for them as in 1. Certain by reading.
- d. **Baud rate.** Fixed at 1 Mbit/s (main.c:9); what the computer sets is ignored by the chip (TRM p.766, table 30.3-1). A write to register 6
  passes, and the servo is lost to this board. STATUS should say it; better, refuse that write. Certain.
- e. **No radio from 12 V alone:** `rdamp` 22 ohm x 350 mA (module p.22) = 7.7 V, and `din` is a diode for 150 mA. Harmless as long as nobody switches
  it on: a comment.
- f. **Plugging in a live USB cable:** V5 has 1 uF behind `dusb`. Calculated: 6.8 to 6.9 V for 7 to 15 us in spite of `tusb`; AP2112K bears 6.5 V
  (p.3). `power/usb-c-3v3` has the remedy already (0.56 ohm and 10 uF). To be measured.
- g. **Numbers of the servo.** 14 V, 2.7 A and 30 mA of the C018 are not in the document that the package names: that is the 7.4 V type (p.3: 4 to 7.4
  V, 2.5 A, 6 mA).
- h. **The stop lets the arm fall.** Emergency stop, over-voltage, a short and any reset take the supply away, and nothing brakes. That stands in two
  comments (main.nhl:93, guard.h:76); it belongs on the first page of the manual. Simulated: the elbow sinks by 23 degrees in 2 s, the shoulder stays;
  but that is the friction the model assumes. A resistor of 1 to 2 ohm with a transistor across VSERVO that closes when the switch opens would brake
  fast falls and empty the capacitors at once.
- i. **What LeRobot sets at the start** (P 16, no delay, limits of the gripper) never passes through the board in a test: `arm_lerobot.py` uses the
  bus only. 10 would have been seen.
- j. **Slow edge at `both.A`:** 10 kohm into the clamp's 80 pF; SN74LVC1G08 wants 10 ns/V (p.5). A gate with Schmitt inputs; the 1 kohm of 14 helps,
  too. Probably harmless.
- k. **`released` allows 11.5 to 12 V on VSERVO** (main.nhl:325), so `redteam` calls a supply of 11.4 or 12.6 V a stumble (R005), and that hides what
  matters. 9 to 14 V.
- l. **EN when a plug bounces** (R010): its 1 uF keeps the charge while 3.3 V dips. A diode from EN to 3.3 V across the 10 kohm. To be measured, for
  the chip has a brown-out detector as well.


## What "within 0.2 degrees of MuJoCo" is worth

The test (`arm.rs`, `moves_as_in_mujoco`: the plan asks for 1 degree, the test for 0.5, 0.2 are seen; one path of 5 s, every joint over more than 30
degrees) proves that Nihilo's bodies, their coupling to the servos and the way of a goal through USB, firmware and bus give the same angles as
MuJoCo's bodies on the same servos. It does not prove that a real arm moves so, for both sides share the servo: the same numbers of the package (the
losses of the gears are chosen to meet the datasheet's 2.94 Nm, not measured), the same formula of the profile by the same author, the same start,
11.97 V throughout, no contacts, and no backlash, which the datasheet puts at up to 0.5 degrees, more than the agreement. "Our mechanics agree with
MuJoCo's within 0.2 degrees" is true and worth saying; for "the simulated arm moves like yours" the angle and current of one real servo under a known
weight are missing.


## Checked and right

- **Controller.** EN 10k and 1 uF, IO8 up, IO9 with its own pull-up on a test point; IO18/19 are D-/D+; the boot log on IO21 meets a buffer that is
  off; the glitches at reset (IO6, IO7, IO10: 5 ns) do nothing; IO6 with its pull-up of 45k against `roff` is 0.6 V, below the 0.8 V of the gate, with
  little margin. The antenna looks over the edge.
- **Switch.** Pads of the XT30 against its drawing (square end at PLUS; the sheet prints no sign), order and direction of the transistors, gate at
  most 13.9 V, EN from the 3.3 V gate, OV 15.2 V (14.2 to 16.2 V with tolerances), open 1 us after OV and 2 us after EN: `rslope` does not slow that
  down. Normal start 3 A for 1.1 ms, where the diagram allows 8.9 A, and 5 A with the transistor at 80 C; with the worst tolerances at 15 V it is 5 A
  against 6.7 A, so the larger capacitor of 6 does good here, too. 24 V plugged in stays off.
- **Monitor.** Address, common mode, latch, ALERT after 0.30 ms typically and 0.46 ms at worst, bus pin behind a diode counted in (`DIODE_MV`).
- **Bus.** Both enables have a defined level without the chip, so a reset leaves the bus at rest; 3.2 V and 0.18 V against the servo's 2 V and 0.45 V;
  600 pF of cables and servos make 42 ns at 1 Mbit/s; contention stays below 27 mA; the turn-around works with a return delay of 0; order of the
  contacts of the sockets.
- **Supply chain.** L78M05: 0.29 W and +29 K at 12.6 V, 0.41 W and +41 K at 15 V. The two Schottky diodes let nothing back, neither into USB nor into
  the servos' supply. Both CC. XT30: 15 A.
- **Clamps.** SMBJ14A holds VSERVO below the 25 V of the capacitor; a reversed supply does nothing, also when plugged in live (simulated).
- **Guard.** Cutting the stop cable stops; after the stop it needs the button; a computer that dies in motion leads to HOLD; half a packet costs one
  question; the watchdog bites after 0.5 s and the switch is open then; a servo that answers with an error leads to HOLD with its number; a crashed
  program holds its last goal, as STATUS says.


## Could not be checked

- JST XH (403; it carries milliamperes only); a document of the 12 V servo; the diagram of the BSC014N06NS; how Windows and macOS set DTR and RTS.
- The layout beyond what P003 says; the antenna (its radio is not used); D+ with its pull-up while the computer is off (USB specification not read).
- ESD of the USB pair: known to be missing (R002: 24 A into IO18 and IO19), not judged again. The other 444 attacks.


## What I dropped after trying to refute it

- "Braking servos lift VSERVO above their 14 V": with a supply that takes nothing back it stays below 12.33 V (simulated).
- "The arm sags when it goes into HOLD": 0.2 degrees.
- "The slope slows the emergency stop": at most 2.4 mA against a driver of 2.4 A.
- "OV reacts to ripple": it recovers by itself in about 15 us.
- "Plugging in 12 V rings beyond the ratings": twice 15 V at most, and everything at VIN bears that.
- "The watchdog bites when the computer does not read": writing gives up after 20 ms.
