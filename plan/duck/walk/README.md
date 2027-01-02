# The duck walks

`walk.py` puts our duck, with the weights of its frame, servos, board, battery and one of three skins, into MuJoCo and lets a trained network move its fourteen joints.
`program.py` is what the small computer of the duck does: it asks the servos, lets the network say what comes next, and sends the goals. They need numpy, `walk.py` mujoco as well, and
no Nihilo. `on_board.py` puts the same program and the same body on a main board that Nihilo simulates, with fourteen `servo/sts3215` in between: what counts in the end.

    python walk.py                                          # the three looks one after the other, on joints that obey at once
    python walk.py --real                                   # on the servos of registry/servo/sts3215, driven as program.py drives them
    python walk.py --real --look a --way way.csv && nihilo -C examples/duck motion --play way.csv
    python walk.py --real --look a --links other.json       # other pieces: a copy of links.json with their mass, centre and inertia
    python on_board.py run DEVICE --port pc                 # what the board has to have for it: python on_board.py --help

**The network** is `BEST_WALK_ONNX.onnx` of [Open Duck Mini v2](https://github.com/apirrone/Open_Duck_Mini) (Apache-2.0, [NOTICE](../../../NOTICE)), unchanged. People walk
their ducks with it. `program.py` reads the file with numpy alone: subtract a mean, multiply by a scale, three layers of 512, 256 and 128 with x / (1 + e^-x), and the tanh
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
in the pose (`HOME` in `program.py`) and 0.25 rad times the answer, and moves by 5.24 rad/s at most. Angles count as in the public robot; `stands_deg` in `links.json`
is what they are where `examples/duck` says 0.

The project says this nowhere in the repository that holds the network; the program that does stands in another one that we have not read. The table is from memory, and
what speaks for it is that the mean and the spread which the network holds for each of the 101 numbers fit it, and that the duck walks.

## On joints that obey at once

MuJoCo 4.2, eight seconds with the first one standing, 0.1 m/s asked for, unless the row says otherwise. Joints of 17.1 Nm/rad and 3.23 Nm, as in the training.

| | |
|---|---|
| the three looks | 0.40 to 0.43 m, lean 7.2° to 7.4° at most |
| a minute | stands, 7.4°; it drifts to the right by 107° in all: nobody tells it where ahead is |
| asked for 0.15 and 0.2 m/s | 0.11 and 0.13 m/s |
| asked to turn by 1 rad/s to the left, to the right | 24 to 27°/s, 23 to 26°/s on the spot |
| asked to go backwards or aside | stays where it is |
| 36 cases for each look: weight times 0.9 to 1.15, floor 0.4 to 1.2, 0 to 0.15 m/s; each with and without knowing which foot stands | nobody falls in 216 runs |
| pushed while it walks, by 0.7 Ns to any side, nine moments of a step | never falls; by 0.9 Ns ahead twice of nine |
| what it measures comes 60 ms late | stands, leans 17° |
| the way up is wrong by 6° | stands |
| joints give 2 Nm at most | walks half as far; at 1.5 Nm it hardly leaves its place |
| knee | 2.0 to 2.2 Nm in the mean square; hip pitch and ankle 1.1 Nm |

## On the servos themselves

`--real` takes the motor, the friction and the inner goal of `servo/sts3215`, which BAM has identified on real servos, with goals every 20 ms made of what was measured 10 ms before.

**Sent as they are, the goals make the duck tread on the spot.** The network has learned on joints like the servo for 7.4 V, which brakes with 0.6 Nm for each rad/s that it turns. The motor of the
one for 12 V brakes with 1.27 Nm, and it has three times the friction:

| goals as they are, 11.1 V, three looks | in 8 s |
|---|---|
| P = 10 (register 21) | 0.02 m |
| P = 15, the 17.1 Nm/rad of the training | 0.04 to 0.05 m |
| P = 20 | 0.06 to 0.07 m |
| P = 32, as from the factory | 0.01 m |
| the servo for 7.4 V at 7.4 V, P = 32 (`--small`) | 0.35 to 0.46 m, 1.2 A in the mean square in a knee |

**So the program makes up for it.** `Joints` in `program.py` asks each servo for the place where it gives the torque that a joint of the training would have given: it adds what the motor brakes too
much, and the friction. It also remembers how far the duck has turned away, and turns back. A servo that has been silent and answers again is told once more to move without a ramp:
without supply it forgets that, and a leg that comes back with the ramp of the factory drags behind.

**For two of four turns it looks into a mirror.** On these servos the network turns well to the right on the spot, and well to the left while it walks. Asked for 0.5 rad/s to the left on
the spot the duck of look c turned by 40° in eight seconds, to the right by 193°; asked for 0.3 rad/s to the right while it walks, it went 24° to the left. A duck is the same on both
sides. So for these two the program shows the network everything with left and right changed over, asks for the other turn, and changes its answer back.

| with `Joints`, 11.1 V, unless the row says otherwise | |
|---|---|
| the three looks | 0.61 to 0.67 m, lean 5.8° to 9.2° at most, turned by 9° at most |
| a minute | stands, 11°; 6.1 m, 1.8 m to the right of a straight line, turned by 21° in the end |
| asked for 0.15 and 0.2 m/s | 0.11 m/s, 0.08 to 0.10 m/s with 22° of lean: more than 0.15 is no use |
| asked to turn on the spot by 1 rad/s to the left, to the right | 34 to 53°/s, 41 to 43°/s |
| by 0.5 rad/s | 28 to 29°/s, 28 to 30°/s |
| asked to turn by 0.3 rad/s while it walks | 24 to 28°/s, 23 to 25°/s |
| five wishes in a row: ahead, left on the spot, ahead and left, ahead and right, right on the spot; 21 cases of looks, weights and floors | nobody falls, leans 12.3° at most |
| pushed by 0.7 Ns to any side while it turns to the left on the spot, two moments of a step, three looks | never falls, leans 11.9° at most |
| on its main board as Nihilo simulates it, 7 s each: 0.5 rad/s to the left on the spot | 201°, leans 8.1° at most, none of 5600 answers missing; to the right it was 208° |
| the same: 0.3 rad/s to the left, and to the right, while it is asked for 0.1 m/s | 201° and 153°, leans 10.7° at most, none of 11 200 answers missing |
| asked to go backwards, aside, or for 0.05 m/s | stays where it is |
| 36 cases for each look: weight times 0.9 to 1.15, floor 0.4 to 1.2, 0 to 0.15 m/s | nobody falls in 108 runs, leans 16° at most |
| pushed while it walks, by 0.7 Ns to any side, nine moments of a step | never falls; by 0.9 Ns to the left or right never, ahead once of nine, back three times |
| 9.6 V, 10.5 V, 12.6 V, while the program reckons with 11.1 V | 0.49 to 0.71 m |
| look a, 0.14 to 0.17 m/s asked for, 13 walks of 7 s each, at 11.1 V; at 12.3 V while the program reckons with 11.1 V; at 12.3 V when it knows | leans at most, in the mean, 11.8°; 15.1°, and one of them 21°; 11.9° |
| the same at 12.3 V on a harder floor, which gives way for 4 ms and not for 20 | reckons with 11.1 V: 3 of 13 fall; when it knows: none, 13.3° |
| friction times 0.6, times 1.4 | 0.64 to 0.69 m, 0.59 to 0.62 m |
| what is measured comes 20 ms later still | 0.51 to 0.54 m |
| 40 ms later still | one of three looks falls: the bus has to be quick |

## In its shells

The tables above were measured while the looks were no more than pictures: their skins weighed what 2 mm of plastic weigh. Look c has [real shells](../skin) now, and in `links.json` it weighs what
`nihilo check` of them, the frame and what is bought says: 2.57 kg instead of 2.27 kg. A shell also stops a leg sooner than the frame does. So `Joints` asks no joint for a place beyond `TURNS` in
`program.py`, half a degree before the way that the shells leave. In ordinary walking no joint gets there; it is for the moment when the duck is pushed or a servo comes back.

| look c, 11.1 V, 0.1 m/s asked for, eight seconds with the first one standing, unless the row says otherwise | |
|---|---|
| ahead | 0.58 m, leans 8.1° at most, turned by 19° |
| asked for 0.15 m/s | 0.83 m, 11.8°; on the floor of Nihilo it is at its edge there, [see](../../../examples/duck/README.md#no-faster-than-01-ms) |
| a minute | stands, 8.4°; 5.9 m, 1.4 m to the right of a straight line, turned by 19° in the end |
| 0.6 rad/s on the spot, to the left, to the right | 213° and 218°, leans 7.4° |
| 1 rad/s on the spot, to the left, to the right | 181° and 302°, leans 8.3° |
| 0.3 rad/s while it walks, to the left, to the right | 134° and 115°, leans 8.9° |
| weight times 0.9 and 1.15, floor 0.4 and 1.2, straight on and turning, 8 runs | nobody falls, leans 8.1° at most; the light one on the slippery floor treads on the spot, 0.05 m |
| pushed while it walks, by 0.7 Ns to any side, three moments of a step | never falls, leans 12.4° at most |
| 9.6 V, 10.5 V, 12.6 V | 0.44 m, 0.55 m, 0.61 m |
| friction times 0.6, times 1.4 | 0.67 m, 0.58 m |
| winding of the worst knee, eight seconds, a minute | 0.79 A and 0.85 A in the mean square; the datasheet allows 0.9 A for good |
| a minute with 1.055 and 1.08 times the weight: 243 screws and 41 inserts make it 2.71 kg, the cables some 70 g more, a guess | stands, leans 7.9° and 7.4° at most, 6.0 m; the worst knee 0.86 A and 0.88 A: close to the 0.9 A |

Played in the shells themselves (`nihilo motion --play`), three of these ways touched nothing.

## The currents

From 11.1 V, on the servos themselves, walking at 0.1 m/s for eight seconds, a look after the other:

| | in the mean | at most |
|---|---|---|
| a leg | 0.70 to 0.79 A | 2.45 A |
| neck and head | 0.28 to 0.30 A | 1.74 A |
| all fourteen, with 30 mA each for their electronics | 1.77 to 1.81 A | 4.64 A |
| turning on the spot | 2.5 to 2.6 A | 6.9 A |
| standing | 0.60 A | 2.95 A |

The winding of a knee carries 0.74 to 0.77 A in the mean square, 0.82 A in a minute of walking, and makes 2.3 to 2.8 W of heat. The datasheet allows 0.9 A for good: there is little to spare.

**The servos give current back as well**, whenever a joint is stopped or pushed. Behind an electronic breaker, which lets nothing through backwards, the supply of a leg or of the neck then
rises above the battery, by up to 0.5 V for up to 42 ms in twelve seconds of walking. Whoever watches these supplies must not take that for a short circuit: the firmware of a first board
did after 30 ms, took the supply of the neck away for 0.3 s, then that of a leg, and the duck fell.

## What the sole has to be like

The feet as they were drawn first end 14 mm behind the ankle, and with them all three looks fall over backwards within six seconds. The foot of the public robot reaches from 64 mm behind
the middle of the hips to 35 mm ahead of it. So:

- **What stands on the floor is a tread of x -64 to 35 mm, y 74.5 to 104.5 mm**, corners cut by 8 mm, in the axes of the trunk of the standing duck.
- **The webbed foot round it is 2 to 4 mm higher.**

Treads from -50..40 to -70..30 mm and 20 to 50 mm wide walked as well, and the network walks the public robot as it does ours.

**No switches are needed in the soles.** That saves a wire through three joints of each leg.

## What is not known

- How well `Joints` fits a real servo: friction differs from one to the next, changes with wear and warmth, and only its size was varied here, by 40 % for all of them together.
- What becomes of it on the finished main board. On a first one, simulated with its firmware, the duck walked 0.87 m in twelve seconds and leaned 16° at most; with eight joints of both legs
  and the neck held fast for four of sixteen seconds it stood, went on and came 1.02 m. None of 19 600 questions to its servos stayed without an answer. Those are two runs, with the
  firmware mended as said above. `examples/duck` with its board will say more.
- One knee goes 0.4° beyond the 90° that the public robot allows it. The brackets in [frame](../frame) meet at 107°, says `nihilo check`: a knee may be given 25° from where the
  duck stands, and not 12°.
- Three metres on a flat, hard floor are not a room with a carpet.
- The weights: those of the looks a and b are shells of 2 mm of forms that nobody made; of look c the main board with its computer is a guess of 90 g, the loudspeaker one of 40 g.
