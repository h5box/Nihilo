# An arm with six joints

Three brushless joints with a board each turn base, shoulder and elbow, three bus servos STS3215 the wrist, and a hub joins them to
a computer that writes lines of text over USB. 240 mm from the shoulder to the wrist, 120 mm more to the last disc, 6 kg.
The simulation runs the firmware of all four boards, each on its own chip in its own circuit, with the bus, the cables and the bodies.

**Before anybody orders or connects anything**

- **Nobody has built it.** Every number here is computed.
- **It falls when it is stopped.** The button takes the force from all six joints, and there is no brake. Stopped on its way the
  shoulder fell from 9 to 62 degrees in 0.4 s, faster and faster. So do a missing supply and a broken cable. Hold the arm or let it rest on something
  before you press the button to work at it, and keep hands and faces out of its reach: a drive weighs 1.6 kg.
- **What the button does and what nobody knows about it.** `nihilo check` looks for a way on which the gate drivers of the three big joints could stay on while the button is
  pressed, through every part and every pin whatever the firmware does with it, and finds none (J021). It lists what the stop rests on: a contact that welds or one of these parts
  that breaks, and it stops nothing. The three servos of the wrist are not in that proof; the simulation shows that they let go. The button has one channel and belongs to no safety category. What else goes wrong with it
  stands in `hub/README.md`.
- **It does not feel you.** A joint gives up to 8 Nm, 67 N at the end of a link of 120 mm. When something held the elbow, the hub gave up after 110 ms; until then it
  pushed, and the blow that stops the rotor was three times as strong for a moment.
- **It does not know its place after the supply was gone.** Somebody has to put it into a known pose and tell it. A wrong `here` is a wrong arm.
- Nothing keeps the links from running into each other or into the table. `nihilo sim` lets them pass through each other and says so afterwards (J026); of the table it knows nothing.

## What was simulated

    nihilo -C examples/arm6 sim move

It is slow: `blocked`, 1.2 s, took 8 minutes of one core, 400 times as long as the arm itself needs. All four together take 20 minutes on four cores, and the first time some more, while the
simulator is built and the stop is proved.

| Scenario | What happens | What came out |
|---|---|---|
| `move` | to 20, 25, -30, 20, 15, 30 degrees and back | there after 0.7 s, each joint within 0.35 degrees of what it was told; back within 0.3 |
| `blocked` | something holds the elbow on the way | 110 ms later `stopped: joint 3 is held by something`; the others stand within 0.3 s and hold; the base creeps on by 0.1 degrees in a second |
| `cable-cut` | the bus breaks between base and shoulder | 36 ms later `stopped: joint 2 says nothing`; base and wrist hold, shoulder and elbow let go: the shoulder falls from 9 to 63 degrees in 0.4 s |
| `stop` | the button is pressed on the way | reported after 2.5 ms; all six let go, and the shoulder falls from 9 to 62 degrees in 0.4 s |

Each begins like a real arm: 24 V come, the hub answers after 0.32 s, the computer gives each joint its calibration, tells it its
place, and starts.

**Compared with MuJoCo.** `crates/nihilo/tests/arm6.rs` moves the same bodies there: along the way that the hub plans, with the stiffness that the hub
asks of a joint, with the friction and the gears that the packages name, and with the servo that Rhoban has measured and published. No board, firmware or bus is in it. The largest
differences on the whole way:

| | base | shoulder | elbow | wrist nods | aside | rolls | hand |
|---|---|---|---|---|---|---|---|
| `move` | 0.05° | 0.05° | 0.06° | 0.07° | 0.08° | 0.10° | 0.5 mm |
| `cable-cut` | 0.08° | 0.20° | 0.09° | 0.07° | 0.08° | 0.09° | 1.5 mm |
| `stop` | 0.04° | 0.24° | 0.09° | 0.07° | 0.16° | 0.24° | 1.9 mm |

That says that boards and firmware do what they are told, and that the bodies move by the laws. It does not say that the masses, the friction or the
gears of a real arm are those of the source: both sides read them from there.

## What it bears and how fast it is

| Joint | Range | Fastest on the way | Most | To hold itself, stretched out |
|---|---|---|---|---|
| turn | ±170° | 2 rad/s | 8 Nm | - |
| shoulder | ±100° | 2 rad/s | 8 Nm | 2.9 Nm |
| elbow | ±100° | 2 rad/s | 8 Nm | 0.41 Nm |
| nod | ±90° | 1.2 rad/s | a third of 3 Nm | 0.12 Nm |
| aside | ±80° | 1.2 rad/s | a third of 3 Nm | 0.04 Nm |
| roll | ±150° | 1.2 rad/s | a third of 3 Nm | - |

`nihilo -C examples/arm6 motion` computes the last column and writes the bodies for MuJoCo and as URDF. The motor of a drive gives 3.7 Nm for long and 8 Nm for a
short while (`registry/link/arm-mj5208/README.md`). That leaves about 0.24 kg at the last disc for long, stretched out, and 0.5 kg for moments.

`hub/fw/hub.c` allows the shoulder ±100° and the elbow ±150°: in this arm the elbow meets a wrist that is turned aside beyond 100°. Nobody stops it there but you.

## What is not modelled

- Links pass through each other, which is told (J026), through the table and through cables, which is not. The end of a range is a soft stop, no metal.
- The gears are an efficiency of 78 %, which is an estimate, and dry friction: no play, no springiness. The hand of a real arm will hang and shake more than here.
- All boards share one ground. That a cable carries 10 A and lifts the ground at its far end does not show.
- The half bridges of the motors are simulated as their mean while they switch evenly: noise of the switching and what it does to
  the bus and the encoders is not in it.
- Motors do not get warm in two seconds. Nobody has simulated ten minutes of work.
- The calibration of a joint is given, not found: it is the one of the motor in the simulation. `docs/JOINT.md` tells of a joint alone that found its own.
- `docs/STATUS.md` lists the rest.

## What to buy

The four boards as `nihilo fab` packs them in `hub` and in `examples/joint24`:

| Board | Size | Parts for one, bought for five |
|---|---|---|
| hub | 90 x 60 mm, 4 layers, 150 parts | 205 USD |
| joint, three times | 76 mm round, 4 layers, 117 parts | 103 USD |

`nihilo fab --draft` lays out both with every connection, and KiCad's own rule check finds nothing in either (25 December 2026, `--effort 1`). What the tests of the finished boards find has not
been counted. Beside the boards:

| Pieces | What | Price |
|---:|---|---|
| 3 | motor mj5208, mjbots | 74 USD each, 24 December 2026 |
| 3 | servo STS3215-C018, 12 V, with a disc on both ends | 29 USD each |
| 1 | supply 24 V, 10 A, with a limit of its own | |
| 1 | emergency stop with a contact that opens | |
| 3 | magnet 6 mm x 2.5 mm, magnetized across | |
| | bearings, pins, inserts, screws | `build/solids/machine.md` counts them |

    nihilo -C examples/arm6 solids

writes that sheet, a STEP and an STL file of every part that has to be printed (7 kinds, PA12) or milled (6 kinds, 6061), and `machine.step` with all of them in their place. The
sheet also tells the order in which they go together. The boards stand 3 mm behind the motors: each needs four screws M3 x 8 and four spacers that are not on the sheet.

Cables: XT30 with 1.3 mm² from the hub to each joint, 250, 450 and 700 mm; the bus with four thin wires from joint to joint, `CANH` and `CANL`
twisted. They have to go around the axes with a loop: the lengths are estimates, and nobody has laid one. `hub/README.md` tells what matters with them.

## The first time

1. The hub alone: `hub/README.md`, "First switch-on".
2. One joint at a time, motor on the bench without gear and arm, supply limited to 1 A. Give its program its number: `NUMBER` 1, 2, 3 in `examples/joint24/hw/main.nhl`; two with the
   same number answer at once and neither is understood.
3. Its calibration, while the rotor turns freely by two turns and a little: `do 1 2 0`. It takes five seconds and is kept. `get 1 64` to `get 1 69` tell it.
4. The button, before there is an arm: press it while a motor turns. The hub has to say `stopped: the stop is pressed`, and the motor has to run out freely.
5. Now the bodies. Screw the foot to the table: stretched out, the arm can tip it.
6. Lay the arm where nothing can fall, upright or on a support. `here 0 0 0` tells the three drives that all axes are at 0: the
   arm stands upright. `where` has to agree with what you see, also after you have moved each joint by hand: the signs as well.
7. `start` holds it. Then small steps: `go 2 0 0 0 0 0`, one joint after the other, a hand at the button.
8. `watch 200` makes the arm rest when the computer says nothing for 200 ms.

The lines that the hub understands stand in `hub/fw/hub.h`.
