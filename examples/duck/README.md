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

**Its shells** are in `skins/`, 49 pieces to print, drawn for this duck; [plan/duck/skin](../../plan/duck/skin/README.md) shows them and says how they go on. `hw/main.nhl` does not wear them
yet: what follows is about the bare duck. With them it weighs 2.57 kg, `check` has no error, and three walks played in them touched nothing.

## What `check` says

- Each joint alone turns through its range, and nothing meets. The ranges are those of the public robot but where its own brackets meet before: neck 64°, a leg 49° ahead, the head
  110° to either side, a foot 126° down. A knee may bend 24° more than when the duck stands.
- Two joints at their ends can: the head and the battery when neck and head both lean back, a hip that turns and rolls all the way, the feet when both hips roll inwards. The
  firmware or the computer that leads has to keep out of these poses.
- Each part gets to its place. Seven are `tilted`: they turn or swing in, as hands do it, and only their place is looked at. What is `pressed 0.15mm` fits that tightly
  round a servo by the drawings; the sheets of the legs give way by more.
- It weighs 1.85 kg, with 54 g of bearings, 150 g of battery, 90 g of board and 40 g of loudspeaker, all four estimates; without screws, cables and skin.

## It walks

    python plan/duck/walk/walk.py --real --look a --way way.csv
    nihilo -C examples/duck motion --play way.csv

The first is a trained network on our body and our servos in MuJoCo, [plan/duck/walk](../../plan/duck/walk/README.md). The second plays it with all that the links wear and says what hits
what on the way: nothing does, in eight seconds and 0.67 m. What meets the ground it does not say.

`computer/walk.py` needs no MuJoCo: servos, bus, bodies and floor are Nihilo's, and the program of the duck sits at the other end of the serial cable. It wants a drive on each joint, so
it waits for the main board here. It was tried with a plain cable, a battery of 11.1 V and the weights of look a (2.26 kg):

| | Nihilo alone | MuJoCo, `walk.py --real --look a` |
|---|---|---|
| eight seconds at 0.1 m/s | 0.77 m, leans 8° at most, turned by 8° | 0.67 m, 6°, 9° |
| a minute | 6.65 m, leans 11° at most | 6.1 m, 11° |
| eight seconds on the spot, 1 rad/s to the left, with the program as it was on 25 December | 198° | 143° |
| the same to the right | 393° | 287° |

Since 26 December the program turns to the left as fast as to the right (374° in MuJoCo). That has not been played on Nihilo's bodies yet.

The feet are balls at the corners of tread and web here and hulls there, and the walk begins a second after the duck stands in the one and at once in the other. Feet do not meet each
other here.

## The main board: `board/`

    nihilo -C examples/duck/board check

Supply, charger, three breakers and the wires of the fourteen servos, a sensor that knows which way is up, a button that lets all joints go, and a loudspeaker, with a Raspberry Pi Zero 2 W on top: 100 x 65 x 15 mm,
41.40 USD at five. Somebody made it who had the words of its owner, [wish.txt](board/wish.txt), [letter.txt](board/letter.txt) and [letter2.txt](board/letter2.txt), and this program. Two others judged its
second version: **fit, with remarks** ([what they found](../../plan/reviews/blind/README.md)). On that one, in the simulator, the duck walks 6.75 m in a minute and knows only what the board tells.

This is the third version, the same board with another program, and no judge has seen it. It measures its own sensor, which may be wrong by up to 10 degrees a second about each axis; it tells with beeps how full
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

- The main board in this machine: it is there, see above, but not built in here. No joint has a drive yet.
- The skin, and with it better feet.
- Screws. The holes are in the files, and Nihilo knows no holes in a form from a file, so `glued` stands where frame.json has 172 screws.
- The joints' 4.9 rad/s are the fastest that the servo's package lets its inner goal move, 3 Nm its stall torque.
