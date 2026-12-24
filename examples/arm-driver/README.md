# A board for the robot arm SO-101

USB-C to the computer, 12 V from a power supply, six bus servos STS3215, an emergency stop that needs no
firmware. The scenarios in `hw/main.nhl` run the firmware with the servos and the weight of the arm: goals,
the stop, blocked joints, cut and shorted wires, a supply that is reversed, too low or too high.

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
change, about 60 seconds after the simulation has begun.

**Move.** The servos of a new simulation have forgotten the calibration, so LeRobot asks whether to use its file: Enter.

```bash
nihilo sim lerobot --live
```

```bash
python computer/wave.py /dev/pts/3
```

The arm lies folded, waves, and lies down again. `wave.py` is a program for the real arm as well: it needs only another
port and the `id` of that arm's calibration.
