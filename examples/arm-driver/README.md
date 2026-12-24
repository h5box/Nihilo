# A board for the robot arm SO-101

USB-C to the computer, 12 V from a power supply, six bus servos STS3215, an emergency stop that needs no
firmware. The scenarios in `hw/main.nhl` run the firmware with the servos and the weight of the arm: goals,
the stop, blocked joints, cut and shorted wires, a supply that is reversed, too low or too high.

**Before anybody orders or connects anything**

- **Servos for 12 V only**, STS3215-C018. The parts list of the SO-101 names the C001 for 7.4 V: it has the same plug and the same
  numbers, and 12 V are too much for it. The board asks every servo what it bears and opens the switch 0.3 s after the
  start if that is less. Do not try.
- **The emergency stop lets the arm fall.** It takes the supply away, and nothing brakes. So do a short circuit, a supply
  above 14 V and a reset of the board. Keep hands from below it.
- It has one channel and belongs to no safety category. If the switching transistor dies with a short, or the two wires of
  the stop's cable touch, it stops nothing. The board notices the first and says so (reason 16), not the second. Press it before each use.
- The supply needs a limit of its own, 9 V to 12.6 V, 5 A or more. The fuse on the board, 15 A,
  is soldered in: once it has melted the board is broken anyway. It breaks 300 A at 24 V; a battery that gives more needs one in its wire.
- One socket bears 3 A for good. If all six servos hang behind each other on one, the board holds the arm when they take
  more for some seconds. Spread them over more sockets and write their number into register 33 of the board, number 200.
- **The first firmware** goes in through USB. If the computer finds no serial port, hold the pad `tboot` to ground, for instance
  to the shell of the USB socket, while you plug the cable in.
- It speaks to servos at 1 Mbit/s only and refuses to set another rate.

When the computer lost the board and does not find it again, though the cable is in, the button makes it look anew.

After a stop the arm holds or has no supply until somebody presses the button or a program writes 1 into register 32. Then it
goes slowly, 31 degrees/s, to where the program is by now. After ten minutes of holding it sinks. `fw/guard.h` lists all reasons.

Nobody has built it yet. What the simulation leaves out stands in `docs/STATUS.md` of Nihilo.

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

Press Enter at its first question while the hand still holds the arm. Press it again when the columns MIN and MAX no longer
change, about 60 seconds after the simulation has begun. A computer that the simulation is too much for says how much slower
the arm lives than the clock; it then takes that much longer.

**Move.** The servos of a new simulation have forgotten the calibration, so LeRobot asks whether to use its file: Enter.

```bash
nihilo sim lerobot --live
```

```bash
python computer/wave.py /dev/pts/3
```

The arm lies folded, waves, and lies down again. `wave.py` is a program for the real arm as well: it needs only another
port and the `id` of that arm's calibration.
