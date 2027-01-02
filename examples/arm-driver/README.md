# A board for the robot arm SO-101

USB-C to the computer, 12 V from a power supply, six bus servos STS3215, an emergency stop that needs no
firmware. The scenarios in `hw/main.nhl` run the firmware with the servos and the weight of the arm: goals,
the stop, blocked joints, cut and shorted wires, a supply that is reversed, too low or too high.

**Before anybody orders or connects anything**

- **Servos for 12 V only**, STS3215-C018. The parts list of the SO-101 names the C001 for 7.4 V: it has the same plug and the same
  numbers, and 12 V are too much for it. The board asks every servo what it bears and opens the switch 0.3 s after the
  start if that is less. Do not try.
- **The emergency stop lets the arm fall.** It takes the supply away, and nothing brakes. So do a short circuit, a supply
  above 14 V and a reset of the board. In the simulation, stopped on its way, a joint has fallen 10 degrees after 0.32 s, 30 after
  0.51 s and 60 after 0.72 s. **Nobody may stand or reach below the arm**, and what it carries falls with it.
- What "needs no firmware" rests on: `nihilo redteam "mad in stops"` replaces the firmware by 48 that hold the pins high, low,
  open or against each other, and 0.2 s after the button the servos have less than 4 V with each. It does not try firmware that
  talks to the monitor, nor broken parts beside bad firmware. Until 25 December a pin that was made an output held the stop.
- The switch also opens by itself above 20 A, once the firmware has told the monitor to: with firmware that never does, only
  the fuse stops a short circuit.
- **It does not start into a heavy load.** What already takes 6.6 A when the switch closes counts as a short circuit: the
  servos stay off until somebody presses the button or a program clears it. With 6 A it starts. The same holds when
  all cables were out for a moment. Servos without torque take far less.
- **The button of the stop needs two contacts that open**, as the usual ones have or take as an addition, and four wires: contact 1 to the wires 1 and 2
  of the plug, contact 2 to 3 and 4. With one contact the board never starts.
- The stop has two ways: each contact opens a transistor of its own in the 12 V. If a transistor dies with a short, a contact
  welds or the two wires of a contact touch, the other way still stops the arm. The board looks at the second transistor before each start and at both
  contacts at each press. If they do not agree (reason 20) it stays off until the button is pressed and both open; a dead first transistor (reason 16) ends only with
  a repair. With no servo connected, what is left in the capacitors goes in 0.15 s after a stop, but only if the second contact opens. If that has welded
  it takes some 3 s (by hand: 12.6 V, 570 uF, 4.7 kOhm); six servos that hang on it empty them within 0.2 s. A contact that welds is noticed when somebody presses: press it before each use. Nobody has judged this by a standard, so it belongs to no safety category.
- **One part broken, and then a second one.** `nihilo faults` judges with one part broken. In three scenarios something is wrong already: a contact that has
  welded, the other one, and a supply the wrong way round (`accidents` in `safety`). With one of these ten faults on top, the board does not keep its promise:
  - *A welded contact, and the other one bridged as well*: `stop.P1 to stop.P2`, `stop.P2 to stop.P4`, `clean.A to V3V3`, `stop.P1 to stop.P3`,
    `stop.P2 to stop.P3`, `stop.P3 to stop.P4`. The stop does nothing then. Each of them alone leaves the stop working. **Nobody is told before
    somebody presses the stop**, and then the board says "the two ways to stop do not agree" and stays off; `stop.P2 to stop.P3` keeps it off from the next
    start on. So the press before each use is what finds the first one.
  - *A reversed supply, and the first switch cannot close itself*: `high.GATE open`, `high.GATE to GND`, `high.shut stays-open`, `high.SRC open`. The servos
    then see up to 3.2 V the wrong way round; what they bear their maker does not say. Alone each leaves the stop working. With the gate loose or on ground the arm gets no supply, or
    the board says that the switch does not open. **`high.SRC open` stays unnoticed in daily use**: the arm starts, moves and stops as ever, and only
    a short in the servos' cables shows it, for the switch then opens too little. Look at the polarity of a supply before you plug it in.
- **Before the first servo** put a loose lead into its socket and measure: black has to be ground, red 12 V, the third is the signal. The
  order of the contacts comes from drawings, and nobody has held a real plug against them.
- What voltage destroys a servo its maker does not publish. 12 V or 24 V on its data wire, or 24 V on its supply, are judged for this board
  only: afterwards look at every servo.
- The supply needs a limit of its own, 9 V to 12.6 V, 5 A or more. The fuse on the board, 15 A,
  is soldered in: once it has melted the board is broken anyway. It breaks 300 A at 24 V; a battery that gives more needs one in its wire.
- **For good the board carries 3 A per socket and 8 A in all.** Above 8 A it holds the arm after half a second, above 3 A times
  the number of sockets after some seconds. The fuse bears 11 A for good in a room of 25 °C, less when it is hot. Six blocked
  servos take 16 A until the board holds them; at 40 % of their torque, 1.1 A each, they would take 6.6 A, which the fuse
  bears. At 8 A for good it gets some 110 °C hot in a room of 40 °C and may get 125: an estimate from the computed heat at 9.5 A.
- One socket bears 3 A for good. If all six servos hang behind each other on one, the board holds the arm when they take
  more for some seconds. Spread them over more sockets and write their number into register 33 of the board, number 200.
- **The first firmware** goes in through USB. If the computer finds no serial port, hold the pad `tboot` to the pad `tgnd` while
  you plug the cable in.
- Every later firmware goes in through USB alone. On a real ESP32-C3 that has been done ten times in a row (docs/TRUTH.md), on this
  board never, for nobody has built it.
- The narrowest copper of the servos' 12 V carries 1.4 A per mm of width at 7.8 A. `nihilo fab` computes 22 K above the board
  at the nominal 16 A, which makes 5 K at 7.8 A by the square of the current; the formula of IPC-2221 for an outer strip of that
  density, 5.6 mm of 35 µm copper, gives 9 K. Neither has been measured.
- A spark into a servo's socket runs through up to 62 mm of copper before a clamp takes it, where 10 mm are wanted. What
  reaches the parts behind it is not computed: touch metal before you plug in a servo.
- It speaks to servos at 1 Mbit/s only and refuses to set another rate.
- A program that sets RTS and clears DTR at the port of the board, as tools that load firmware and some terminals do, resets the chip,
  and the arm falls. LeRobot on Linux does not. What programs on Windows and macOS do nobody has looked at.

### First switch-on

By hand, for the first board of a series and for every board after a repair. You want a supply of the laboratory with a limit for
the current, a voltmeter, the stop with its cable. No arm yet, and no servo until step 6.

1. Look: the red wire of the supply at the contact marked plus of the XT30, no solder between the contacts of the sockets.
   Without any supply measure ohms from ground to the middle contact of a socket and to 3.3 V: below 100 ohm at either is a short.
2. USB alone, no 12 V, no stop. 3.2 to 3.4 V at one side of the resistor `rio2`; nothing at the middle contact of the
   sockets. Write the firmware (above). `python computer/why.py` and the port has to answer something: then chip, firmware and USB work.
3. The limit of the supply at 12 V and 0.3 A, the stop **not plugged in**, and its plug in. The middle contacts have to stay below 0.1 V, and
   `why.py` says that the stop is pressed or its cable is off, and a supply of 11.8 to 12.2 V. The board alone takes some 30 mA. If the servos'
   contacts have a voltage now, stop here: the switch or what stands before it is broken.
4. The limit at 2 A: the capacitors behind the switch take 1.5 A while they fill, and a supply that gives way then counts as one that
   broke down (reason 15). Plug in the stop, not pressed. **Still nothing at the sockets**: closing it is not enough. Press the button of the board. Within half a second the middle
   contacts have 11 to 12.5 V.
5. Press the stop: below 4 V within 0.2 s, and `why.py` says so. Pull its cable instead of pressing: the same. Then hold the button of the board and press the stop
   again: the same. **A board that fails one of the three is not to get an arm.**
6. Measure the three contacts of the lead for the servo as said above. One servo, lying on the table with nothing on its horn, the limit at 3 A:
   press the button, and `why.py` must name no fault. Give it its number now, if it has none: all new ones are number 1.
7. The others, one at a time, still without the arm. With two on the bus that have one number the board holds and says reason 9.
8. The arm, on a table where it can fall without hitting anybody, the limit at 5 A. Small goals first. Then the stop in motion, once, with a
   hand near nothing: it falls.

What step 3 to 5 expect are the promises of the scenarios `released` and `stops`. Nobody has done this with a real board yet: if a step says something
else than here, believe the voltmeter.

When the computer lost the board and does not find it again, though the cable is in, the button makes it look anew.

After a stop the arm holds or has no supply until somebody presses the button or a program writes 1 into register 32. Then it
goes slowly, 31 degrees/s, to where the program is by now. After ten minutes of holding it sinks,
and as soon as a program has told all its servos to let go, as LeRobot does when it disconnects. LeRobot gets no answer to that and says
that it could not reach the motors; the arm sinks all the same. `fw/guard.h` lists all reasons.
That holds for a supply that was gone, too: when it is back the servos hold where they are, and wait. Told to hold at full speed
a joint runs on for up to 40 degrees before it rests.

**LeRobot does not tell you that the board holds the arm.** Positions come back, goals are swallowed, there is no error. The light on
the board is on while the computer leads. Why it is not say registers 16 to 20 of number 200, and two programs, once LeRobot has let
go of the port; the button works at any time:

```bash
python computer/why.py /dev/ttyACM0
python computer/go_on.py /dev/ttyACM0
```

**The gripper may press on something**, the others may not: a joint that pushes against something for 0.7 s stops the arm. The
gripper presses with what it has for a second of more than 1.5 A, then with 40 % of its torque, and with 20 % when it gets warm; when it has reached its
goal it is as strong as before. It is servo 6; another number, or 0 for none, goes into register 34 of the board.

**Goals pass as they are.** A jump of the goal is a jump of the arm, at up to 288 degrees/s, and so is the first goal of a program
after the board has started. The 31 degrees/s are only for the way back after a stop.

Nobody has built it yet. What the simulation leaves out stands in `docs/LIMITS.md` of Nihilo.

```bash
nihilo check
nihilo sim
```

## The simulated arm and LeRobot

[LeRobot](https://github.com/huggingface/lerobot) talks to the simulated board as to a real one and needs no change:
`pip install 'lerobot[feetech]'`, Python 3.12 or later. `nihilo sim .. --live` keeps pace with the clock as well as the
computer can and says which serial port the board has, such as `/dev/pts/3`; Ctrl-C ends it.

**Calibrate.** Somebody has to lead the arm by hand. In this scenario a simulated hand does: for 40 seconds it holds every
joint in the middle of its travel, then it leads all of them from end to end, to and fro.

```bash
nihilo sim calibrate --live
```

In another terminal, with the port from above:

```bash
lerobot-calibrate --robot.type=so101_follower --robot.port=/dev/pts/3 --robot.id=simulated
```

Press Enter at its first question while the hand still holds the arm. MIN and MAX stand still until it leads the arm. Press Enter
again when they have moved and then no longer change, about 60 seconds after the simulation has begun. A computer that the simulation is too much for says how much slower
the arm lives than the clock; it then takes that much longer. Below a fifth of the clock's
pace LeRobot gives up while it connects (`Operation timed out`): try again when the computer has less to do.

**Move.** The servos of a new simulation have forgotten the calibration, so LeRobot asks whether to use its file: Enter.

```bash
nihilo sim lerobot --live
```

```bash
python computer/wave.py /dev/pts/3
```

The arm lies folded, waves, and lies down again. `wave.py` is a program for the real arm as well: it needs only another
port and the `id` of that arm's calibration.

The arm stops short of its goals: folded as here the elbow by 3 to 4 degrees, the other joints by about one. The servo has no
integral part, so the weight of the links needs an error to be held, and LeRobot halves its P from 32 to 16. The bodies of MuJoCo
on BAM's model of the servo stay 3.1 degrees short at the elbow with 16, and 1.6 degrees with 32.
