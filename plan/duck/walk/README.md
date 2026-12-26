# The duck walks

`walk.py` puts our duck, with the weights of its frame, servos, board, battery and one of three skins, into MuJoCo and lets a trained network move its fourteen joints.
It needs numpy and mujoco, and no Nihilo.

    python walk.py                                          # the three looks one after the other
    python walk.py --look a --seconds 11 --ahead 0 --turn 1 --servo
    python walk.py --look a --way way.csv && nihilo -C examples/duck motion --play way.csv

**The network** is `BEST_WALK_ONNX.onnx` of [Open Duck Mini v2](https://github.com/apirrone/Open_Duck_Mini) (Apache-2.0, [NOTICE](../../../NOTICE)), unchanged. People walk
their ducks with it. `walk.py` reads the file with numpy alone: subtract a mean, multiply by a scale, three layers of 512, 256 and 128 with x / (1 + e^-x), and the tanh
of the first 14 of 28 outputs. On the small computer of the duck that is 220 000 multiplications, fifty times a second.

## What it wants to know, every 20 ms

| | numbers |
|---|---|
| rates of turn of the trunk, x ahead, y left, z up | 3, rad/s |
| the way up in the same axes, times 9.81 | 3, m/s² (trained with an accelerometer; both do) |
| what is asked for: speed ahead, speed to the left, rate of turn, and four for neck and head | 7, m/s, rad/s, rad |
| angles of the joints, less the pose round which it was trained | 14, rad |
| their speeds times 0.05 | 14, rad/s |
| its last three answers, the newest first | 42 |
| the goals sent last | 14, rad |
| which foot stands, left and right | 2, 0 or 1; always 0 does as well |
| cosine and sine of the phase, one turn in 27 ticks | 2 |

Joints in this order: left hip yaw, roll, pitch, knee, ankle; neck pitch, head pitch, yaw, roll; right hip yaw, roll, pitch, knee, ankle. The goal of a joint is its angle
in the pose (`HOME` in `walk.py`) and 0.25 rad times the answer, and moves by 5.24 rad/s at most. Angles count as in the public robot; `stands_deg` in `links.json`
is what they are where `examples/duck` says 0.

The project says this nowhere in the repository that holds the network; the program that does stands in another one that we have not read. The table is from memory, and
what speaks for it is that the mean and the spread which the network holds for each of the 101 numbers fit it, and that the duck walks.

## What came of it

MuJoCo 4.2, eight seconds with the first one standing, 0.1 m/s asked for, unless the row says otherwise. Servos of 17.1 Nm/rad and 3.23 Nm that obey at once.

| | |
|---|---|
| the three looks | 0.40 to 0.43 m, lean 7.2° to 7.4° at most |
| a minute | stands, 7.4°; it drifts to the right by 107° in all: nobody tells it where ahead is |
| asked for 0.15 and 0.2 m/s | 0.11 and 0.13 m/s |
| asked to turn by 1 rad/s to the left, to the right | 26°/s, 24°/s on the spot |
| asked to go backwards or aside | stays where it is |
| 36 cases for each look: weight times 0.9 to 1.15, floor 0.4 to 1.2, 0 to 0.15 m/s; each with and without knowing which foot stands | nobody falls in 216 runs |
| pushed while it walks, by 0.7 Ns to any side, nine moments of a step | never falls; by 0.9 Ns ahead twice of nine |
| what it measures comes 60 ms late | stands, leans 17° |
| the way up is wrong by 6° | stands |
| servos give 2 Nm at most | walks half as far; at 1.5 Nm it hardly leaves its place |
| knee | 2.0 to 2.2 Nm in the mean square; hip pitch and ankle 1.1 Nm |

With the motor and the friction of `servo/sts3215` that is 0.70 to 0.75 A in the winding of a knee and 2.0 to 2.3 W of heat; its datasheet allows 0.9 A for good. A leg takes 0.6
to 0.8 A from 11.1 V and 2.4 A at most, all fourteen 1.4 to 1.7 A and 3.8 A at most. Standing takes 0.4 A.

## What the sole has to be like

The feet as they were drawn first end 14 mm behind the ankle, and with them all three looks fall over backwards within six seconds. The foot of the public robot reaches from 64 mm behind
the middle of the hips to 35 mm ahead of it. So:

- **What stands on the floor is a tread of x -64 to 35 mm, y 74.5 to 104.5 mm**, corners cut by 8 mm, in the axes of the trunk of the standing duck.
- **The webbed foot round it is 2 to 4 mm higher.**

Treads from -50..40 to -70..30 mm and 20 to 50 mm wide walked as well, and the network walks the public robot as it does ours.

**No switches are needed in the soles.** That saves a wire through three joints of each leg.

## What is not known

- The servos of the real duck have a controller of their own, get their goals over a bus and answer late. `examples/duck` with its board says what becomes of that.
- One knee goes 0.4° beyond the 90° that the public robot allows it. The brackets in [frame](../frame) meet at 107°, says `nihilo check`: a knee may be given 25° from where the
  duck stands, and not 12°.
- Three metres on a flat, hard floor are not a room with a carpet.
- The weights: the skins are shells of 2 mm of forms that are not chosen yet, the board is a guess of 90 g.
