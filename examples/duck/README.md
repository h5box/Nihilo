# A duck that walks

Fourteen bus servos STS3215 (12 V, 3 Nm), five in each leg, four in neck and head, a main board, and shells of its own: 2.57 kg that walk in the simulator. Nobody has built this one.

    nihilo -C examples/duck check     # does every joint turn through its range without two parts meeting
    nihilo -C examples/duck solids    # STEP and STL of the parts, mass and inertia

At 0 the duck stands with bent knees, and all links have the axes of the trunk: x to the front, y to the left, z up, 0 where the hips roll.

**From Open Duck Mini v2** (Apache-2.0, [NOTICE](../../NOTICE)): the printed parts in `frame/` but two, where the joints are, and their axes. People have built the
robot with them. `trunk_top_short` is shortened by us. [plan/duck/frame](../../plan/duck/frame/README.md) tells where each file comes from, which screws belong in it, and in which
order it goes together; the files here are the same, for a device takes only files of its own directory.

**Ours:** the keel that holds the battery and the gate that holds board and loudspeaker, the shells, and the solid of the servo in
[registry/link/sts3215](../../registry/link/sts3215/package.nhl), from Waveshare's drawing.

**Its shells**, with feet and soles, are in `skins/`: 49 pieces to print, drawn for this duck, 0.8 kg. [plan/duck/skin](../../plan/duck/skin/README.md) shows them and says how they
go on. What stands on the floor is the tread on which the walk was tried, and 3 mm higher the web between the toes.

## What `check` says

- The shells cover all that lies behind them, at 0 and at the ends of every joint, and the button LEVEL has its opening.
- Each joint alone turns through its range, and nothing meets. The shells end the ranges, long before the brackets of the public robot would: from how the duck stands a leg swings by
  34° ahead and back, turns by 15° out and 12° in and leans by 13° out and 22° in, a knee bends by 14° and stretches by 35°, a foot turns by 33° and 35°. The neck leans 19° ahead and
  17° back, the head nods 24° down and 21° up, turns by 110° to either side and tilts by 14°. The program of the walk stops half a degree before that.
- Two joints at their ends can, thirteen pairs in all: the head and the neck when the head nods all the way down and tilts, a thigh and the trunk when a leg turns in and leans, by up to
  6 mm. The computer that leads has to keep out of these poses.
- Each part gets to its place. Five servos are `tilted`: they turn or swing in, as hands do it, and only their place is looked at: a search for a straight way with one turn
  at its end came to 0.2 to 1 mm too little room. What is `pressed 0.15mm` fits that tightly
  round a servo by the drawings; the sheets of the legs give way by more.
- It weighs 2.57 kg, with 54 g of bearings, 150 g of battery, 90 g of board and 40 g of loudspeaker, all four estimates; without screws and cables.
- 65 kinds of printed parts need supports; `solids` says of each how much and where.

## It walks

    python plan/duck/walk/walk.py --real --look c --way way.csv
    nihilo -C examples/duck motion --play way.csv

The first is a trained network on our body and our servos in MuJoCo, [plan/duck/walk](../../plan/duck/walk/README.md). The second plays it with all that the links wear and says what hits
what on the way: nothing does, in eight seconds and 0.58 m, nor in the walk on its own board below. What meets the ground it does not say.

`computer/walk.py` needs no MuJoCo: servos, wires, main board, its firmware, bodies and floor are Nihilo's. Somebody holds the duck, presses its button and keeps still until the board has measured its sensor, three seconds; the program sits at the serial
port of the Raspberry Pi, the sensor on the board feels what the trunk does, and the program knows how the duck stands only from what the board tells.

    python examples/duck/computer/walk.py                      # ahead for eight seconds
    python examples/duck/computer/walk.py --ahead 0 --turn 1   # to the left on the spot

In its shells, 2.57 kg: ahead for 8 s it went 0.70 m, turned by 9 degrees, leaned by 9.8 degrees at most and did not fall; no answer of its servos was missing, and it was told of how it
stands wrong by 2.3 degrees at most. The turns and the whole minute have not been tried with them yet.

Before it had them, a copy of this machine without shells, whose links had the masses of the look `a` in `plan/duck/walk/links.json`, 2.26 kg in all:

| | went | turned | leaned at most | told of how it stands, wrong by at most | battery at least |
|---|---|---|---|---|---|
| ahead, 8 s | 0.83 m | -2 deg | 13 deg | 2.1 deg | 12.1 V |
| ahead, 60 s | 6.2 m, 1.7 m to the right | -52 deg | 13 deg | 3.2 deg | 12.0 V |
| ahead, 8 s, `--worst` | 0.66 m | 12 deg | 12 deg | 3.2 deg | 12.1 V |
| left on the spot, 8 s | 0.11 m | 366 deg | 8 deg | 2.1 deg | 12.0 V |
| right on the spot, 8 s | 0.12 m | -296 deg | 7 deg | 2.3 deg | 12.0 V |

It never fell, and no answer of a servo was missing. **Without any shells, 1.85 kg, it falls:** asked to go ahead it comes 0.2 m far and lies on the floor
within eight seconds. The network has learned with the weight of a skin. What the program hears of how it stands is wrong mostly because it hears it late: in four seconds of walking 2.1 degrees
at most, and 1.0 against how it stood 10 ms before.

## The main board: `board/`

    nihilo -C examples/duck/board check

Supply, charger, three breakers and the wires of the fourteen servos, a sensor that knows which way is up, a button that lets all joints go, and a loudspeaker, with a Raspberry Pi Zero 2 W on top: 100 x 65 x 15 mm,
41.40 USD at five. Somebody made it who had the words of its owner, [wish.txt](board/wish.txt), [letter.txt](board/letter.txt) and [letter2.txt](board/letter2.txt), and this program. Two others judged its
second version: **fit, with remarks** ([what they found](../../plan/reviews/blind/README.md)).

This is the third version, the same board with another program, and no judge has seen it. On it, in the simulator, the duck walks as said above and knows only what the board tells. It measures its own sensor, which may be wrong by up to 10 degrees a second about each axis; it tells with beeps how full
the battery is; it lets go of a leg that is stuck before the transistor behind its breaker gets too hot; and a finished board is tried on a table with nothing but battery and button
([how](board/HANDOVER.en.md)).

Three walks that its maker had not tried, with the program of the computer on top and the weights of look a. The sensor is wrong by the usual 12 mg along each axis, and about
them by up to three times what its maker calls usual, one degree a second:

| the sense of turning is wrong by | asked for | way | leans at most | "up" is wrong by, in the middle and at most | answers of the servos missed |
|---|---|---|---|---|---|
| 2, -3 and 1 degrees a second, LEVEL pressed | 0.1 m/s for a minute | 6.56 m, turned by 26° | 14.3° | 0.6° and 2.1° | 0 of 42 000 |
| 2, 2 and 2, LEVEL never pressed, battery nearly empty: 10.4 V, under load 9.8 V | 0.1 m/s for 7 s | 0.56 m, turned by 2° | 7.7° | 0.9° and 1.8° | 0 of 5600 |
| 2, -3 and 1, LEVEL never pressed | 0.5 rad/s to the left for 7 s | on the spot, turned by 193° | 7.1° | 1.3° and 2.1° | 0 of 5600 |

**It cannot be ordered yet.** One long run of `nihilo fab` makes the files for the factory and attacks the board with this program; it has not ended. Board and program have to come from the same run, for
`nihilo.lock` says which pin of the controller does what. Nobody has built one.

## What is missing

- `skin`, the word that has `check` look for what sticks out of the shells: it judges them link by link as yet, and takes for bare what the shell of the neighbour covers.
- Screws. The holes are in the files, and Nihilo knows no holes in a form from a file, so `glued` stands where frame.json has 172 screws.
- The joints' 4.9 rad/s are the fastest that the servo's package lets its inner goal move, 3 Nm its stall torque.
