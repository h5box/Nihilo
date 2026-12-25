# Machine C, the arm with six joints, tried by somebody who has not built it

25 December 2026, `examples/arm6` of ba4884cd0, finished at 06:20 UTC. The tester had the README of the machine, the program, MuJoCo, OpenCASCADE and the makers' pages, and nothing from those who built it. The report below is the tester's own text and
speaks of that commit; the table says what became of it. The tester's programs are in `mine/`; `mine/out`, `notes/`, `work/` and `dl/` stayed with the tester. (Letters before 06:20 count otherwise: what was W1 is W2 now, W2 W3, W3 W4, W4 W7, W5 and W6 the same.)

## What follows from it

| | what is decided | whose | state, 06:25 UTC |
|---|---|---|---|
| H1, K1 | The first screen of the page says that the arm falls when it is stopped, how fast, how far a turning joint runs on, and what not to have below it; `safe coast` instead of `damp`. A brake that needs no current, a relay that shorts the phases of a motor without supply, is a change of the board: on the list of what comes next | page: `dynamics` | page done; the relay is not built, and the page says so |
| H2 | A joint that is held is waited for; the elbow presses with no more than 3 Nm; no joint of this arm turns faster than 2.2 rad/s, also after it was let go, and that is a promise in the scenario `blocked` | hub: `arm`; scenario: `dynamics` | tenth merge |
| H3 | After `held`, `silence` and `lost` `clear` lets every joint that answers go on holding; only `off` takes the force away. Until then one bold sentence on both pages | `arm` | done: `clear` holds, `off` lets fall |
| H4 | After each power-up `start` is refused until the line of the stop has been seen open and closed once | `arm` | done, and the joints get no 24 V before it either |
| W1 | A joint that calibrates is not sent `off` | `arm` | done, a35a1861b |
| W2, W3, W6, W7, F1..F3, F6..F8 | The stand gives way; `do N 4 0` once; the thermistor on both lists; `ratio -15`; the page | `dynamics` | done, ninth merge |
| W4 | An order that can be followed with one joint on the bench; the hub names the button in every state | `dynamics`, `arm` | done; `examples/arm6/bench` plays it |
| W5 | Three cables for the servos, with length, wire and plug, on the list of what to buy | `dynamics` | done |
| W8 | Spacers of 2 mm instead of 3, or a longer holder of the magnet; the grade of the magnet on both lists; the firmware refuses the angle by the magnitude that the encoder reports | `dynamics`, `joint` | magnet: done with a disc of 1.2 mm below it, spacers stay 3 mm; firmware: tenth, else eleventh |
| W9 | `servo N` numbers the one servo that is plugged in, `middle J` sets its zero, and a step for it in "The first time" | `arm` | done: steps 7 and 8 of "First switch-on" |
| W10 | The model of the chip kept its interrupt lines high over a reset (`cortex`, fd6088e0e). Tried again with it on the tester's own copies at 06:31: the hub is back on USB 0.51 s after its reset with 24 V on the joints, and the joint answers again after its own. `where` then says 0.0 six times, which it cannot know (F12). A scenario `hang` for the joint, the hub and the arm is still missing | `joint`, `arm` | model repaired, tenth merge; scenarios tenth, else eleventh |
| F4, F5, F10..F12, R3, R8 | The hub's page and its lines; `?` for a joint that does not know its place | `arm` | done |
| F9 | `permitted` belongs into the list of J021 | `machine` | tenth |
| F13, K2, K7..K10, R1 | The places of the boards; what the arm hangs by, how the wrist lags; the slot for the wires turned by 45 degrees; threads and the second disc on the page | `dynamics` | done; K10: the motor is turned, not the slot |
| K3, K11 | `speed 10` after each power-up; `watch` is on after `go`, off only by `watch 0` | `arm` | `speed` done; `watch` stays off, and the page says what a program has to do |
| K5, R7 | `limits { supply-current 2.5A }`; one number for the limit of the bench supply | `joint` | tenth |

## The report

**Would I stand beside it? No, not as it is drawn, and not beside the stretched-out arm even if everything below were repaired but H1.**
The electronics do what the page says: the stop takes the force away within half a millisecond, a torn bus or a blocked joint is noticed, nothing starts by itself. What is not safe is what follows:
the stop drops the arm at up to 4 m/s, `clear` drops it as well, a joint that was held jumps when it is let go, and a hub whose program stands still drops the arm and stays dead (W10). And it cannot be put into service by its own page: no joint can be calibrated (W1),
the encoders stand too far from their magnets (W8), the servos have the wrong numbers (W9), the shoulder ends at 61 degrees (W2).

Everything of mine lies in `mine/` (scripts), `mine/out/` (what they printed), `notes/` (what the program printed), `work/` (changed copies), `dl/` (makers' drawings).
"My model" is `mine/armmodel.py`: bodies, rotors and friction typed off the source by hand, in MuJoCo 4.2; it knows no board and no firmware. "Simulated arm" is `bin/nihilo -C examples/arm6 step`, driven by `mine/driver.py`:
the same boards, firmware and bodies as in the page's scenarios, with my own events.

## Could hurt somebody

### H1. The stop drops the arm at up to 4 m/s; nothing brakes it, though the source promises `safe damp`
My model (`mine/dampfall.py`), friction of the source: pressed at the page's own moment (shoulder at 9 deg, 0.86 rad/s) the last disc meets the table after 0.51 s with 11.4 rad/s, 4.05 m/s, 4.1 J in all moving masses
(3.8 m/s with twice the friction, 4.3 m/s with half of it); let go at rest 6 deg beside upright: 3.9 m/s after 0.8 s; let go at rest stretched out level: 2.4 m/s after 0.17 s (`mine/rest_fall.py`). The driven arm does 0.7 m/s.
As long as the Stand is as it is (W2) the elbow's drive meets it first, at 61 deg: 6.1 rad/s, 1.2 J, the disc at 2.2 m/s (`mine/fall61.py`).
ISO/TS 15066 allows a hand 280 N for a moment and gives it 75 N/mm: that is 0.5 J. The fall has eight times as much.
The simulated arm falls the same way (`mine/out/50_fall.txt`): 61.3 deg after 0.4 s with 5.9 rad/s, faster and faster (page: 62 deg); my model with the losses of the gear counted from the side that drives (`mine/backdrive.py`): 65.4 deg, 6.4 rad/s,
and 4.0 m/s at the table.
The page warns ("It falls when it is stopped"), but with an angle after 0.4 s, not with speed or energy. And `safe damp` in `hw/main.nhl` means "slowed by the shorted motor" (`nihilo explain language`). It is not: the line takes ENABLE from the
gate driver, all six gates go off, the motor turns freely. The firmware can do better: with the bus torn at the hub, but the line of the stop whole, or with a fault, the joints damp by themselves (2 Nm s/rad): the stretched arm then sinks with 0.94 rad/s, 0.33 m/s at the hand
(simulated, `mine/out/22c_dip_stretched.txt`).
**So today a torn wire is gentler than the emergency stop.**
What I would do: the stop, and a missing supply, short the three phases: a relay whose contacts close without current, or the three lower gates held by a stored charge.
Same model with shorted phases (2.2 Nm s/rad at the joint, from kt, ratio and resistance): 0.32 m/s and 0.02 J at the table.

### H2. A joint that was held jumps when it is let go: 3.3 rad/s where 2.2 is its limit, and nobody is told
Simulated arm (`mine/out/13_blocked.txt`): the elbow is held for 70 ms on the page's way, then free: 191 deg/s = 3.3 rad/s after 14 ms, 30 ms long above its limit of 2.2 rad/s (`speed 2.2rad/s` in hw/main.nhl; the README has 2); no line comes to the computer.
My model with the gains of hub.c (`mine/letgo.py`): 3.1 rad/s for the same; held for 109 ms, just before the hub gives up: 4.4 rad/s; the base held at full speed for 55 ms: 5.2 rad/s, that is 1.9 m/s at the hand.
Why: the way goes on while the joint stands, the spring of 120 Nm/rad fills up to 8 Nm within 40 ms, and on the joint's own board the limit is `speed_max = 20` rad/s (`examples/joint24/fw/main.c`), nine times that of the arm.
What I would do: `speed_max` 2.2 rad/s for this arm; let the way wait for a joint that is more than 1 or 2 degrees behind; and for base and elbow 2 to 3 Nm at most, for they need less than 1 Nm on the page's move and 0.41 to hold.

### H3. `clear` drops the arm, and the page tells to type it while the arm still holds itself
hub/README.md: "5. If a joint falls silent, is held or reports a fault, the others come to rest and are held ... 6. After any stop only `clear`, then `start`, move it again".
Simulated arm (`mine/out/13c_clear.txt`): the elbow is blocked, after 110 ms the hub says `stopped: joint 3 is held by something` and the arm holds itself. `clear`: `ok`, all six lose their force within 1 ms and the shoulder falls as after the stop
(49 deg/s, 62 deg/s after 50 ms, faster and faster). `start` in the same breath is refused: `no: joint 1 is not off yet`. Who types it by hand comes a second later; the way to the table takes 0.2 to 0.8 s (H1). On the way (`mine/out/18_dip.txt`) `clear` does the same.
The usual reason for "held by something" is somebody in the way: exactly then he reads the page and types `clear`. Only a comment in `hub/fw/hub.h` says that it means "off"; neither page warns.
What I would do: after `held`, `silence` or `lost` let `clear` go from held to held for all joints that still answer, and let only `off` take the force away. Until then one bold sentence on both pages.

### H4. A stop that does not work any more is not found before it is needed
hub/README.md says it: "Two wires of the stop's cable that touch each other stop nothing at all"; the same with a contact that has welded. Nothing looks for it: the hub starts an arm whose button it has never seen open.
What I would do: `start` is refused after each power-up until the line has been open and closed once ("press the button once and let it go"): some lines in hub.c, and the page asks for that test only once, before there is an arm. Better: a second contact.

## Would not work

### W1. No joint can be calibrated: the hub itself ends each calibration within a millisecond ("The first time", step 3)
Simulated arm (`mine/out/12_calibrate.txt`, `12c_calibrate.txt`): `do 1 2 0` is answered `ok joint 1 2 00000000`; the lamp of the joint (steady while it calibrates) is on at +0.5 ms, off at +1.0 ms and stays off; the rotor has not moved.
`get 1 64`, the resistance that the calibration in use has, was `3d4a57a8` before and is `00000000` afterwards: the old calibration is gone as well.
Cause: while the arm is off, hub.c sends each joint its "off" 500 times a second, and `nihilo explain firmware/foc` says of it: "JOINT_COMMAND_OFF is always taken and ends a calibration".
Counter-proof: the same with the bus cut 0.75 ms after the line: the lamp stays on, the calibration goes on.
Every scenario of the page writes the calibration by `set J 64..69` and `do J 6`, so none of them sees it. The page's own next steps then say (`mine/out/53b_start_uncalibrated.txt`): `here 0 0 0` -> `no: joint 1 3 refused 00000004`, `start` -> `no: joint 1 is not calibrated`: by its own page the arm can never be started.
What I would do: while a joint calibrates the hub sends it nothing; a test that does step 3 of the page through the hub; and an old calibration that stays until a new one is found.

### W2. The shoulder cannot pass 61 degrees: the elbow's drive runs into the Stand
`examples/arm6/build/solids/machine.step` (written by `nihilo -C examples/arm6 solids`), the exact solids cut with each other by OpenCASCADE (`mine/exact.py`):
60 deg: 0.26 mm of air; 62 deg: they overlap; 69 deg: 16 mm3 of Housing and 16 mm3 of BackPlate inside the Stand; 76 deg still; 77 deg free again. The same on the other side.
By hand: the elbow's drive has a radius of 55 mm at 120 mm from the shoulder axis, so it needs everything within 65 mm; the two side plates of the Stand reach out to 66.5 mm (corner at y = +-62, 98 mm above its foot). Range in the source, in hub.c and on the page: +-100 deg.
So "stretched out" (90 deg) is never reached, and `go 0 90 0 0 0 0` presses the drive with 8 Nm / 0.066 m = 120 N onto a printed corner until the hub calls it held: whose finger is there is caught. A falling arm ends there, too (H1).
`check` and `solids` say nothing of it; the page says "Nothing keeps the links from running into each other", but means the elbow and the wrist.
What I would do: cut the slanted edge of the two side plates 4 mm lower, and let `solids` turn every joint through its range.

### W3. `here 0 0 0` does not set the axes to 0 ("The first time", step 6)
Simulated arm (`mine/out/15_here.txt`): the shoulder stands at 5, 24, 13 degrees, each time `here 0 0 0`, answered `ok`; `where` then says 5.0, 0.0 and -11.0. `here` only tells in which of its turns the rotor is (24 degrees of the joint each);
the angle within it comes from the zero that the joint keeps, and that only action 4 sets ("the joint is at 0 now", JOINT.md). The page never tells to do that. In the simulation every rotor happens to have its zero at 0; in a real arm the magnet is glued
at any angle, so an arm that stands upright says anything between -12 and +12 degrees after `here 0 0 0`, each joint its own. The builder sees that `where` does not agree, as the page wants him to, and is told no remedy; whoever goes on has an arm that leans by as much.
`hub.h` ("the joints 1..3 are at these degrees now") says the same wrong thing.
What I would do: one line more in step 6: upright, `do 1 4 0`, `do 2 4 0`, `do 3 4 0` once and for good, then `here 0 0 0` after each power-up. The good side of it: a `here` that is wrong by less than 12 degrees does no harm afterwards.

### W4. "The first time" cannot be followed with one joint on the bench (steps 2 to 4)
Step 4 wants the button pressed "while a motor turns" and the hub to say `stopped: the stop is pressed`. With only joint 1 on the bus (`mine/out/16_onejoint.txt`): `start` -> `no: joint 2 says nothing`, `go 2 0 0 0 0 0` -> `no: it is off: start`.
The other motion, the calibration, does not run (W1), and if it did: pressed while the arm is off the button takes ENABLE away, but the hub says nothing (`hub_tick()` drops only `if state != OFF`; tried in `12_calibrate.txt`).
What I would do: tell to connect all three drives and the three servos on the bench for step 4, or a line `alone 1` for one joint; and let the hub report the button in every state.

### W5. The three servos hang on cables that no list has
`machine.md`, the README and `hw/main.nhl` know six cables, p1-p3 and b1-b3. The servos plug into `j4`, `j5`, `j6` of the hub, which lies on the table; their way goes over base, shoulder and elbow:
by hand (loops of 62 mm radius round the base for +-170 deg, 60 mm round the shoulder) about 0.7, 0.8 and 0.85 m, three wires each, 12 V and 1 Mbit/s on them. Feetech's specification of the STS3215, 6-7: the lead is 15 cm long.
What I would do: put them into the machine as cables with length and gauge, so that `machine.md` counts them, or one bus from servo to servo.

### W6. A motor as it comes does not run: the board wants a thermistor that nobody tells to buy
`examples/joint24/hw/main.nhl`: "The thermistor on the motor comes in by two wires. One that is cut reads as very cold ... the firmware knows both", and `celsius()` in `fw/main.c` gives -273 for an open input. The joint's own scenario `stall` with the two wires left out (`work/nontc`, `mine/out/nontc.txt`): 1.2 Nm for 30 ms, then none, and the answer `181##133 08..`: state 3, fault 8, "a sensor says what cannot be".
The maker's page of the mj5208 lists no sensor (https://mjbots.com/products/mj5208), and neither the README's "What to buy" nor `machine.md` nor JOINT.md's "First switch-on" says that 10 kohm (B 3988) have to be glued to the motor.
What I would do: a line on both lists and one in step 2 of "The first time".

### W7. The gear turns the other way round than the source says
16 rollers stand in the housing, each disc has 15 lobes (`mine/lobes.py` counts them in machine.step), the pins take off: output = -1/15 of the crank. `nihilo explain gear/reducer`: "output turns the other way round",
and `nihilo explain language`: "`ratio -15` ... as behind a cycloidal gear whose ring stands still". The arm's source says `ratio 15` three times, the firmware `.ratio = 15` without its `.reversed`.
So base, shoulder and elbow of a real arm go the opposite way of every scenario here, or the right way if the motor's wires happen to be crossed. Step 6 lets the builder find that out ("the signs as well"), but no page says what to do then.
What I would do: `ratio -15`, `.reversed = true`, and in step 6: "wrong sign: swap two wires of that motor and calibrate again".

### W8. By the page's own measures the magnets are too far from the encoders: 20 % too weak for the datasheet, and the firmware then refuses the angle
README: "The boards stand 3 mm behind the motors: each needs four screws M3 x 8 and four spacers". In `machine.step` the magnet ends 0.5 mm inside the outer face of BackPlate; the die of the AS5047P lies 0.694 mm above the board (its datasheet, figure 44,
[Infineon/ams](https://www.infineon.com/assets/row/public/documents/30/49/infineon-as5047p-datasheet-en.pdf)). That makes 3 + 0.5 - 0.694 = 2.81 mm from magnet to die. The field of a magnet 6 x 2.5 mm there, along the axis on the circle of 1.1 mm that the datasheet names, by two integrals that agree
(`mine/magnet_arm.py`, `mine/magnet_check.py`): 27.9 mT with N35, 30.5 with N42, 34.1 with N52. The datasheet wants 35 to 70 mT and says: "Below the minimum input magnetic field strength, the CORDIC magnitude decreases and the MAGL bit is set."
The firmware takes exactly this bit for a lost magnet (`FIELD_WEAK 0x0800` in `examples/joint24/fw/main.c`): no angle, no torque, fault 5, as in its own scenario `magnet-lost`. The chip itself is milder: with the bit set "the angle information is still valid", only noisier;
where a given chip sets it the datasheet does not say, so one joint may just run and the next one not. No list names the grade of the magnet, and in the simulation the field is a constant of 50 mT, so no scenario can see it.
What I would do: bring them 1 mm closer (47 mT with N35, 52 with N42): 1 mm of plastic between shaft and magnet, or spacers of 2 mm, if the phase wires still find room between plate and board; the grade on both lists; in JOINT.md and `joint24`
"0.5 to 2 mm above the encoder" instead of 2.5 (N35: 35 mT end 2.07 mm above the package); and let the firmware refuse the angle by the magnitude that the chip reports, not by this bit alone.

### W9. The three servos leave the factory as number 1; the hub wants 4, 5 and 6, and nobody says how they get there
hub/README.md: "4 wrist, STS3215, servo 4 ... 5 ... 6"; all three sit on one bus. ["The factory default ID of the servo is 1"](https://www.waveshare.com/wiki/ST3215_Servo). "First switch-on" numbers only the joints on CAN (step 6), the README of the arm nobody, and the hub's own
lines cannot do it: `do`, `set` and `get` refuse everything beyond joint 3 (`joint > HUB_ON_CAN`, hub/fw/hub.c:290). So three servos answer over each other as number 1, joint 4 is silent, `start` is refused. In the simulation they are born as 4, 5, 6 (`Sts3215C018(id: 4)`).
The same for their zero ("0 deg at step 2048"): the disc sits on 25 teeth, 14.4 deg each, so a fork stands up to 7 deg beside where `where` says, and neither the sheet nor a line of the hub deals with it (Feetech: "enter 128 for address 40").
What I would do: `servo N` (one servo plugged in, writes its number), `middle J`, and a step of its own in "The first time" before the forks are screwed on. Until then the list lacks an adapter for the servos' bus.

### W10. A hub, and a joint, whose program stands still is not brought back by its watchdog: dead until the supply is cut
Whole arm, `sim` with `at 600ms hang hub/mcu` (`work/hang`, `mine/out/armhang.txt`): the joints come to rest within 0.1 s and damp, 5.6 deg from upright nothing falls yet. After 212 ms the watchdog resets the chip, the switch opens, the 24 V sink to 12 within 60 ms, and the hub does not come back: lamp dark, USB
"the device does not answer", switch open. The hub alone (`work/hubhang`, `mine/out/hubhang2.txt`) stays like that for the 1.8 s that I looked. So the arm falls, all three places are lost, and the computer is told nothing but that a serial port has gone.
Where it stands: a copy whose lamp pulses between the steps of `main()` (`work/hubwd`, `mine/out/hubwd4.txt`): after the reset `hal_half_init()` returns, `hal_can_init(BOARD_JOINTS, ..)` never does, and the watchdog is only started after it.
What does it: each joint that hears nothing for 100 ms says so once, unasked (JOINT.md: "also once unasked when a fault comes"), and these frames reach a hub whose program is dead. With joints that keep quiet (`work/hubwd2`, patience 5 s in the bench's `simple_joint.c`; `mine/out/hubwd5.txt`),
or with the arm off (`mine/out/hubwd2.txt`), the hub is back 13 ms after the reset and closes its switch. Whether a real chip stands there too, or only the model of its CAN unit that keeps the frames over the reset, I cannot tell from outside.
**A joint does the same** (`examples/joint24` alone, copies `work/jointhang`, `work/jointhang2`; `mine/out/jointhang.txt`, `jointquiet.txt`): its program stands still while it pushes with 1.2 Nm: it goes on pushing with 1.26 Nm for 165 ms, whatever the hub says, then the watchdog takes ENABLE away, and it never answers again.
With commands coming in meanwhile `hal_can_init()` does not return, as in the hub; without them `hal_motor_init()` does not. That it is two different units on two chips speaks for a model that does not reset them with the chip, but then the watchdogs of this arm have never been tried at all.
No scenario of the joint, the hub or the arm hangs a program, so nobody has seen it; the pages do not mention a crashed hub or joint.
What I would do: find out which of the two it is (a board with an STM32G4 and this firmware does); a limit of time in both functions, the watchdog started before them, and a scenario `hang` for joint, hub and arm that expects an answer after the reset.

## False statements

F1. README, "The first time", 2: "`NUMBER` 1, 2, 3 in `examples/joint24/hw/main.nhl`". There is no NUMBER in that file (`grep -rn NUMBER examples`): it stands in `examples/arm6/hw/main.nhl` and `examples/joint24/fw/main.c`.
    JOINT.md tells another way ("Number the joints one at a time": parameter 1 over the bus, action 5), hub/README.md a third ("Give each joint its number with one joint at a time on the bus"). One of them should be the way.
F2. README, "What it bears": "The motor of a drive gives 3.7 Nm for long ... That leaves about 0.24 kg at the last disc for long". 3.7 Nm are 10 A x 0.0273 Nm/A x 15 x 0.90. This arm's gears are 0.78 everywhere else on the page
    and in the source: (10 x 0.0273 - 0.0129) x 15 x 0.78 = 3.04 Nm. Minus the 2.93 Nm that the arm needs for itself that lifts 0.05 kg at 0.36 m (the 20 g of the example in it), not 0.24 kg. To hold still, where friction helps, 0.24 kg are fine.
F3. README, "What to buy": the table charges twice. `nihilo -C examples/arm6/hub check`: 204.62 USD; the same hub without the three servos and the button: 20.40 USD. So the 205 USD contain the servos (87.30) and the button (96.92),
    which stand below once more, one with "29 USD each", the other without a price. The 103 USD of a joint contain its motor: 29.34 USD without it. Whoever adds the table up pays 309 USD too much; it is 515 USD of parts, not 823.
F4. hub/README.md: "the board has never been routed". README: "`nihilo fab --draft` lays out both with every connection". One of them is old.
F5. hub/README.md: "1.5 mm2 for plus and for minus ... thinner ones would [need a fuse]"; README and source: 1.3 mm2 (gauge 16, 1.31 mm2). The fuse of 15 A does protect 1.31 mm2; the sentence is wrong, not the cable.
F6. README: "the blow that stops the rotor was three times as strong for a moment". That is no force but the momentum of the rotor divided by the time over which one looks: 0.0126 kg m2 x 1.08 rad/s = 0.0136 Nm s; my samples of 0.5 ms show 28.5 Nm
    (`mine/out/13_blocked.txt`; 0.0136 / 0.0005 = 27), samples half as long would show twice as much. What a tooth feels is given by the stiffness: 0.0073 J in the rotor and the 0.04 deg at 8 Nm of `solids` make 13 Nm, the 320 Nm/rad measured
    on a printed one (`explain gear/reducer`) 2 Nm; at 2 rad/s 24 and 4 Nm. `solids` says the discs hold 2.9 x 8 = 23 Nm: by the page's own number they would break.
F7. README names the elbow as the one joint for which hub.c allows more than the arm. It allows more for three others, too: nod 100 for 90, aside 100 for 80, roll 170 for 150 degrees. Turned in the exact solids, `WristTurn` meets the servo of the
    wrist from 85 deg aside on and `WristNod` the servo of the forearm from 93 deg on (`mine/collide2.py`).
F8. `hw/main.nhl` of the arm: "Computing one takes ten to thirty minutes" against 8 minutes in the README; `examples/joint24/hw/main.nhl`: "10 A at stall ..., 2.6 Nm at the joint" against 4.1 Nm in JOINT.md. Hub 150 and joint 117 parts on the page,
    153 and 119 by `check`.
F9. J021 says "this rests on ..." and `nihilo explain J021` "The help lists all that keeps the net alive if it fails alone: ... chips". The gate that drives ENABLE itself, `permitted` (an AND of one gate on each joint board), is not in the list of
    51 names (`notes/check.txt`), though the two gates before it are (`again`, `edge`). If its output stays at its supply, ENABLE stays up: a copy with ENABLE held up by a resistor gives J020 at once. Nor are the two wires of the button's own cable
    in it (H4). README repeats: "It lists what the stop rests on".
F10. hub/README.md, "Minus first": "If the minus of a joint is loose in its XT30, the current of its motor takes that way, 10 A through a contact for 1 A". The joint's board has a resettable fuse in that way (`BUS_GND -- thin: Ptc1210v30 -- GND`, holds 0.5 A, trips at 1 A;
    JOINT.md, "The board", tells it). What happens now is that this joint loses its ground and lets go. And a joint of this arm draws 2 A at most, not 10.
F11. hub/README.md, 6: "After any stop only `clear`, then `start`, move it again". Not after the button: the 24 V behind the switch are gone, and 0.20 s after the press the joints' own 3.3 V die with them (`mine/out/50_fall.csv`), and with those the place. Simulated arm, button
    pressed for 0.4 s, then let go: `clear` -> `ok`, `start` -> `no: joint 1 does not know its place: here`. So after every use of the stop somebody has to lift a fallen arm of 6 kg into a pose he knows and type `here`. The README of the arm says that a lost supply loses the place,
    neither page says that the button does it. (By eye is enough: `here` only has to be right within 12 degrees, W3. That belongs on the page.)
F12. `where` then says `ok off 8.6 8.0 10.3 6.9 5.3 11.2` for an arm that stands at 8.7, 81, -13.7, 7.0, 5.3, 11.1: the shoulder is wrong by 72 degrees, the elbow by 24, and nothing marks it. While it is "stopped" the same line has a `?` for each joint that does not answer.
    `hub.h`: "the degrees of all". What I would do: `?` for each joint that does not know its place.
F13. `machine.md`, "Boards ... middle of its underside, mm": j1 at 0 0 20 of the base is 12.4 mm behind BackPlate (34 mm, `mine/gap.py`), not the 3 mm of the README: 0.6 mT at the encoder. j2 at 0 0 74 of the turret and j3 at 120 0 -60 of the upper arm lie inside the
    motors of shoulder and elbow. The places are only good for the mass; the sheet gives them to the builder.

## Weak

K1. **What turns goes on turning after the stop**, and the page says only that all six "let go". Base at its 2 rad/s, arm stretched out: 35 deg more in the next half second and still 0.5 rad/s then, 0.22 m at the hand; 18 deg with twice the friction (my model,
    `mine/level70.py`). The short of the phases of H1 would stop that within 4 deg.
K2. **The arm hangs**: only the spring of 120 Nm/rad carries the weight. Stretched out the shoulder stands 1.0 deg below what it was told (simulated, `22c`; 2.93 / 120 = 1.4 deg without the help of friction), 6 to 9 mm at the hand, with 0.5 kg 2.2 deg. The page's "within 0.35 degrees of what it was told" comes from a pose
    25 deg from upright. `joint_group.h` has `feed` for the weight; hub.c does not write it.
K3. **No slow arm.** `go` has no speed and the limits are compiled in: the first long way of a new arm runs with 2 rad/s, 0.7 m/s at the hand. A line `speed 10` (percent), 10 after each power-up, costs little.
K4. The discs of the gear hold 2.9 times 8 Nm (`solids`), and the page speaks of a blow three times as strong (F6). By hand (`mine/hertz.py`: shares of the rollers from the pitch point, line contact of Hertz on 10 mm of PA12) the hardest roller presses with 28 to 49 MPa at
    8 Nm and with 48 to 75 at 24 Nm; PA12 begins to give way under the surface at about 80. So it holds 8 Nm well and such a blow just about, new and dry; nobody has counted how often. The forks of the wrist hold 2.7 to 3.6 times the 3 Nm of a servo, 8 times what hub.c lets it
    give; the foot 9 times, the rest 6 to 700 times its load.
K5. J005: "nobody says what j1, j2, j3 may draw ... its cables are not judged". For an arm whose README warns of its cables that is the check one wants. `limits { supply-current 2.5A }` in `examples/joint24` would do (8 Nm at 2 rad/s: 1.95 A, below).
K6. J020 names the same way (hub/can, j1/can, j1/rfault, j1/dbrake) for three different sabotages: gate removed, resistor across it, wire moved. It finds them all and shows none.
K7. Nobody says how exact the hand is: `solids` has 0.5 deg of play in each drive (3 mm at the hand sideways at the base, 3 mm when the shoulder goes over the top), and with the stiffness that was measured on a printed gear (320 Nm/rad) another 0.5 deg at 2.9 Nm.
K8. b2 is 350 mm. By hand, from the board inside the Foot (z = 20) through its slot, half round the drive (62 mm x 170 deg = 184 mm) and up to the board behind the shoulder's motor (z = 200): about 390 mm. An estimate against an estimate.
K10. **The phase wires come out 45 degrees beside the slot that is meant for them.** The maker's drawing of the mj5208 has them at 226 deg, the four M3 of the stator at 0, 90, 180, 270 deg; BackPlate has its slot (22 to 28 mm from the axis, 16 mm wide) at 0 deg, and the
    motor can only be turned by quarters. So three thick wires go 20 mm sideways in the 7.6 mm under the turning bell. In `machine.step` the motor is a plain cylinder, so nothing shows it. Turn the slot by 45 deg, and say on the sheet that the wires are tied down.
K9. The wrist lags: on the page's way nod, aside and roll are up to 2.2, 1.6 and 4 deg behind their way (`mine/lag.py`), the big joints 0.1 to 0.4. "All six so that they arrive together" is true of the plan.
K11. **The computer dies, or its plug is pulled: by default nothing happens.** The arm goes on to its goal and holds it for ever; `watch` is off after each start of the hub, and only the last step of the page names it. A program that sends a hundred goals leaves the arm at the last.
    Better: on after `go`, and off only by `watch 0`.

## Friction

R1. The sheet does not say: that the 4 x 2.5 mm of BackPlate are threads M3 and the 6 x 3.3 mm of Output threads M4 (the STEP has plain holes); a tolerance for one seat of a bearing or pin; that the second disc goes in turned by half a turn
    (`mine/discs.py`; of the 15 ways in which it meets the rollers one fits the pins, and it has no mark); screws for the foot, glue, spacers (the README has those), a plate for the button.
R2. `watch 200` typed by hand stops the arm 0.2 s after that very line. Step 8 should say that it is for a program.
R3. "no: out of range" does not say which joint; `+5`, `1e3` and a number of more than six digits are "six numbers in degrees".
R4. The README cites `registry/link/arm-mj5208/README.md` for what a drive bears; `nihilo explain link/arm-mj5208` does not show it.
R5. The first `nihilo step` said nothing for 21 minutes while it built the simulator (four cores shared with others).
R6. The minus wire of a joint cannot be cut in a scenario although hub/README.md calls it the wire to fear: `p1.wire1` does not exist, because all boards share one ground.
R7. The first set-up is told twice and not alike: JOINT.md limits the supply to 3 A for the calibration, the README to 1 A; the number goes in by parameter 1 there, by a new build here (F1).
R8. A supply that goes from 24 to 30 V at one stroke is told as `power: short circuit behind the switch: clear`, and the arm falls. Within 6 ms it is not noticed (below), so this needs a plug that is put in under voltage or a battery; the sentence is wrong all the same.

## Tried and found good

**The stop** (simulated arm, `mine/out/10_stop.txt`, `11_`, `13_`, `14_`, `22b_`; the first sample is 0.5 ms after the press):

| pressed | ENABLE of the three gate drivers | told after | what goes on moving, simulated | my model |
|---|---|---|---|---|
| on the page's way, 280 ms after `go`, all six at their fastest | 0.01 V at the first sample | 1 ms (page: 2.5) | shoulder 9.1 -> 17.1 deg after 145 ms, 61.3 after 400; base runs on 1.4, elbow 3.1, nod 1.8, aside 1.2, roll 4.8 deg | 17.6, 65.4; 1.6, 3.4, 1.6, 1.1, 4.4 |
| 3 ms after `start` | the same | 2 ms | nothing moves | |
| at rest, held stretched out level | the same | 2 ms | shoulder +1.7 deg, 1.5 rad/s after 30 ms; from rest without a start +5.7 deg, 2.8 rad/s after 70 ms | +5.8 deg, 2.9 rad/s |
| while the blocked elbow pushes with 7.9 Nm | the same | 1 ms | the push is gone in the next sample (0.7 Nm, then 0) | |

- The servos let go by a line of the hub within 10 ms; their 12 V last longer: 11.6 V after 105 ms, 6.9 after 145 (the 24 V then stand at 7). Who relies on the voltage alone waits that long.
- The button let go: 24 V are back within 10 ms by themselves, ENABLE is up, no joint gets force, `start` and `go` are refused ("something stopped it: clear"). Nothing moves by itself but what falls.
- J021 for the whole arm: no error. Nine copies of one joint (`mine/stops.sh`, `stops2.sh`, `notes/stop-one*.txt`): AND gate removed -> J020; 10 kohm across it -> J020; contact 3 of the bus moved to the fed side of the button -> J020; pull-up on the line -> J020;
  ENABLE held up by 1 kohm -> J020; plus and ground swapped in the cable -> J002; the servos' 12 V and the 24 V asked for as well -> J020 for both (the page says that the wrist is not in the proof); pull-down on the joint forgotten -> still J021, rightly,
  for three others remain, and the list then names those. Every sabotage was noticed within three seconds.

**What goes wrong on the way** (simulated arm; "10 deg" is the page's way at 700 ms, "level" the arm stretched out and held)

| | what moves | what the computer is told | how it goes on |
|---|---|---|---|
| supply of the shoulder torn for 300 ms, 10 deg | nothing for 0.14 s, its capacitors carry it; then the shoulder brakes a little, lets go when its 3.3 V are gone (0.2 s) and falls: 28 deg and 115 deg/s after 0.36 s; the others come to rest and hold | `stopped: joint 2 has fault 4` after 142 ms | `clear` (all fall, H3), `start` -> `no: joint 2 does not know its place: here`, `here`, `start`; a second is the same |
| the same for 50 ms, 10 deg | nothing at all, 18.4 V left | nothing | by itself |
| the same for 50 ms, level | after 25 ms (10 V) the shoulder gives up and sinks with 0.94 rad/s, 0.33 m/s at the hand, on and on, also when its 24 V are back | `stopped: joint 2 has fault 4` | `clear` (all fall, H3), `start` |
| the big supply dead (0 V at the plug of the hub) for 60 ms, 10 deg | base and elbow stand after 15 ms; the shoulder is braked for 20 ms, then falls: 12.7 deg after 0.12 s; when 24 V are back nothing moves by itself but what falls | `stopped: joint 3 has fault 4` after 1 ms; then the hub is dead, too, and its serial port gone | the hub closes its switch by itself 20 ms after the supply is back; open the port again, lift the arm, `here`, `start` |
| the program of the hub stands still, 4 deg | all at rest after 0.1 s, big joints damped; after 0.21 s the watchdog resets the hub, 24 V go, the arm falls when the joints' own supply is gone | nothing but a serial port that has gone (W10) | pull the plug, lift the arm, `here`, `start` |
| the program of one joint stands still (joint alone on its bench) | it pushes on with its last force for 165 ms, then lets go for good; the button should cut it off as ever, for the line does not ask the program (J021) | it does not answer: `says nothing` after 34 ms | cut the supply (W10), `here`, `start` |
| CANH and CANL, or CANH alone, torn at the hub, stop line whole | the big joints come to rest within 60 ms, after 100 ms they damp: the shoulder sinks with 0.05 rad/s at 10 deg; the wrist comes to rest on its own way | `stopped: joint 1 says nothing` after 38 ms | mend it, `clear` (H3), `start` |
| the whole bus torn at the hub, stop line too | all three big joints without force at once: the shoulder falls, base and elbow run out; the wrist comes to rest | the same after 38 ms | lift the arm, mend it, `clear`, `start`; the places are kept |
| bus and stop line torn before the elbow | elbow without force at once, runs out 2.8 deg; the others come to rest and hold: within 0.3 s by hand (roll: 1.2 / 6 + 6 / 100 = 0.26 s) | `stopped: joint 3 says nothing` after 38 ms (page, for joint 2: 36) | mend it, `clear` (H3), `start` |
| bus and stop line torn before the shoulder (the page's `cable-cut`) | shoulder and elbow without force at once: the shoulder falls, 0.92 rad/s after 60 ms, the elbow runs out 2.5 deg; base and wrist come to rest and hold | `stopped: joint 2 says nothing` after 38 ms (page: 36) | lift the arm, mend it, `clear`, `start`; the places are kept, for the supply stays |
| only the wire of the stop to the elbow (contact 3 of b3) | the elbow without force at once, the others come to rest and hold | `stopped: joint 3 has fault 10` after 2 ms | the same |
| the elbow is held on the way | the hub gives up 110 ms later; base still after 0.12 s, shoulder, nod, aside after 0.16 to 0.2, roll after 0.28 s (page: "within 0.3 s"); then all hold, the base creeps 0.01 deg in 0.17 s; the elbow pushes no more (0.09 Nm), let go it does not move | `stopped: joint 3 is held by something` | `clear` drops the arm (H3); let go before the 110 ms are over: H2 |
| 24 V sag to 12 V, 10 deg | nothing: after 80 ms the big joints are within 0.01 deg of the way at 24 V, the wrist within 0.1 | nothing; `power` says 12.0 | by itself |
| 24 V climb to 30 V in 6 ms, then all turn back | nothing: 29.92 V stay, no joint faster than told | nothing | by itself |
| three goals within 0.6 ms, far apart | no jump, no joint above its speed | `ok` three times | by itself |
| goals of 500 deg, `1e3`, `nan`, five or seven numbers | nothing | `no: out of range`, `no: six numbers in degrees` | |
| the computer silent, without `watch` (the default) | the way goes on to its end (K11) | nothing | |
| `watch 50`, then half a line and silence | all come to rest | `stopped: no line for too long` after 50 ms | `clear` (H3), `start` |
| a wrong `here` (`0 48 0` upright) | `start` holds where the arm stands, no jump; `go 0 40` then goes to -8, smoothly and within the limits (first 80 ms: `mine/out/57_wrong_here.txt`); below 12 deg it does no harm at all, above that the joint is wrong by 24 or 48 | `ok`; `where` says 48.0 | the ranges are off by as much, so nothing keeps the arm from the table: `here` again |
| a cable of a servo torn (not in the simulation) | by reading: without its signal the servo holds its last goal with a third of its force until its 12 V go, without 12 V it is loose; the others come to rest and hold | `stopped: joint 4 says nothing` after 34 ms (`MISSING` in hub.c counts for all six) | mend it, `clear` (H3), `start` |
| two joints with one number | nothing: `start` is refused (hub alone with two played joints 1, `work/hubwd2`, `mine/out/twins.txt`) | `where` -> `off ? ? 0.0 ..`, `here` -> `no: joint 1 does not answer`, `no: joint 2 does not answer`, `start` -> `no: joint 1 says nothing` | one joint at a time on the bus, then its number (F1) |

**What still moves or has force although the stop is pressed, and does the page say so?** What falls (yes); base, elbow and wrist run out (no, K1); the servos, until the hub's line or, if the hub is dead, until their 12 V are gone after 0.1 s
(README: "not in that proof", no time); the servos for good if the transistor of the switch has died and the hub does not reach them (hub/README.md says it); all of it if the two wires of the button touch, or a contact welds (says it, H4), or a second
board feeds contact 3 of the bus (says it). The hand in between: a joint without force still has 0.2 Nm of friction (base, by hand), so an upright arm stays upright within some 4 deg and falls when it is touched (nobody says it).

**The numbers of the page**

| page | mine | from |
|---|---|---|
| to hold itself 2.9, 0.41, 0.12, 0.04 Nm | 2.928, 0.405, 0.123, 0.040 | my model, `qfrc_bias` at rest |
| 240 + 120 mm, 6 kg, a drive 1.6 kg | 240 + 119.7 mm, 5.996 kg, 1.608 kg | sum of the links of the source |
| 67 N at 120 mm | 66.7 | 8 / 0.12 |
| the others stand within 0.3 s after that | 0.28 s, roll last; by hand 1.2 / 6 + 6 / 100 = 0.26 s | simulated, `mine/out/91_blocked_rest.txt` |
| held: noticed after 110 ms | 110.1 by hand, 110 simulated | 0.12 rad behind at 1.08 rad/s: 0.111 s; `mine/blockcalc.py` |
| cable cut: 36 ms | 34 to 36 by hand, 38 simulated for joint 1, 2 and 3 | 17 ticks of 2 ms and the line |
| the stop is told after 2.5 ms | 1 to 2 | simulated |
| 62 deg after 0.4 s | 61.3 simulated, 65.4 my model | `mine/backdrive.py` |
| there after 0.7 s | 0.696; simulated 0.699 | roll is the slowest: 0.524 rad / 1.2 rad/s + 1.2 / 6 rad/s2 + 6 / 100 rad/s3 |
| each joint within 0.35 deg of what it was told | -0.06, +0.33, +0.10, -0.11, -0.14, -0.20 deg | simulated, `mine/out/92_move_end.txt` |
| 0.5 kg for moments | 0.94 kg by the shoulder (8 x 0.78 Nm), 0.75 kg by the wrist (1 Nm) | on the safe side |
| a third of 3 Nm | 30 kgf cm = 2.94 Nm at 12 V | Feetech |
| the arm can tip its foot | 4.6 Nm hold it down, 8 Nm lift it | weights times half the foot |
| 400 times slower than the arm | 379 | processor time of the simulator, `mine/cpu_rate.sh` |
| 205 and 103 USD | 204.62; joint in the machine 29.34 without its motor | `check`, changed copies in `work/price` |

**Current**, by hand from kt = 0.0273 Nm/A, 52 mohm in each phase (winding, transistors, shunt), ratio 15, 78 % (`mine/currents.py`)

| | by hand | simulated |
|---|---|---|
| a joint that pushes with 8 Nm and stands | 19.5 A in the motor, 30.9 W, 1.29 A in its cable | 1.45 A through the hub's shunt, all boards and servos included |
| the same at 2 rad/s | 46.9 W, 1.95 A | |
| all three so, three servos blocked | 5.9 + 1.7 = 7.5 A: the supply of 10 A is enough | |
| shoulder lifts the stretched arm and speeds up | 0.84 A | |
| lost on p3 (0.7 m, 1.31 mm2, 20 mohm) | 27 mV at 1.35 A, 39 mV at 1.95 A | 24 mV |
| the arm goes down with 2 rad/s, held by the shoulder | gives back 2.2 W, its board eats 1.2 W: nothing happens to 24 V | |
| the arm falls with the gates off | 11 rad/s x 15 x 0.0273 / 1.5 x 1.73 = 5.2 V between two wires: far below 24, nothing flows back | V24 sinks as if nothing turned |

**Mechanics**: motor: 4 x M3 on 25 mm fit BackPlate, 3 x M3 on 16 or 17 mm (the maker ships both) go through holes of 3.6 mm on 16.5 mm; servo 45.2 x 24.7 mm, discs 4 x M3 on 14 mm: agree with Feetech's drawing, and M3 x 6 reach 2.4 of 2.5 mm and 1.9 of 2.1 mm of its thread;
seats of 61800, 61805, 61811 are 19, 37, 72 mm; the board of 76 mm goes through the 88 mm in the back of the Stand; what does not fit is W8. The order of the sheet can be followed: no screw is covered before it is turned. Turned through the whole range nothing meets but
what W2 and F7 name (228 pairs of parts, `mine/collide.py`). The fuse, 10 A, 1.31 mm2 fit each other.

## Could not try

- The minus wire of a supply cable, a cable of a servo: neither exists in the simulation.
- The page's four scenarios as they are, and its table against MuJoCo (a test of the repository). I did the same events with `step`, and my own model beside them.
- The way back of `move` ("back within 0.3").
- `nihilo fab --draft`, KiCad's check, `redteam`, `faults`: nothing of the finished boards.
- The depth of the threads in the motor (its maker gives none; the sheet wants 4.0 and 4.2 mm), whether the plugs of the last servo can go in (a gap of 4 to 10 mm), the fits of printed seats, prices of printing, milling and the supply.
- Heat over minutes, noise of the switching, play and springiness of the gears, the real friction. All of it hangs on the friction of the source, an estimate: with twice as much the fall is slower by 6 %, with none the shoulder is at 91 deg where it is at 49.
