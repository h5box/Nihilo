# A controller from MuJoCo on the whole arm

What becomes of a loop that was tuned on the ideal joints of a simulator when it meets the servos, the
board, the firmware, the bus and the supply? `crates/nihilo/tests/arm_controller.py` runs one and the same loop on
all of them. The arm is an SO-101 with six STS3215 at 12 V on the board of `examples/arm-driver`.

The loop runs at 50 Hz. It reads the six angles, works out where the fingers are, and sends the joints to where the
fingers come nearer to a goal: by `gain` times the way that is left, at most 20 mm at once. There are eight goals of 1.2 s each. A
goal counts as reached when the fingers come within 10 mm and stay there. Two styles, both common:

- **from the angles seen**: new order = angles just read + step
- **from the last order**: new order = last order + step

Four arms with the same bodies:

- **ideal**: MuJoCo with the actuators of its own model of this arm (MuJoCo Menagerie)
- **fitted**: MuJoCo with the joints that `nihilo fit` found in a record of the whole arm
- **servos**: MuJoCo with the law of the servo itself, on a supply that never gives way and a bus that takes no time
- **whole**: board, firmware, USB, bus, servos and supply in `nihilo step`; once more with 9.5 V instead of 12 V

Goals reached of 8, and how far the fingers were from the goal at the end, on the average:

| | gain | ideal | fitted | servos | whole | whole, 9.5 V |
|---|---|---|---|---|---|---|
| from the angles seen | 0.4 | 8, 0.7 mm | 0, 58 mm | 0, 70 mm | 0, 71 mm | 0, 94 mm |
| | 0.8 | 8, 0.4 mm | 0, 53 mm | 0, 67 mm | 0, 69 mm | 0, 91 mm |
| from the last order | 0.05 | 3, 9.7 mm | 7, 6.9 mm | 6, 7.2 mm | 5, 7.4 mm | 5, 8.5 mm |
| | 0.07 | 8, 2.9 mm | 8, 1.3 mm | 8, 1.7 mm | 8, 2.1 mm | 7, 4.1 mm |
| | 0.1 | 8, 0.6 mm | 8, 0.3 mm | 8, 3.6 mm | 7, 5.3 mm | 5, 10 mm |
| | 0.14 | 8, 0.3 mm | 8, 1.4 mm | 5, 18 mm | 4, 29 mm | 3, 45 mm |
| | 0.2 | 8, 0.4 mm | 8, 1.6 mm | 2, 63 mm | 2, 89 mm | 1, 74 mm |

What that says:

1. **The style decides, and the ideal joints hide it.** The servo is a spring of about 18 N m/rad, in front of a gear that
   loses half; the actuators of the ideal model are 55 times as stiff. Under its own weight the arm hangs below its order. A step
   from the angles seen forgets that each time, so the arm never arrives, whatever the gain. On ideal joints it works at once.
2. **A gain that is good on ideal joints makes this arm swing.** There 0.14 and 0.2 are the best. Here 0.07 is; at
   0.1 the fingers already shoot 39 mm past a goal, and small changes elsewhere, such as the timing of the firmware, decide whether it
   calms down.
3. **Nearly all of it is the servo.** Between "servos" and "whole" lie board, firmware, bus and supply: 0 to 2 mm at the end and at most one
   goal of eight, as long as the loop is stable.
4. **What the electronics do:** all six angles are there 4 ms after the question, 6 ms when the board has just asked the servos itself; no
   packet was lost or damaged in 11 s; the supply of the servos fell from 11.97 V to 11.92 V; the arm took
   0.41 A on the average and 1.4 A at most (gain 0.07). No limit of the board was reached.
5. **The voltage counts.** At 9.5 V the servos are a fifth softer: a loop that hangs below its goal hangs a third farther, one that reaches
   it ends 15 to 100 % farther off, and it swings sooner.
6. **`nihilo fit` finds the first of these, not the second.** Its joints in MuJoCo lack the loss of the gear and the servo's own
   limit of acceleration, for which MJCF has no words, so they stay stable where the arm does not.

A loop that shall work on this arm adds its steps to the last order, with a gain of at most 0.07 at 50 Hz, or is trained on
joints that are as soft as these. The servos are set up as LeRobot does it, with P = 16 and an acceleration of 254; from the
factory they are allowed a fifth of that.

What this leaves out: the links pass through each other and the table, nothing is held in the fingers, the wire harness
is ideal but for the wires that the source names, and nobody has measured a real arm for it. The servo is a model
from measurements of others, see `registry/servo/sts3215`. The unstable rows are chaotic: their numbers
say that it swings, not how far.

The whole arm took 20 to 25 s for 12 s of simulated time on one core of a shared server, about half of real time; each question to `nihilo
step` after a single millisecond costs a part of that. To see it again: `cargo test --release -p nihilo --test arm controller -- --nocapture`.
