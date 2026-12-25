# An arm with six joints

Three brushless joints with a board each turn base, shoulder and elbow, three bus servos STS3215 the wrist, and a hub joins them to
a computer that writes lines of text over USB. 240 mm from the shoulder to the wrist, 120 mm more to the last disc, 6 kg.
The simulation runs the firmware of all four boards, each on its own chip in its own circuit, with the bus, the cables and the bodies.

**Before anybody orders or connects anything**

- **Nobody has built it.** Every number here is computed.
- **It falls when it is stopped, and it hits hard.** The button takes the force from all six joints, and nothing brakes them: there is no brake, and a motor without its bridge turns
  freely. Pressed on the way of the scenario `stop`, the hand comes down on the table 0.55 s later with 4 m/s and 3.8 J, as much as 0.4 kg dropped from a metre; let go at rest 10 degrees beside upright
  with nearly as much, stretched out level after 0.18 s with 2.4 m/s and 1.3 J. **No hand and no face below it or beside it, ever, and least of all when you press.** So do a missing supply and a
  broken cable. Hold the arm or let it rest on something before you press the button to work at it.
- **What the button does and what nobody knows about it.** `nihilo check` looks for a way on which the gate drivers of the three big joints could stay on while the button is
  pressed, through every part and every pin whatever the firmware does with it, and finds none (J021). It lists what the stop rests on: a contact that welds or one of these parts
  that breaks, and it stops nothing. The three servos of the wrist are not in that proof; the simulation shows that they let go. The button has one channel and belongs to no safety category. What else goes wrong with it
  stands in `hub/README.md`.
- **It does not feel you.** A joint gives up to 8 Nm, 67 N at the end of a link of 120 mm. When something held the elbow, the hub gave up after 110 ms; until then it
  pushed. How hard the blow is that stops the rotor nobody has computed: `sim` takes the gears as rigid and says that its number for that is none (J027).
- **It does not know its place after the supply was gone.** Somebody has to put it into a known pose and tell it. A wrong `here` is a wrong arm.
- Nothing keeps the links from running into each other or into the table. `nihilo sim` lets them pass through each other and says so afterwards (J026); of the table it knows nothing.

## What was simulated

    nihilo -C examples/arm6 sim move

It is slow: about 200 s of one core for a second of the arm (25 December 2026, a shared server with four cores). All four together took 10 minutes there, and the first time some more, while the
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
| `cable-cut` | 0.08° | 0.20° | 0.08° | 0.07° | 0.08° | 0.09° | 1.5 mm |
| `stop` | 0.04° | 0.25° | 0.10° | 0.07° | 0.16° | 0.23° | 2.0 mm |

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

`nihilo -C examples/arm6 motion` computes the last column and writes the bodies for MuJoCo and as URDF. 8 Nm are what the motor makes, times 15; the gears are
taken to lose 22 % of it. With 10 A, which the board bears for long, 3.0 Nm come out of a gear. **Stretched out level the arm lifts itself for long and nothing else: 0.03 kg at the last disc.** With 20 A, for
seconds, it is 6.1 Nm, and 0.5 kg leave something to speed up with. Standing still is easier, for then the friction of the gears helps.

`hub/fw/hub.c` allows more than the bodies do: the elbow 150° instead of 100°, where it meets a wrist that is turned aside, nod 100° instead of 90°, aside 100° instead of 80° and roll 170° instead of 150°.
Nobody stops them there but you.

Each joint alone may go through its whole `range` without a link touching another. Two together may not everywhere: with shoulder and elbow both at -100°,
or both at 100°, and all others at 0, the wrist goes 4 mm into the foot. Whoever commands the arm has to keep out of there.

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

| Board | Size | Parts on one, bought for five |
|---|---|---|
| hub | 90 x 60 mm, 4 layers | 20 USD |
| joint, three times | 76 mm round, 4 layers | 29 USD each |

`nihilo fab --draft` lays out both with every connection, and KiCad's own rule check finds nothing in either (25 December 2026, `--effort 1`). What the tests of the finished boards find has not
been counted. `nihilo check` in `hub` says 205 USD and in `examples/joint24` 103 USD: they count the button and three servos, and the motor, which stand here:

| Pieces | What | Price |
|---:|---|---|
| 3 | motor mj5208, mjbots | 74 USD each, 24 December 2026 |
| 3 | servo STS3215-C018, 12 V, with a disc on both ends | 29 USD each |
| 1 | supply 24 V, 10 A, with a limit of its own | |
| 1 | emergency stop with a contact that opens | 97 USD |
| 3 | thermistor 10 kΩ at 25 °C, B 3988 K, with two wires, for the motor, which has none: without it a board reports fault 8 and its motor does not run | |
| 3 | magnet 6 mm x 2.5 mm, magnetized across | |
| | bearings, pins, inserts, screws | `build/solids/machine.md` counts them |

    nihilo -C examples/arm6 solids

writes that sheet, a STEP and an STL file of every part that has to be printed (7 kinds, PA12) or milled (6 kinds, 6061), and `machine.step` with all of them in their place. The
sheet also tells the order in which they go together. The boards stand 3 mm behind the motors: each needs four screws M3 x 8 and four spacers that are not on the sheet.

Cables: XT30 with 1.3 mm² from the hub to each joint, 250, 450 and 700 mm; the bus with four thin wires from joint to joint, `CANH` and `CANL`
twisted. They have to go around the axes with a loop: the lengths are estimates, and nobody has laid one. `hub/README.md` tells what matters with them.

## The first time

1. The hub alone: `hub/README.md`, "First switch-on".
2. One joint at a time, motor on the bench without gear and arm, supply limited to 1 A. Glue the thermistor to the motor and put its two wires into the board. The bus goes from the hub to this board alone: all
   boards are number 1 as they come, and two with the same number answer at once and neither is understood. In lines to the hub, here for the shoulder, number 2:
   `set 1 14 1`, the gear turns the other way round than the motor; `set 1 4 400ccccd`, no push above 2.2 rad/s; `set 1 1 2`, its number from now on; `do 2 5 0`, keep all that. The base stays number 1 and needs
   `do 1 5 0`, the elbow becomes 3. In the simulation `hw/main.nhl` says the same with `NUMBER`, `REVERSED` and `SPEED_MAX`.
3. Its calibration, while the rotor turns freely by two turns and a little: `do 2 2 0`. It takes five seconds and is kept. `get 2 64` to `get 2 69` tell it.
4. The button, before there is an arm: press it while a motor turns. The hub has to say `stopped: the stop is pressed`, and the motor has to run out freely.
5. Now the bodies. Screw the foot to the table: stretched out, the arm can tip it.
6. Stand the arm upright, all axes at 0, and let somebody or something hold it. **Once**, after it was put together: `do 1 4 0`, `do 2 4 0`, `do 3 4 0`. The boards keep how the magnets sit, which are glued at any angle; without
   that all that follows is wrong by up to 12 degrees, each joint by its own. After every power-up, upright: `here 0 0 0`; it has to be right within 10 degrees, the encoder knows the rest. `where` has to agree with what
   you see, also after you have moved each joint by hand, the signs as well. A joint with the wrong sign: `set N 14 0`, `do N 5 0`, and this step again.
7. `start` holds it. Then small steps: `go 2 0 0 0 0 0`, one joint after the other, a hand at the button.
8. `watch 200` makes the arm rest when the computer says nothing for 200 ms.

The lines that the hub understands stand in `hub/fw/hub.h`.
