# An arm with six joints

Three brushless joints with a board each turn base, shoulder and elbow, three bus servos STS3215 the wrist, and a hub joins them to
a computer that writes lines of text over USB. 240 mm from the shoulder to the wrist, 120 mm more to the last disc, 6 kg.
The simulation runs the firmware of all four boards, each on its own chip in its own circuit, with the bus, the cables and the bodies.

**Before anybody orders or connects anything**

- **Nobody has built it.** Every number here is computed.
- **It sinks when it is stopped, and nothing holds it.** The button takes the force from all six joints, and so do `off`, a missing supply and a broken cable. Within 12 ms relays on
  the boards then join the wires of the three big motors (docs/JOINT.md, "The brake"). A motor like that brakes what turns it and holds nothing. From stretched out level the hand comes
  down on the table after 0.38 s with 0.6 m/s and 0.07 J if the contacts are as bad as their sheet allows, 100 mohm, and after 0.8 s with 0.25 m/s and 0.01 J if they are good: in MuJoCo.
  The rule for robots beside people allows a hand 0.5 J (ISO/TS 15066: 280 N at 75 N/mm). That is about a blow; whoever lies between arm and table bears its weight.
- **Without its relays it falls, and it hits hard.** Pressed on the way of the scenario `stop`, the hand comes down on the table 0.55 s later with 4 m/s and 3.8 J, as much as 0.4 kg dropped from a
  metre; stretched out level after 0.18 s with 2.4 m/s and 1.3 J. The shoulder then turns with 635 degrees/s. That is what is left if a splash of solder joins the end of the coils
  with ground, and with one bad relay half of the brake is left. So **no hand and no face below it or beside it, ever, and least of all when you press.** Hold the arm or let it rest on
  something before you press the button to work at it.
- **What turns goes on turning for a moment.** The base at its 2 rad/s, with the arm stretched out, turns 3 degrees more, 19 mm at the hand, and stands 0.05 s after the button (scenario `stop-far`).
- **What the button does and what nobody knows about it.** `nihilo check` looks for a way on which the gate drivers of the three big joints could stay on while the button is
  pressed, through every part and every pin whatever the firmware does with it, and found none (J021) until the boards got their relays. Since 25 December 2026 it says of all three
  that it cannot tell (J024): it knows no limit for what motors and relays give back while small transistors look at their coils, see `plan/stop/left.md`. It never was a proof. It lists what the stop rests on: a contact that
  welds or one of these parts that breaks, and it stops nothing. The search leaves out the three servos of the wrist; the hub tells them to let go, but they may keep their supply for a
  while: count on it that the wrist still pushes. Of the button's two contacts each ends the line by itself, but behind them there is one line and one switch: it belongs to no safety category. What else goes wrong with it stands in `hub/README.md`.
- **It does not feel you.** A joint gives up to 8 Nm, 67 N at the end of a link of 120 mm. When something held the elbow, the hub gave up after 0.2 s; until then it
  pushed with 2.9 Nm. How hard the blow is that stops the rotor nobody has computed: `sim` takes the gears as rigid and says that its number for that is none (J027).
- **Stopped is not let go.** After `stopped: joint 3 is held by something` every joint that something stands in the way of stops pressing, but the arm stays held. It gives way to whoever pushes a
  joint by more than 2 degrees, some 4 Nm or 35 N at 120 mm. Whoever is still caught gets free with the button or `off`, and **both let the arm sink**: hold it first.
- **It does not know its place after the supply was gone.** Somebody has to put it into a known pose and tell it. A wrong `here` is a wrong arm.
- Nothing keeps the links from running into each other or into the table. `nihilo sim` lets them pass through each other and says so afterwards (J026); of the table it knows nothing.

## What was simulated

    nihilo -C examples/arm6 sim move

It is slow: about 130 s of one core for a second of the arm (26 December 2026, a shared server with four cores), and the first time some more, while the
simulator is built and `check` looks for ways around the stop.

| Scenario | What happens | What came out |
|---|---|---|
| `move` | to 20, 25, -30, 20, 15, 30 degrees and back | there after 0.7 s, each joint within 0.21 degrees of what it was told; back within 0.3 |
| `blocked` | something holds the elbow on the way | 0.2 s later `stopped: joint 3 is held by something`; the others stand 0.07 s after that and hold: none turns with as much as 0.1 degrees a second |
| `caught` | something holds elbow and shoulder | 0.11 s after the first `stopped: joint 3 is held by something`; the elbow stops pressing within a tenth of a second, the shoulder only 0.29 s after the message: until then it presses with 7.7 Nm, then with 0.24 |
| `finger` | something keeps the wrist from nodding | 0.22 s later `stopped: joint 4 is held by something`; the servo presses with 1.0 Nm for another 0.14 s, then with nothing |
| `let-go` | the same for 70 ms, then the elbow is free again | it catches up with 2.18 rad/s at most, and all go on: `there` 0.7 s after the order |
| `cable-cut` | the bus breaks between base and shoulder | 36 ms later `stopped: joint 2 says nothing`; base and wrist hold, shoulder and elbow let go: the shoulder sinks from 9 to 13.5 degrees in 0.4 s |
| `stop` | the button is pressed on the way | reported after 0.5 ms; all six let go, base and elbow stand after 50 ms, and the shoulder sinks from 9 to 13.5 degrees in 0.4 s |
| `stop-far` | the button is pressed with the arm stretched out and the base at full speed | the base stands after 0.05 s, 3 degrees further; the shoulder sinks from 41 to 100 degrees in 1.15 s, after the first 30 ms with 1.3 rad/s at the most, the hand with 0.46 m/s |

Each begins like a real arm: 24 V come, the hub answers after 0.32 s, the computer gives each joint its calibration, tells it its
place, starts, and allows the full speed. Nobody gets a supply before the button was pressed once and let go.

**Compared with MuJoCo.** `crates/nihilo/tests/arm6.rs` moves the same bodies there: along the way that the hub plans, with the stiffness that the hub
asks of a joint and with what holds the arm's weight there, with the friction and the gears that the packages name, and with the servo that Rhoban has measured and published. A motor whose wires are joined brakes there by the law of a star of resistors, two of them contacts that a current makes better as Holm found it. No board, firmware or bus is in it. The largest
differences on the whole way:

| | base | shoulder | elbow | wrist nods | aside | rolls | hand |
|---|---|---|---|---|---|---|---|
| `move` | 0.19° | 0.25° | 0.31° | 0.09° | 0.10° | 0.16° | 0.5 mm |
| `cable-cut` | 0.21° | 0.25° | 0.28° | 0.24° | 0.10° | 0.39° | 0.4 mm |
| `stop` | 0.19° | 0.25° | 0.28° | 0.09° | 0.06° | 0.15° | 0.5 mm |
| `stop-far` | 0.48° | 0.35° | 0.28° | 0.12° | 0° | 0° | 2.5 mm |

That says that boards and firmware do what they are told, and that the bodies move by the laws. It does not say that the masses, the friction or the
gears of a real arm are those of the source: both sides read them from there.

## What it bears and how fast it is

| Joint | Range | Fastest on the way | Most | To hold itself, stretched out |
|---|---|---|---|---|
| turn | ±170° | 2 rad/s | 8 Nm | - |
| shoulder | ±100° | 2 rad/s | 8 Nm | 2.9 Nm |
| elbow | ±100° | 2 rad/s | 3 Nm | 0.41 Nm |
| nod | ±90° | 1.2 rad/s | a third of 3 Nm | 0.12 Nm |
| aside | ±80° | 1.2 rad/s | a third of 3 Nm | 0.04 Nm |
| roll | ±150° | 1.2 rad/s | a third of 3 Nm | - |

`nihilo -C examples/arm6 motion` computes the last column and writes the bodies for MuJoCo and as URDF. 8 Nm are what the motor makes, times 15; the gears are
taken to lose 22 % of it. With 10 A, which the board bears for long, 3.0 Nm come out of a gear. **Stretched out level the arm lifts itself for long and nothing else: 0.03 kg at the last disc.** With 20 A, for
seconds, it is 6.1 Nm, and 0.5 kg leave something to speed up with. Standing still is easier, for then the friction of the gears helps.
The discs of the gears hold 2.9 times 8 Nm, says `nihilo solids`: once, new and dry. How many blows they bear nobody has calculated.

The hub refuses to send a joint beyond these ranges.

A joint holds its place like a spring of 120 Nm/rad, and the hub adds what the arm itself weighs, so that the spring does not have to give for it: in the test of the hub each joint stands
within 0.3 degrees of its goal, where the shoulder was 1.4 too low before. What the hand carries the hub does not know: by calculation 0.5 kg at the last disc pull the stretched-out shoulder 0.8 degrees down, 5 mm at the hand. On the way the three servos of the
wrist are up to 2.2, 1.6 and 4 degrees behind; they are right again when the arm stands.

Each joint alone may go through its whole `range` without a link touching another. Two together may not everywhere: with shoulder and elbow both at -100°,
or both at 100°, and all others at 0, the wrist goes 4 mm into the foot. Whoever commands the arm has to keep out of there.

## What is not modelled

- Links pass through each other, which is told (J026), through the table and through cables, which is not. The end of a range is a soft stop, no metal.
- The gears are an efficiency of 78 %, which is an estimate, and dry friction: no play, no springiness. The hand of a real arm will hang and shake more than here:
  the drawing of the gears has 0.5 degrees of play in each drive, 3 mm at the hand, and by the 320 Nm/rad that somebody measured on a printed gear of this kind the shoulder gives another 0.5 at 2.9 Nm.
- All boards share one ground. That a cable carries 10 A and lifts the ground at its far end does not show.
- The half bridges of the motors are simulated as their mean while they switch evenly: noise of the switching and what it does to
  the bus and the encoders is not in it.
- Motors do not get warm in two seconds. Nobody has simulated ten minutes of work.
- The calibration of a joint is given, not found: it is the one of the motor in the simulation behind relay contacts of 0.1 ohm, the most that their sheet allows. `bench/` has a joint that finds its own.
- `docs/LIMITS.md` lists the rest.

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
| 1 | emergency stop with two contacts that open | 97 USD |
| 3 | thermistor 10 kΩ at 25 °C, B 3988 K, with two wires, for the motor, which has none: without it a board reports fault 8 and its motor does not run | |
| 3 | magnet 6 mm x 2.5 mm, N35 or stronger, magnetized across | |
| 3 | cable from the hub to a servo of the wrist, 0.70, 0.80 and 0.85 m, three wires of at least 0.2 mm² (AWG 24), a Molex SPOX 5264 with three contacts at both ends. What comes with the servo is 15 cm long | |
| | bearings, pins, inserts, screws | `build/solids/machine.md` counts them |

    nihilo -C examples/arm6 solids

writes that sheet, a STEP and an STL file of every part that has to be printed (8 kinds, PA12) or milled (6 kinds, 6061), and `machine.step` with all of them in their place. The
sheet also tells the order in which they go together. The boards stand 3 mm behind the plate on the back of each drive, `BackPlate`, their parts away from the motor: each needs four screws M3 x 8 and four spacers that are not on the sheet. The spacers and the disc
`MagnetSeat` under the magnet decide what the encoder sees: 1.6 mm from the magnet to its chip are 52 mT with N35, and its data sheet wants 35 to 70. Without the disc it is too weak, and the board may
refuse the angle with fault 5.

What the sheet does not say:

- The four holes of 2.5 mm in `BackPlate` get threads M3, the six of 3.3 mm in `Output` threads M4. The STEP files have them plain.
- The second disc goes in turned by half a turn against the first. It has no mark, and it fits the pins only like that.
- The three wires of the motor go through the slot in `BackPlate`. The motor can be screwed on in four places, and only in one of them the wires meet the slot. Tie them down: the rotor turns above them.
- Where the boards are. The places it lists are good for the weight only.

Cables: XT30 with 1.3 mm² from the hub to each joint, 250, 450 and 700 mm; the bus with four thin wires from joint to joint, `CANH` and `CANL`
twisted. The three of the servos go from the hub over base, shoulder and elbow. With 0.2 mm² a servo at the end of 0.85 m loses 0.4 V of its 12 when it stalls with all of its voltage, 2.9 A, and the hub gives it a
third of that. All have to go around the axes with a loop: the lengths are estimates, and nobody has laid one. A second estimate has
390 mm for the bus from base to shoulder, `b2`, where the source has 350: cut each when you know its way. `machine.md` does not count the cables of the servos, for they belong to the board of the hub.
`hub/README.md` tells what matters with the others.

## The first time

1. The hub alone: `hub/README.md`, "First switch-on".
2. One joint at a time, motor on the bench without gear and arm, supply limited to 1 A. After each power-up press the button and let it go: before that the hub gives nobody a supply. Glue the thermistor to the motor and put its two wires into the board. The bus goes from the hub to this board alone: all
   boards are number 1 as they come, and two with the same number answer at once and neither is understood. In lines to the hub, here for the shoulder, number 2:
   `set 1 14 1`, the gear turns the other way round than the motor; `set 1 4 4009999a`, no push above 2.15 rad/s, so that no joint turns faster than 2.2; `set 1 1 2`, its number from now on; `do 2 5 0`, keep all that. The base stays number 1 and needs
   `do 1 5 0`, the elbow becomes 3. In the simulation `hw/main.nhl` says the same with `NUMBER`, `REVERSED` and `SPEED_MAX`.
3. Its calibration, while the rotor turns freely by two turns and a little: `do 2 2 0`. It takes five seconds, then the hub says `calibration: joint 2 is done`, and it is kept. `get 2 64` to `get 2 69` tell it. The first of them, the resistance, says how good the contacts of the relays are: some 0.05 ohm with good ones, 0.13 with the worst that their sheet allows.
4. The button, still with this one joint on the bench: `do 2 3 0`, it is at 0 now, `start 2`, and `go 0 30 0 0 0 0` turns the rotor by a turn and a quarter in 3 s: after power-up the hub goes with a tenth of its speed. Press the button while it turns. The hub has to say
   `stopped: the stop is pressed`, and the motor has to run out freely. `clear`, let go of the button: `stop: released`. That was a supply cut, so the joint has forgotten its place. With `start 2` the hub does not ask for the other joints.
   `examples/arm6/bench` plays steps 2 to 4 with these lines, on a drive as it comes: `nihilo -C examples/arm6/bench sim`.
5. Now the bodies. Before the forks of the wrist are screwed on, the three servos want a number and a zero of their own: steps 7 and 8 of "First switch-on" in `hub/README.md`. Screw the foot to the table: stretched out, the arm can tip it.
6. Stand the arm upright, all axes at 0, and let somebody or something hold it. **Once**, after it was put together: `do 1 4 0`, `do 2 4 0`, `do 3 4 0`. The boards keep how the magnets sit, which are glued at any angle; without
   that all that follows is wrong by up to 12 degrees, each joint by its own. After every power-up, upright: `here 0 0 0`; it has to be right within 10 degrees, the encoder knows the rest. `where` has to agree with what
   you see, also after you have moved each joint by hand, the signs as well. A joint with the wrong sign: `set N 14 0`, `do N 5 0`, and this step again.
7. `start` holds it. `clear` after something stopped it does not let go, `start` goes on from there; **`off` lets it sink**. Then small steps: `go 2 0 0 0 0 0`, one joint after the other, a hand at the button. They go with a tenth of the speeds above; `speed 100` allows all of it.
8. `watch 200` makes the arm rest when the computer says nothing for 200 ms. That is for a program: typed by hand it stops the arm 0.2 s later. Without it the arm goes to its goal and holds it, whatever becomes of
   the computer.

The lines that the hub understands stand in `hub/fw/hub.h`.
