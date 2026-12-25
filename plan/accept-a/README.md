# Machine A, tried by somebody who has not built it

24 December 2026, with the program of 07b4aa3d. The tester had the page `examples/arm-driver/README.md`, the program and LeRobot 0.7.1 as
PyPI has it, and nothing from those who built the board. The whole report stands below, `tools/` is what it was measured with.

**What it says in one line:** an unmodified LeRobot calibrates, reads and moves the arm, and nothing ran away in 39 trials; but four things
are refused, and the simulated arm falls far too gently.

## What follows from it

**A** has to be repaired before the arm is called finished, **B** by 25 December 08:00 UTC, **C** goes into docs/STATUS.md if nobody gets to it.

| | what | whose |
|---|---|---|
| A1 | After the 12 V were gone for a second, the arm moves by itself 0.33 s after they are back. Whoever stands beside it has pressed nothing. A supply that was gone is a stop like the others: the servos get their 12 V, hold where they are, and the button (or register 32) lets them go. `plug-out` has to expect just that | `arm` |
| A2 | A gripper that has closed on something counts as a blocked joint and stops the whole arm after 1.2 s, or after 10 s. Gripping is what this arm is for. The gripper may press on something for as long as its own limit of torque allows, and no longer than its heat does; then it eases off, and the other five go on. Which servo is the gripper is a register, 6 as delivered. A scenario with an object of 20 degrees between the jaws, for a minute | `arm` |
| A3 | Told to hold at 270 degrees/s a joint runs on for 38 degrees and is then thrown back by 38 at up to 224 degrees/s, because the board holds the place at which it noticed. It has to hold the place at which the joint comes to rest: no way back | `arm` |
| A4 | The friction of the simulated servo is not that of the published one. Without a supply the lift sinks 17 to 23 degrees in 2 s, where the published servo (BAM, `feetech_sts3215_12V`, any of its six models) falls 100; and at rest the poses differ by up to 1.7 degrees. Whoever tries the emergency stop here learns that it is gentle, and it is not. Take the friction that depends on the load from the published model, both ways of the gear, name it as the source, and compare with BAM's own MuJoCo coupling: poses within 1 degree, the fall within a tenth of the time | `arm` |
| A5 | The page: line 22 (see A1); lines 51 to 53 (MIN and MAX stand still before the hand moves as well: "when they have moved and then no longer change"); that LeRobot says nothing while the board holds, and that the light and the registers 16 to 20 of number 200 do; that a jump of the goal goes through at the full 288 degrees/s, and so does the first goal after the start; that on a computer slower than a fifth of real time LeRobot gives up while it connects. Two small programs in `computer/`: one says why the board holds, one writes register 32 | `arm` |
| B1 | A leak of 0.5 uA through the switching transistor makes the board say "transistor dead" (16) and never start. A real one of its kind may leak more than that. It looks like the simulation: IN_N of the monitor moves in steps of 0.5 mV, which are 250 mA here, while IN_P follows at once. Two pins that are read against each other need the same fineness | `reader-sim`, then `arm` with a test |
| B2 | `--live` has no way to press a button or to pull a cable at a moment one chooses, and `arm.report` prints nothing there. A second terminal, `build/live/control`, that takes `set PART.STIMULUS VALUE` as a scenario writes it, and answers | `runtime` |
| B3 | `nihilo explain step` does not know the JSON that `nihilo step` speaks. The tester learned it from error messages, and calls it the best part of the program | `dynamics` |
| B4 | docs/STATUS.md says of this board that "there is no fuse": it has one of 15 A. The data sheet named for the C018 is that of the version for 7.4 V | `arm` |
| C1 | `nihilo sim` is silent for 41 s behind "building the simulator" | `cpu` |

## The same trials with the repairs

Repeated on 24 December, 22:00 to 22:50 UTC, with the same tools and the same LeRobot, on bc261a33 (A1 to A3) and 66ceb17b (A4), by somebody
who has not made the repairs either.

| | before | now |
|---|---|---|
| A1, 12 V gone for a second (`c4`) | six joints moved by 38 to 88 degrees by themselves | `hold`, reason "low supply"; no joint moves until the button |
| A2, something between the jaws (`c3g`: 20 degrees wide, goal 23 degrees behind) | the whole arm stopped after 1.2 s, "servo 6 blocked" | the arm goes on, the gripper eases off |
| A3, the line of the servos or USB lost at 280 degrees/s (`c2j`, `c5j`) | on by 19 and 38, then thrown back by 20 and 38.5 degrees at up to 224 degrees/s | no way back: 0.1 degrees of 88.7 and of 80.0 |
| A3's rest | | a joint held at full speed still runs on by up to 39 degrees: nothing in the servo brakes harder |
| A4, five poses at rest against MuJoCo with the published servo (`p1`, `compare_bam.py`) | up to 1.7 degrees apart, more than one degree in 2 to 5 of 30 | **up to 0.22 degrees** with BAM's best model M6, up to 0.7 with M1 and M2, 1.1 with M3; more than one degree in 0 of 30 with M6 |
| A4, the fall after the emergency stop, from the moment the servos lose their supply (`fall_from_press.py 0.02`; the lift has sunk 10, 30, 60 degrees after) | hung in the air, or 17 to 23 degrees in 2 s | on its way 0.32, 0.51, 0.72 s, MuJoCo 0.31, 0.51, 0.74; from upright 0.23, 0.38, 0.54, MuJoCo 0.25, 0.41, 0.57; stretched out 0.18, 0.32, MuJoCo 0.19, 0.32; from the usual pose 0.30, 0.50, 0.72, MuJoCo 0.36, 0.57, 0.83 |

What the elbow does after the lift has hit its stop still differs by 4 to 25 degrees: a blow is another thing for each program. And
the arm falls: whoever presses the button should have a hand below it.

To repeat a trial: a folder with `tools/`, `device/` (a copy of `examples/arm-driver`), `evidence/`, `bin/nihilo`, `cache/`, `dl/so101/so101_new_calib.xml` of
TheRobotStudio/SO-ARM100, `dl/bam` of `better-actuator-models` 1.2.0, `.python` with the path of a Python that has LeRobot, `.mujoco` with one that has MuJoCo.

---

# The report

24 December 2026, 20:02 to 21:20 UTC. Everything was measured on the simulation; there is no real board and no real arm here.

How to repeat: `cd` into this folder, `export NIHILO_CACHE=$PWD/cache PATH=$PWD/bin:$PATH MU=$(cat .mujoco)`.
`tools/repeat.sh NAME` runs one trial again on a fresh copy of `device/` (25 to 70 s) and leaves `evidence/NAME.*`:
`NAME.bench.txt` what was done to the board and what its registers said, `NAME.<program>.txt` what LeRobot printed,
`NAME.<program>.jsonl` every goal and reading, `NAME.truth.csv` the true angles (`arm.report`), the servos' supply and the light.
`$MU tools/fault.py NAME a..b ..` tells what the joints did between those seconds after my program began to move.
The trials run on `nihilo step`: the board's USB port is a pseudo terminal as with `--live`, LeRobot is the same, my programs read the
simulated clock, so that of a slow computer nothing is left but LeRobot's own patience of 50 ms by the clock on the wall. Two faults were repeated with `--live`: scenarios `my-stop` and `my-usb` in `t/live-f`.

## Verdicts

| | |
|---|---|
| 1 Walk | works as written, on the second attempt; LeRobot is the published one |
| 2 Pose | LeRobot reads the true angle (0.04 deg). Against MuJoCo with the published servo **not within one degree: 1.7 deg**; with weight and stiffness alone 2.3. The 60 deg move is right |
| 3 Faults | no runaway in any of 39 trials. 1, 2, 5, 6, 7: good at the usual pace; **held at full speed a joint swings on 38 deg and back at 224 deg/s**. 3: safe, but nobody is told, and **a gripper that holds something counts as blocked**. 4: **the arm starts by itself when the supply comes back**. 8: jumps pass at full speed |
| 4 Three sentences | true in the simulation |

## 1. The walk

| Point | Measured | Command | Evidence |
|---|---|---|---|
| Is this LeRobot the published one | RECORD of lerobot 0.7.1: 742 files agree, 0 differ, 0 missing. rustypot 1.16.0: 9 agree. pyserial 3.5: 37 agree. `feetech-servo-sdk` is not installed and this LeRobot does not use it: the extra `feetech` is rustypot and pyserial | `$(cat .python) tools/records.py` | `evidence/01-records.txt` |
| does anything change it from outside | no: no `.pth` but setuptools' own, no editable install, no links, no variables of Python or LeRobot; `sitecustomize` is the distribution's own | | `evidence/01b-nothing-hooked.txt` |
| and are the RECORDs those of PyPI | 717 files of the wheel on PyPI (sha256 5ec1db64..f550) and 8 of rustypot's (792d031d..bb77) are the installed ones, 0 differ | `tools/against_wheel.py` | `evidence/01-against-pypi.txt` |
| `pip install 'lerobot[feetech]'` | by the packages' own metadata enough: 44 needed, none missing. Not tried in a new environment | | `evidence/06-install-line.txt` |
| `nihilo check` | 1.0 s, no error, one note (M006, supports for printing) | `nihilo check` | `evidence/02-check.txt` |
| `nihilo sim` | 18 of 18 scenarios pass, 95 s; the first 41 s of it nothing but "building the simulator" | `nihilo sim` | `evidence/03-sim-all.txt` |
| `nihilo sim calibrate --live` | port after 1.4 s; ran at 0.32 to 0.80 of the clock, median 0.54, and says so every 5 s | `tools/start_live.sh walk calibrate LOG` | `evidence/04-live-calibrate.txt` |
| `lerobot-calibrate`, first attempt | **failed**: second Enter 60 s after the start by the clock on the wall, `ValueError: Some motors have the same min and max values` - the hand had not begun to lead the arm yet | `tools/calibrate.py` | `evidence/04-calibrate.txt` |
| second attempt | saved 111 s after the start. Travel found / true: pan 217.4/220, lift 198.3/200, elbow 190.6/193.7, wrist 187.1/190, gripper 106.9/110 deg, so 1.7 to 3.1 deg short of the stops | `tools/calibrate2.py` | `evidence/04-calibrate-2nd.txt` |
| `nihilo sim lerobot --live`, `wave.py` | port after 1.3 s; LeRobot asks for its file, Enter; 9.6 s; the arm waves by 38.5/19.1/-21.3/-28.2/43.3 deg and is back within 1.9 deg | `python computer/wave.py /dev/pts/N` | `evidence/05-wave.txt`, `05-live-lerobot.txt` |
| Ctrl-C ends it | at once, with the simulation behind it; the link `build/live/pc` stays and leads nowhere | `python3 tools/ctrl_c.py t/ctrlc lerobot 8` | `evidence/47-ctrl-c.txt` |

## 2. Is the arm where LeRobot believes it is

Goals: pose 0 [30,0,0,0,45,20], 1 stretched out [0,80,-80,0,0,50], 2 [-60,-45,60,-40,-90,80], 3 [80,40,10,-60,120,50], 4 [-20,-80,80,70,0,5] (pan, lift, elbow, wrist, roll in degrees, gripper in percent).

| Point | Measured | Command | Evidence |
|---|---|---|---|
| read back after 2 s minus sent, pose 0 | -0.46 +0.26 **+3.38** +1.19 -0.56 -0.59 | `tools/repeat.sh p1` | `evidence/p1.*` |
| pose 1, stretched out | 0.00 +1.05 **+3.65** +1.10 +0.57 -0.58 | | |
| pose 2 | -0.48 +1.31 +0.18 +1.10 +0.46 -0.64 | | |
| pose 3 | +0.18 +0.88 +1.82 +0.97 -0.57 +0.49 | | |
| pose 4 | +0.40 +0.44 -0.04 -0.51 +0.48 +0.43 | | |
| what LeRobot reads against the true angle | at most 0.04 deg apart, once the calibration's own offsets are taken off (pan -0.79, lift +0.20, elbow +0.62, wrist -0.02, roll -2.68 deg: the roll's stops are not symmetric) | `$MU tools/compare.py p1 poses` | `evidence/22-poses-vs-mujoco.txt`, `21-offset.txt` |
| **the same poses in MuJoCo**, the maker's bodies on the published servo (BAM `feetech_sts3215_12V`, coupled by BAM's own MuJoCo code, P 16, 12 V, 18.2 Nm/rad) | **largest difference 1.7 deg**: stretched out the board's lift rests 1.1 deg from its goal, MuJoCo's 2.8 (friction model m1); the elbow 3.7 against 2.0. With BAM's best model m6 1.44 deg, with m2 to m5 1.46 to 1.72. More than one degree in 2 to 5 of 30 | `$MU tools/compare_bam.py p1 poses` | `evidence/22b-poses-vs-published-servo.txt` |
| why | the board's servo has a gear loss of 52.3 % that the published one does not have (`nihilo explain servo/sts3215`, `explain status`). With the same loss as friction in MuJoCo the largest difference is 0.58 deg: bodies and stiffness are right, the friction is the program's own. It bears the arm as well: with it the arm hangs in MuJoCo without a supply too, `$MU tools/fall.py` | `$MU tools/compare.py p1 poses` | `evidence/22-poses-vs-mujoco.txt`, `31d-fall-with-the-loss.txt` |
| weight and stiffness alone, no friction, which is the order's question to the letter | stretched out the lift sags 2.7, the elbow 1.4, the wrist 0.4 deg; the board's arm 1.1, 3.7, 1.1: up to **2.3 deg** apart | `$MU tools/compare.py p1 poses` | `evidence/22-poses-vs-mujoco.txt` |
| 60 deg in one joint at 50 Hz (pan, lift, elbow, both ways) | 98 % of the way after 0.41 to 0.44 s, through LeRobot within 2 deg after 0.40 to 0.46 s; **no overshoot**; fastest 233 to 274 deg/s. Published for the servo at 12 V without load: 0.222 s/60 deg = 270 deg/s (waveshare.com/st3215-servo.htm). MuJoCo with the published servo: 0.41 to 0.42 s, 254 to 277 deg/s | `tools/repeat.sh s60; $MU tools/step60_bam.py` | `evidence/23-step60.txt`, `23b-step60-vs-published-servo.txt` |

`nihilo motion`, which the order counts on, refuses the device (E002, "it has no joints"): I took so101_new_calib.xml of TheRobotStudio. The data sheet that the servo's package names is that of the 7.4 V version.

## 3. When things go wrong

My program moves all joints to and fro, 0.25 Hz, at most 63 to 73 deg/s (pan, roll), and goes on sending. "Light out" is the moment in which the board stops the arm. After every stop but one the arm needs the button (or register 32) and then walks back.

| Case | The arm | LeRobot tells | What the user has to do | Faster or further than expected | Trial, evidence |
|---|---|---|---|---|---|
| **1 emergency stop** pressed 2 s, released | light out after 1 to 10 ms, supply below 4 V after 24 ms; pan, wrist, roll and gripper stop within 3.5 deg, elbow and lift sink, the elbow 9 deg in 2 s, the lift 17 in 2 s and 61 in 4.2 s; from upright the lift falls 100 deg in 2 s, from stretched out 55 in 1 s. Releasing changes nothing. A tap of 20 ms is enough | `ConnectionError: Failed to sync read 'Present_Position' from motor IDs [1, 2, 3, 4, 5, 6] after 3 tries. motor 1: Operation timed out` at each reading | release, button; a program that goes on sending goes on by itself. One that died: started before the button it says `Missing motor IDs: 1..6`, after it it works. `tools/clear.py` (register 32) does as well as the button | no: 30.8 deg/s until a joint meets the program, then up to 89 for some tenths of a second to catch up (the later rows: "31, then 73") | `c1 c1n c1p c1t c1w c1u c1s`; `31-estop.txt`, `31b-fall.txt` |
| the same with `--live` | **the arm hung 7 s without a supply and did not move by 0.1 deg**. The simulation's own terminal says "servo 1 reports a wrong voltage" and so on, not that the board has stopped | the same | the same | no | `45-live-stop*` |
| **2 bus wire breaks** between servo 2 and 3, mended after 3 s | all joints hold after 83 to 94 ms; from the break to standstill 9.6 deg at most (roll). The delivered harness cuts servo 3 alone; with 3 to 6 behind the break the same. If the 12 V break too, the elbow sinks 18 deg | `.. after 3 tries. motor 3: Operation timed out` (servo 3 alone: `Parsing error`); after mending nothing at all, though the arm stands | button | no: 31 to 34 deg/s, then 71 (90) | `c2a c2b c2c`; `32a..32c` |
| **3 joint blocked** for 5 s | 1.3 s after the pan has hit it all six hold (reason 6, servo 1); until then it pushes and the others go on. When it is free nothing happens | **nothing**: readings and goals go on without an error. Started again while the board holds: `Failed to disable torque after 1 tries on 'shoulder_pan' ..: Operation timed out` | find out by himself that the board holds, then the button | no: 31 deg/s, then 72 | `c3 c3r`; `33-blocked.txt` |
| 3, goal only 12 deg behind the obstacle | not seen as blocked: pushes with 1.2 A as long as it lasts | nothing | nothing | free again it snaps 10.7 deg at 92 deg/s | `c3k`; `33c` |
| 3, **the gripper closes on something** 20 deg wide, goal 5 % | the goal lies 23 deg behind the surface: **the whole arm stops 1.2 s later** (reason 6, servo 6). After the servos have been without supply once, so that the limit of 50 % that LeRobot has written counts, it takes 10 s (reason 10, servo 6, overload) | nothing | button, and again after each such grip. A goal 8 deg behind the surface goes well for 10 s (`c3m`) | no | `c3g c3h c3m`; `33b-grip.txt`, `33d-gentle-grip.txt` |
| **4 supply at 8 V** for a second | holds after 0.11 s; from the sag to standstill 9.6 deg at most, 3 of it come back; stays so when the 12 V are back | nothing | button | no: 31 deg/s | `c4`; `34-supply.txt` |
| **4 supply at 0** for a second | without supply after 0.11 s; nothing sinks by more than 0.1 deg in that second | the ConnectionError of case 1, then reads again | nothing: **0.33 s after the supply is back the arm moves by itself**, 31 deg/s, 20 to 49 deg in the next two seconds, to where the program is | **yes**: nobody has pressed anything | `c4`; `34-supply.txt`, `41-walk-speed.txt` |
| **5 USB cable** pulled 3 s, on the bench and with `--live` | holds after 54 ms; from the pull to standstill 4.6 deg at most | the ConnectionError of case 1, then reads again; the arm stands | button | no: 31 deg/s, then 73 | `c5`; `35-usb.txt`, `46-live-usb*` |
| **6 `kill -9`**, started again 4 s later | goes to the last goal (6.6 deg in 0.3 s) and stays there with its torque on, as `explain status` says | the new program connects without a question | nothing | no; LeRobot takes the torque away for a moment when it connects: elbow 0.6 deg here | `c6`; `36-killed.txt` |
| **7 second program** opens the port | the first goes on, no error, no jolt | the second: `ConnectionError: Could not connect on port '/dev/pts/0'. Make sure you are using the correct port. Try running lerobot-find-port` | close the first | no | `c7`; `37-second-program.txt` |
| **8 goal outside** the range: pan 170 and -400, lift 200 | stays within the calibrated range: 108.5, -108.5, 99.2 deg (the limits that LeRobot wrote into the servos) | nothing | nothing | full speed, 281 to 288 deg/s | `c8a`; `38a-outside.txt` |
| 8, roll 175 (its calibrated range is the whole turn) | runs into its stop at 163 deg with 281 deg/s; after 1.2 s all hold (reason 6, servo 5) | nothing | button | yes, into the stop | `c8c`; `38c-roll-stop.txt` |
| **8 jump by 90 deg** between two samples, one joint and all six | there in half a second with 280 to 288 deg/s, 254 for the lifting elbow; no overshoot, supply stays above 11.78 V | nothing | nothing | the board lets every jump pass; the page does not say so | `c8b`; `38b-jump.txt` |

**At full speed.** The same faults while the pan jumps by 90 deg and runs at 262 to 274 deg/s (`tools/repeat.sh c1j`, `c2j`, `c5j`; `$MU tools/fullspeed.py`; `evidence/50-faults-at-full-speed.txt`):

- Emergency stop: the light is out after 6 ms, the pan goes on for **34 deg**. The published servo without torque would go on for 74 to 78 deg from there: nothing brakes.
- USB cable pulled: the board takes hold after 30 ms, but where the joint was at that moment. The pan **swings on for 38 deg and back again for 38 deg, at up to 224 deg/s**, all within half a second. Wire of servo 3 broken: hold after 141 ms, 19 deg on, 20 deg back at up to 143 deg/s. It stays within the range that the program had asked for, but nobody beside it expects an arm that is said to hold to throw itself back. At the usual 70 deg/s the same swing is 3 deg.

**No runaway.** In the 37 trials with LeRobot on the bench no joint that had torque was ever further than 1.1 deg outside of the range between the goals sent so far, its start and the place where its supply came back (`$MU tools/runaway.py`, `evidence/49-runaway.txt`). The fastest: 289 deg/s in a jump of the goal, 137 in a fall, else 92. One joint moved on with the supply back and without torque: when a stop is cleared while no program sends, the servos get 12 V but nobody switches their torque on, and an arm that is still falling falls on, 20 deg in `c1p`.

While the board holds, no kind of write gets through (WRITE, SYNC WRITE, REG WRITE with ACTION, torque off), and none makes it jump while it walks: `raw2`. Reaction times of all trials: `evidence/30-reaction.txt`; walking speeds: `evidence/41-walk-speed.txt`.

## 4. Three sentences

| Sentence | Measured | Command | Evidence |
|---|---|---|---|
| "asks every servo what it bears and opens the switch 0.3 s after the start if that is less" | **true**. Servo 4 says 8 V: 12 V come at 0.24 s and go at 0.60 s, 0.36 s; reason 17, servo 4. Each press of the button gives it another 0.36 s of 12 V. The C001 itself cannot be tried, the compiler refuses it (C003) | `tools/repeat.sh r2` | `r2.*` |
| "goes slowly, 31 degrees/s, to where the program is by now" | **true**: 30.8 deg/s, median over six joints after five stops, 25.6 to 34.4. Then it is let go: up to 89 deg/s for some tenths of a second until it has caught up with a program that moves at 70 | `$MU tools/walk.py c1 10` | `41-walk-speed.txt` |
| "the board notices the first and says so (reason 16), not the second" | **true**. Transistor dead in motion, then the stop: reason 1, half a second later 16; the servos keep 11.35 V. Dead from the start: 16. Wires touching: the stop opens and the arm moves on, 78 deg in 2 s, reason 0. "It stops nothing" is too dark for the first: the firmware withholds the goals and the arm stands after 6 deg, with its supply on | `tools/repeat.sh s4`, `s2`, `s3` | `42-dead-transistor.txt`, `43-stop-touch.txt` |

## Other sentences of the page, tried on the way

| Sentence | Measured | Command | Evidence |
|---|---|---|---|
| "After ten minutes of holding it sinks" | the board does: 600.0 s after the hold began the torque goes down, 3 s later the 12 V go. The simulated arm does not: lift 0.0, elbow 1.9 deg, it hangs (see the gear loss above) | `python3 tools/sink.py` (20 min) | `44-sink-short.txt`, `44-sink.csv` |
| "a supply above 14 V" lets the arm fall | true: 14.5 V, off after 14 ms, reason 3, stays off until the button | `tools/repeat.sh c9` | `c9.*` |
| "a reset of the board" lets the arm fall | true: light out after 7 ms, reason 14, until the button; the gains that LeRobot has written are still there (P 16) | `tools/repeat.sh c11` | `c11.*` |
| "If all six servos hang .. on one, the board holds the arm when they take more [than 3 A] for some seconds" | true: four joints press gently, 3.55 A together, 12.5 s later the arm is held, reason 19, LeRobot silent. With 4 written into register 33 the same press goes on to the end, 17 s | `tools/repeat.sh c10`, `c10s` | `c10.*`, `c10s.*` |
| "speaks to servos at 1 Mbit/s only and refuses to set another rate" | true: a write to register 6 of a servo gets no answer and changes nothing | `tools/repeat.sh raw` | `raw.bench.txt` |
| "The arm lies folded, waves, and lies down again" | true | | `05-wave.txt` |
| "it then takes that much longer" (a computer that is too slow) | not only that: LeRobot waits 50 ms by the clock on the wall for an answer. Below a fifth of the clock's pace it gives up while connecting, `Failed to disable torque after 1 tries on 'elbow_flex' ..: Operation timed out`: 6 of 8 connects at a pace of 0.08 to 0.14 failed, none of 35 at 0.21 and more; one with `--live` failed at 0.21. The page does not say so. To try again at a quieter moment is all there is to do | `python3 tools/connects.py` | `48-connects.txt`, `48-connect-failed-*` |

## False or misleading

On the page `device/README.md`:

1. Line 22, "After a stop the arm holds or has no supply until somebody presses the button or a program writes 1 into register 32": not after the supply was gone. When it comes back the servos get their 12 V by themselves and the arm walks to where the program is. The delivered scenario expects just that, without a button: `nihilo sim plug-out`; with LeRobot moving the arm: `tools/repeat.sh c4`.
2. It does not say that **holding an object counts as a blocked joint**: a gripper whose goal lies 23 deg behind the surface of the object, which is what a leader arm sends whose gripper is simply closed, stops the whole arm after 1.2 s, or after 10 s once LeRobot's own limit of 50 % counts. 8 deg behind it goes well. `tools/repeat.sh c3g`, `c3h`, `c3m`.
3. It does not say that LeRobot tells its user **nothing** of a hold (blocked joint, 8 V, mended wire, plugged-in cable): positions come back, goals are swallowed. Only the light on the board and registers 16 to 20 of number 200 tell, and the page mentions neither the light nor how to read them. LeRobot itself cannot write register 32 (it knows only names of registers of its own motors); four lines with its bus library can, when LeRobot has let go of the port: `tools/clear.py`.
4. "The emergency stop lets the arm fall ... nothing brakes" is right for the real arm, but the simulation shows something else: stopped with `--live` the arm hung 7 s in the air without a supply and did not move by 0.1 deg; from the usual pose it sinks 10 deg in 1.2 s and 23 in 2 s where the published servo falls 10 deg in 0.3 s and 100 in 2 s. Who tries the stop in the simulation learns that it is gentle. `$MU tools/fall_bam.py c1 c1w`.
5. "Press it again when the columns MIN and MAX no longer change, about 60 seconds after": they do not change in the first 40 s either, because the hand holds the arm still, and 60 s hold only at the full pace. Pressed then, LeRobot ends with `ValueError: Some motors have the same min and max values`. "When they have moved and then no longer change" would do.
6. "If the switching transistor dies with a short .. it stops nothing": gentler than that in the simulation, the firmware stops the arm by holding back the goals; its supply stays on.
7. "The arm holds" is not "the arm stands": taken hold of at 274 deg/s a joint swings on 38 deg and back at up to 224 deg/s. `tools/repeat.sh c5j; $MU tools/series.py c5j 0 4.2 5 0.04`.
8. It does not say that jumps of the goal pass at the full speed of the servos, 288 deg/s, and so does the first goal of a program after the start: 80 deg in half a second, all joints at once (`tools/repeat.sh c8b`, `c12`); 31 deg/s are only for the way back after a stop.

In the program's answers:

9. `nihilo explain status | grep "there is no fuse"` against `grep -n fuse README.md hw/main.nhl`: the board has one, 15 A.
10. The comparison that `explain status` gives for the arm (within 0.2 deg of MuJoCo) is one of the program's servo with itself, which it says; against the published servo it is 1.7 deg.
11. `cd device; nihilo motion`: "this is a device, and it has no joints" (E002), although `world/so101` in its harness has five and a gripper.
12. `arm.report` prints the true angles in `nihilo step` and says nothing at all in `--live`.
13. The data sheet that `nihilo explain servo/sts3215` names for the C018 describes the version for 4 to 7.4 V (19.5 kg cm); nothing in it is about 12 V.

## Frictions, by the time they cost me

| Time | What |
|---|---|
| 6 min | The arm and MuJoCo differ by more than a degree: to find out that it is the friction and not a mistake of mine I had to build the servo three times (own model, own model with the program's loss, the published model) |
| 5 min | On a computer that others load to 25 LeRobot did not connect at all for a while, see "it then takes that much longer" above; seven starts in vain |
| 4.5 min | `--live` offers no way to press the stop or the button, to pull the cable or to see the true angles. Faults at a chosen moment need an own scenario with fixed times, or `nihilo step`, whose JSON is written down nowhere: `explain step` does not know it, I learned it from its error messages. After that it is the best part of the program |
| 4 min | Two calibrations, the first of them in vain (5. above); the simulation lived at 0.32 to 0.80 of the clock, median 0.54, on 4 cores that others use too |
| 2 min | A servo C001 cannot be put into the harness: the compiler refuses it (C003). Right for a product, but so the page's own warning cannot be tried as it is written; I took a C018 that says it bears 8 V |
| 2 min | My harness with a contact across the switching transistor, open, 100 Mohm, never started: reason 16 from the start. A leak of 0.5 uA does the same; Infineon allows the BSC014N06NS 1 uA at 60 V and 25 C (from a search result, I did not open the data sheet). It looks like the simulation, not the board: the monitor's input IN_N moves in steps of 0.5 mV, which are 250 mA at 2 mohm, while IN_P follows at once; the firmware's limit is 50 mA. `tools/repeat.sh s5`, `evidence/42b-leak.txt` |
| 1.5 min | `nihilo sim`: 41 s without a word behind "building the simulator" |
| 1 min | How to write register 32 or read the reason: no example, no program for it in `computer/` |
| 1 min | `nihilo motion` refuses a device; bodies taken from the maker's file |
| 10 s | The order names the package `feetech-servo-sdk`; LeRobot 0.7.1 has none |

## Not tried, not verified

- Anything on a real board, a real arm or real servos. Nobody has built the board, which the page says.
- A real USB port: a pseudo terminal does not vanish when the cable is pulled, gets no new name, and has no DTR and RTS. With those two lines a computer can reset this chip, and a reset lets the arm fall; whether that happens when LeRobot opens or closes the port the simulation cannot show.
- "It breaks 300 A at 24 V": Littelfuse's pages refuse (403), a search shows 300 to 400 A at 32 V DC for other values of the series. Neither checked.
- `pip install 'lerobot[feetech]'` in a new environment: it would not fit into this folder's gigabyte.
- A second program that is not LeRobot, or runs as another user, on the port.
- Backlash of the gears, which the simulation leaves out; heat in sockets, cables and servos; how hard a grip a real servo bears before the board stops it.
- That the published servo model (BAM) and its MuJoCo coupling are right about friction: I took them as they are published. Neither they nor the program's gear loss were compared with a real servo.
- The scenarios for a short circuit, a hot servo and a supply the wrong way round ran as delivered (18 of 18); I did not repeat them with LeRobot.
