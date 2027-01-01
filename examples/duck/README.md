# A duck that walks

Fourteen bus servos STS3215 (12 V, 3 Nm), five in each leg, four in neck and head, a main board, and shells of its own: 2.57 kg that walk in the simulator. Nobody has built this one.

    nihilo -C examples/duck check     # does every joint turn through its range without two parts meeting
    nihilo -C examples/duck solids    # STEP and STL of the parts, mass and inertia, and steps.html: how it goes together, a picture for each step
    nihilo -C examples/duck solids --words words.zh.csv    # the same, and the steps in Chinese as well, steps.zh.html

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

**Beside a page and others who look on,** as it will be with a real one: the duck runs in one terminal, the program that walks it in another.

    nihilo -C examples/duck dev --steps
    python examples/duck/computer/walk.py --wire

By steps the simulation waits for the network, and the walk is the same to the last digit as without the wire. Without `--steps` time goes by the clock and nobody waits. It walks then, too, but a
computer that simulates the whole duck goes at some 5 % of the clock, and the program says so (`pace`): the network had some twenty times as long to think as it will have. So this says that the wire
carries it, and not that a brain is fast enough. Its goals and answers go through the serial port of the board, the way they go in a real one; what the sensor on the board feels is reckoned by
`walk.py` from where the trunk is.

In its shells, 2.57 kg:

| | went | turned | leaned at most | told of how it stands, wrong by at most | battery at least |
|---|---|---|---|---|---|
| ahead, 8 s | 0.70 m | 9 deg | 10 deg | 2.3 deg | 12.0 V |
| ahead, 60 s | 5.6 m, 1.9 m to the right | -36 deg | 10 deg | 3.2 deg | 12.0 V |
| ahead, 8 s, `--worst` | 0.71 m | 1 deg | 9 deg | 3.2 deg | 12.0 V |
| left on the spot, 8 s | 0.01 m | 367 deg | 8 deg | 2.3 deg | 12.0 V |
| right on the spot, 8 s | 0.02 m | -363 deg | 6 deg | 2.1 deg | 12.0 V |

It never fell, no answer of a servo was missing, no joint came nearer than 0.9 degrees to the end of its range, and in none of the walks of 8 s two links meet. **Without any shells, 1.85 kg, it falls:** asked to go ahead it comes 0.2 m far and lies on the floor
within eight seconds. The network has learned with the weight of a skin. What the program hears of how it stands is wrong mostly because it hears it late: in four seconds of walking 2.1 degrees
at most, and 1.0 against how it stood 10 ms before.

### No faster than 0.1 m/s

Asked for 0.15 m/s it is at its edge: most walks go well, one in some twenty ends on the floor, and the last digits of a number decide which. Six seconds each, speeds from 0.14 to 0.17 m/s:

| | walks | fell | way of the others | leaned at most, in the mean |
|---|---|---|---|---|
| Nihilo of 1 January 2027, with the whole board | 24 | 1, asked for 0.15 | 0.53 m | 16° |
| Nihilo of 26 December 2026 | 21 | 1, asked for 0.159 | 0.52 m | 16° |
| MuJoCo, `plan/duck/walk/walk.py --real --look c`, 0.14 to 0.16 m/s, eight seconds | 21 | none | 0.82 m | 11° |

So no change of that week made it fall. With `--truth`, a perfect sensor, it fell at 0.15 as well. One fall in twenty is a guess from two: it may be one in a hundred or one in five.

**Why it leaned 16° here and 11° there: the battery.** MuJoCo had 11.1 V, and here a full battery gives 12.1 to 12.6. A servo turns the way left to its goal into a share of its supply, so the same goals pulled a tenth
harder than the network wants. With 12.3 V the duck of MuJoCo leans 15.1° as well, and on a harder floor 3 of 13 walks end on it. The board tells the computer how many volts there are, and
since 1 January 2027 [the program](../../plan/duck/walk/program.py) reckons with them. Seven walks of six seconds each, asked for 0.14 to 0.17 m/s, in Nihilo:

| | fell | way, in the mean | leaned at most, in the mean | the worst |
|---|---|---|---|---|
| it reckons with 11.1 V | none | 0.52 m | 16.2° | 18.9° |
| it reckons with its battery | none | 0.57 m | 13.0° | 15.0° |

What is left of the difference, some 2°, has not been looked for: here it has a sensor that is wrong at times, wires, and another floor. Seven walks do not say how seldom it falls now, so the 0.1 m/s above stay.

## Let it lie down before you let it go

    python examples/duck/computer/walk.py --off       # it walks, lies down within three seconds, and somebody presses the button
    python examples/duck/computer/walk.py --off 0     # he presses while it stands

The button frees all joints, and **a duck that stands then falls on its bill:** the knees bend by 14 degrees to their stops, the feet by 32 to theirs, and after 0.7 s it lies on breast and bill,
77 degrees ahead. Hold it, or let the program do it: `lie_down()` in [program.py](../../plan/duck/walk/program.py) takes three seconds to the pose in which it lies anyway, with the bill up. For somebody in danger the button is right at any time.

What that does to the servos. Rotor and gears count 0.0234 kg m² at the output of one, so a joint that turns with w and is stopped at once strains its teeth by about `w sqrt(0.0234 k)`, where k is how
stiff gear and leg are. **Nobody has measured k**, and neither the makers nor anybody we found say it. `check` and `sim` therefore take the gear as rigid, warn (J027) and name 45 to 85 Nm, which is no real number. Simulated
with a k:

| | the fastest joint meets its stop with | the torque at 85 Nm/rad | at 200 Nm/rad | more than the 3 Nm of the servo if stiffer than |
|---|---|---|---|---|
| let go while it stands, the knees | 122 deg/s | 2.6 Nm | 3.9 Nm | 110 Nm/rad, 1.6 degrees at 3 Nm |
| the same, the feet a moment later | 180 deg/s | 3.8 Nm | 5.8 Nm | 50 Nm/rad, 3.2 degrees at 3 Nm |
| after lying down | 32 deg/s | 0.8 Nm | 1.2 Nm | some 1300 Nm/rad, 0.13 degrees at 3 Nm |

The last row is by the formula. 3 Nm are the stall torque, not what breaks a tooth: that the maker does not say either. To pad the stops instead would take some 4 mm of way at the knee under constant force, so 8 mm of foam or
more, and the shells have no room for that. **Measure k** on the first servo: hold the horn, load it with a known weight on a lever, and see by how much it gives.

## The main board: `board/`

    nihilo -C examples/duck/board check

Supply, charger, three breakers and the wires of the fourteen servos, a sensor that knows which way is up, a button that lets all joints go, and a loudspeaker, with a Raspberry Pi Zero 2 W on top: 100 x 65 x 15 mm,
41.23 USD at five. Somebody made it who had the words of its owner, [wish.txt](board/wish.txt) and the letters [1](board/letter.txt), [2](board/letter2.txt) and [3](board/letter3.txt), and this program. Two others judged its
second version: **fit, with remarks** ([what they found](../../plan/reviews/blind/README.md)).

The third had another program, the fourth has another circuit, and no judge has seen either. `fab` tried 609 ways of harming the third; 537 were borne, 72 not: a wire of the loudspeaker or the plus of a servo on the battery, the charger or the
5 V, 48 of them; a battery that sags, or one of 24 V; a sensor that talks nonsense ([all](board/complaints.txt)). Each has changed something on the fourth: a transistor in each wire of the loudspeaker, stronger diodes at the legs, a charger that stays on while it lifts
a tired battery. Its maker has played 62 of the 72 again, each by its name, and they are borne; the whole run has to say the rest.
In its shells the duck walks a whole minute on the fourth as on the third: 5.48 m, and it was 5.46 and 5.6; it does not fall, and none of 43 414 answers of its servos is missed.

It measures its own sensor, which may be wrong by up to 10 degrees a second about each axis; it tells with beeps how full the battery is; it lets go of a leg that is stuck before the transistor behind its breaker gets too hot; and a finished board is
tried on a table with nothing but battery and button ([how](board/HANDOVER.en.md)).

Three walks on the third version that its maker had not tried, with the program of the computer on top and the weights of look a. The sensor is wrong by the usual 12 mg along each axis, and about
them by up to three times what its maker calls usual, one degree a second:

| the sense of turning is wrong by | asked for | way | leans at most | "up" is wrong by, in the middle and at most | answers of the servos missed |
|---|---|---|---|---|---|
| 2, -3 and 1 degrees a second, LEVEL pressed | 0.1 m/s for a minute | 6.56 m, turned by 26° | 14.3° | 0.6° and 2.1° | 0 of 42 000 |
| 2, 2 and 2, LEVEL never pressed, battery nearly empty: 10.4 V, under load 9.8 V | 0.1 m/s for 7 s | 0.56 m, turned by 2° | 7.7° | 0.9° and 1.8° | 0 of 5600 |
| 2, -3 and 1, LEVEL never pressed | 0.5 rad/s to the left for 7 s | on the spot, turned by 193° | 7.1° | 1.3° and 2.1° | 0 of 5600 |

**It can be ordered** since 27 December. One long run of `nihilo fab`, more than eleven hours of a machine with four processors, made the files for the factory and attacked board and program 674 times; nothing broke that has to stay
whole, and 61 attacks it did not judge because no scenario would show them, most of them servos at -20 or 100 °C. How finished boards are tested one by one is still being computed. Board and program have to
come from the same run, for `nihilo.lock` says which pin of the controller does what. Nobody has built one.

## What is missing

- `skin`, the word that has `check` look for what sticks out of the shells: it judges them link by link as yet, and takes for bare what the shell of the neighbour covers.
- Hands. How it goes together is computed, screw by screw, and nobody has done it. Some screws are others than those of the public robot, since there the shells were not:
  longer ones through the shells, low heads (ISO 7380-1) below them, M2 x 3 in front in the wings with 1.5 mm of thread. One screw below each hip, outside, has no room and is left out.
  frame.json has 182 screws, and 63 are for the shells. Two are left out: 243, as in [the shopping list](../../plan/duck/buy/purchases.md). 20 of them come out again when a shell
  goes on, whose longer screws take their holes; `machine.md` has a table of all and their steps. The two M3 x 8 in front in the head have
  cylinder heads, for their recess is 5.5 mm wide and a low head 5.7.
- How far each servo is turned when its disc is screwed on is told now, before the first of the steps: [plan/duck/first](../../plan/duck/first/README.md), with a program that gives each its number and its
  middle, one that puts the legs right and tries every joint alone, and one that walks by keys. No real servo has heard any of them.
- How deep the holes in the case of a servo are. 5 mm is our estimate (registry/link/sts3215); the maker's drawing does not say it. Of the long screws of the shells the M2 x 12 of the shanks sit
  3.0 to 3.1 mm deep in it, the M2 x 10 2.7 to 2.8, those of the neck, M2 x 14 and M2 x 12, 3.8 and 3.3. Measure the holes before the first one goes in.
- What comes `tilted` on the bench (keel, gate, belly and back, past the legs that are turned aside) is only looked at in its place.
- The air of 0.5 mm behind the idle disc of a servo in the assemblies with screws is an estimate.
- The joints' 4.9 rad/s are the fastest that the servo's package lets its inner goal move, 3 Nm its stall torque.
