# A duck that walks

Fourteen bus servos STS3215 (12 V, 3 Nm) that will walk: five in each leg, four in neck and head. Nobody has built this one.

    nihilo -C examples/duck check     # does every joint turn through its range without two parts meeting
    nihilo -C examples/duck solids    # STEP and STL of the parts, mass and inertia

At 0 the duck stands with bent knees, and all links have the axes of the trunk: x to the front, y to the left, z up, 0 where the hips roll.

**From Open Duck Mini v2** (Apache-2.0, [NOTICE](../../NOTICE)): the printed parts in `frame/` but two, where the joints are, and their axes. People have built the
robot with them. `trunk_top_short` is shortened by us. [plan/duck/frame](../../plan/duck/frame/README.md) tells where each file comes from, which screws belong in it, and in which
order it goes together; the files here are the same, for a device takes only files of its own directory.

**Ours:** the keel that holds the battery and the gate that holds board and loudspeaker, the feet, and the solid of the servo in
[registry/link/sts3215](../../registry/link/sts3215/package.nhl), from Waveshare's drawing. The feet are plain: what stands on the floor is the tread on which the walk was tried.

## What `check` says

- Each joint alone turns through its range, and nothing meets. The ranges are those of the public robot but where its own brackets meet before: neck 64°, a leg 49° ahead, the head
  110° to either side, a foot 126° down. A knee may bend 24° more than when the duck stands.
- Two joints at their ends can: the head and the battery when neck and head both lean back, a hip that turns and rolls all the way, the feet when both hips roll inwards. The
  firmware or the computer that leads has to keep out of these poses.
- Each part gets to its place. Five servos are `tilted`: they turn or swing in, as hands do it, and only their place is looked at: a search for a straight way with one turn
  at its end came to 0.2 to 1 mm too little room. What is `pressed 0.15mm` fits that tightly
  round a servo by the drawings; the sheets of the legs give way by more.
- It weighs 1.85 kg, with 54 g of bearings, 150 g of battery, 90 g of board and 40 g of loudspeaker, all four estimates; without screws, cables and skin.

## It walks

    python plan/duck/walk/walk.py --real --look a --way way.csv
    nihilo -C examples/duck motion --play way.csv

The first is a trained network on our body and our servos in MuJoCo, [plan/duck/walk](../../plan/duck/walk/README.md). The second plays it with all that the links wear and says what hits
what on the way: nothing does, in eight seconds and 0.67 m. What meets the ground it does not say.

`computer/walk.py` needs no MuJoCo: servos, wires, main board, its firmware, bodies and floor are Nihilo's. Somebody holds the duck and presses its button; the program sits at the serial
port of the Raspberry Pi, the sensor on the board feels what the trunk does, and the program knows how the duck stands only from what the board tells.

    python examples/duck/computer/walk.py                      # ahead for eight seconds
    python examples/duck/computer/walk.py --ahead 0 --turn 1   # to the left on the spot

With the masses that a skin brings, 2.26 kg in all: a copy of this machine whose links have the masses of the look `a` in `plan/duck/walk/links.json`. The skins of this one are not here
yet, so these are figures of a machine that comes near to it:

| | went | turned | leaned at most | told of how it stands, wrong by at most | battery at least |
|---|---|---|---|---|---|
| ahead, 8 s | 0.71 m | 6 deg | 13 deg | 3.1 deg | 12.0 V |
| ahead, 60 s | 6.2 m, 1.1 m to the right | -58 deg | 16 deg | 4.2 deg | 12.0 V |
| ahead, 8 s, `--worst` | 0.68 m | 11 deg | 13 deg | 3.0 deg | 12.1 V |
| left on the spot, 8 s | 0.13 m | 357 deg | 8 deg | 2.3 deg | 11.9 V |
| right on the spot, 8 s | 0.14 m | -284 deg | 12 deg | 3.6 deg | 12.0 V |

It never fell, and no answer of a servo was missing. **The machine as it stands here weighs 1.85 kg and treads on the spot:** 5 mm in three seconds. The network has learned with the weight of the
skins. What it hears of how it stands is wrong mostly because it hears it late: 10 ms earlier it would be right within 0.9 degrees.

## The main board: `board/`

    nihilo -C examples/duck/board check

Supply, charger, three breakers and the wires of the fourteen servos, a sensor that knows which way is up, a button that lets all joints go, and a loudspeaker, with a Raspberry Pi Zero 2 W on top: 100 x 65 x 15 mm,
41.40 USD at five. Somebody made it who had the words of its owner, [wish.txt](board/wish.txt), [letter.txt](board/letter.txt) and [letter2.txt](board/letter2.txt), and this program. Two others judged its
second version: **fit, with remarks** ([what they found](../../plan/reviews/blind/README.md)). On that one, in the simulator, the duck walks 6.75 m in a minute and knows only what the board tells.

This is the third version, the same board with another program, and no judge has seen it. It measures its own sensor, which may be wrong by up to 10 degrees a second about each axis; it tells with beeps how full
the battery is; it lets go of a leg that is stuck before the transistor behind its breaker gets too hot; and a finished board is tried on a table with nothing but battery and button
([how](board/HANDOVER.en.md)).

**It cannot be ordered yet.** One long run of `nihilo fab` makes the files for the factory and attacks the board with this program; it has not ended. Board and program have to come from the same run, for
`nihilo.lock` says which pin of the controller does what. Nobody has built one.

## What is missing

- The skin, and with it better feet.
- Screws. The holes are in the files, and Nihilo knows no holes in a form from a file, so `glued` stands where frame.json has 172 screws.
- The joints' 4.9 rad/s are the fastest that the servo's package lets its inner goal move, 3 Nm its stall torque.
