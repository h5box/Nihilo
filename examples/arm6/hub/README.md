# The hub of the arm with six joints

Three brushless joints on CAN FD (base, shoulder, elbow) and three bus servos STS3215 (the wrist) as
one arm, for a computer that writes lines of text.

`fw/hub.c` is the arm: it knows no pins and no clock. `fw/main.c` ties it to the chip, and `hw/main.nhl` is the board.

    nihilo -C examples/arm6/hub check
    nihilo -C examples/arm6/hub sim

The first simulation takes some minutes. The joints in it are played: `packages/hub-bench` has one that speaks as a real
one does and turns a wheel. `cargo test -p nihilo-native --test hub` runs `hub.c` against the firmware of three joints
with simulated motors.

**Do not order it yet.** Nobody has built the board, and no whole `nihilo fab` has passed. One of 26 December 2026 found that 31 of 477 attacks failed, and a later one, of the
state before 1 January 2027, refused the board again. What they found and what came of it:

- **12 V of a servo on ground or on 3.3 V** (`j4.P2`): the converter gave 3.0 to 3.7 A on average, and its sheet allows 3 A. The program switches it off after 50 ms now.
- **24 V on the same contact**: 830 mA, averaged over a second, went through a capacitor that bears 670 mA. It is a smaller one for 50 V now.
- **The two data lines of the USB plug** were 7.6 and 5.3 mm long, and one of them changed the layer alone. Their clamp is turned now so that they run straight through it.
- **Two wires of the button that touch** stopped nothing. Now the button has two contacts, and each of them stops the arm: see "The board".
- **Sparks at the two data contacts of the USB plug**, 8 attacks of December. With 8 kV at a board at rest they pass now; the others have not been played again.
- Twelve were a mistake of the attacks, which left a supply switched off that the scenario wants on, and five were sparks at the plug of the servos and the main plug that goes in under
  voltage: repaired in December.

Of the board as it is now these were played, on 1 January 2027, and nothing else:

| | |
|---|---|
| `nihilo sim` | all 11 scenarios pass, 66 promises. Pressed, the line of the stop keeps 0.08 V at most, with wires 2 and 3 pinched together |
| `nihilo redteam`, a wire on the wrong contact | 76 of 171 attacks: all at the button's plug (48), at contact 3 of the bus (14) and at contact 2 of the servos' plug (14). None fails |
| `nihilo redteam`, sparks of 8 kV at a board at rest | 12: contacts 1, 3 and 4 of the button's plug, contact 3 of the bus and the two data contacts of the USB plug. None does harm |
| `nihilo faults --rounds 1`, each part of the stop's line broken once, just before the first press | 69 different circuits, in a copy of `hw/main.nhl` with one short story in which the button is pressed twice. In 68 every promise of `safety` holds. In the last one the 5 V of the board are shorted: their converter gives 3.5 A, its sheet allows 3 A, and what follows was not played to its end |
| `nihilo fab --draft --effort 4` | 90 x 60 mm, 167 parts, no connection missing, 230 USD for one of five; 97 USD of it are the button and 87 USD the three servos |
| `nihilo check` of the whole arm | nothing that could hold the joints on in spite of the button, and nobody can tell (J024), as before |

A run with the bodies of the arm is the matter of `examples/arm6` as a whole.

## Who is who

| Joint | What | Address | Range | Fastest on the way |
|---|---|---|---|---|
| 1 base | brushless joint, docs/JOINT.md | CAN node 1 | ±170° | 2 rad/s |
| 2 shoulder | the same | CAN node 2 | ±100° | 2 rad/s |
| 3 elbow | the same | CAN node 3 | ±100° | 2 rad/s |
| 4 wrist | STS3215, 12 V | servo 4 | ±90° | 1.2 rad/s |
| 5 wrist | the same | servo 5 | ±80° | 1.2 rad/s |
| 6 wrist | the same | servo 6 | ±150° | 1.2 rad/s |

A servo stands at 0° at step 2048. The ranges are those of the table `ARM` in `fw/hub.c`; the links
have to allow them.

## On the buses

500 times a second each joint on CAN gets a command, `0x100` + node, and answers with `0x180` + node.
Every 10 ms the servos are told their goals in one packet, and asked in another one 2 ms later. Who
has not answered for 34 ms is lost. A stop is one frame with identifier `0x000` to all joints. The frames stand in docs/JOINT.md.

The servos get a third of their torque (register 48: 330), an estimate of what keeps three blocked
ones at about 1 A each, for a 12 V supply of 3 A.

## Starting and stopping

0. **Press the button and let it go, after each power-up.** Nobody gets a supply before that: a stop that never opens would
   look like one that nobody presses. The lamp blinks fast until then.
   Once for each joint on CAN, while it can turn freely by a turn of its rotor: `do 2 2 0` calibrates joint 2, some 5 s. Then
   `calibration: joint 2 is done` comes, or `... has not finished` with the fault. `off`, `clear` and the button end it.
1. Power on, stop released: everything is off. The joints on CAN do not know their place after
   power-up; `here A B C` tells it to them, in degrees.
2. `start` holds the arm where it is. It is refused, with the joint and the reason, as long as one is
   silent, out of its range, has a fault or does not know its place.
   `start 1` holds only joint 1, and `start 1 3` two of them: the others stay off and need not be there. For a first test on
   a bench. `go` still takes six numbers and does not look at those of the others.
3. `go A B C D E F` moves all six so that they arrive together; `there` follows. After power-up they go with a tenth of the speeds in
   the table above: `speed 100` allows all of it, from the next `go` on.
   **A computer that dies stops nothing by itself**: the arm goes on to its last goal and is held there. A program should write
   `watch 500` before its first `go` and then a line, such as `where`, at least every half second: without one the arm comes to rest.
4. The emergency stop cuts 24 V and 12 V without the hub: that is up to the board. The hub sees the
   line, sends the stop once and says `stopped: the stop is pressed`. **Without power the arm sinks, and
   nobody may stand or reach below it.** Its hand comes down with 0.25 to 0.6 m/s, and with 4 m/s if its relays fail (`../README.md`).
   The button is named in every state: `stop: pressed` while the arm was not on, and `stop: released`.
5. If a joint falls silent, is held or reports a fault, the others come to rest and are held, and
   `stopped: ...` says which one it was. A joint on CAN that falls 2° behind at once is waited for, 0.1 s long: let go before that,
   the arm goes on; after that it counts as held. So nothing that held a joint lets a wound-up spring go: in the test, with
   a wheel instead of an arm, no joint got faster than 1.6 rad/s after 30, 70 or 90 ms, where it had been 3.8. The elbow
   presses with 3 Nm at most, the other two with 8 Nm.
   A joint that has not come within 3° of its goal 0.3 s after its time counts as held, too, a servo of the wrist as well: `there` means
   there.
   **Stopped is not let go.** Every joint that something stands in the way of stops pressing, but the arm stays held, and a joint gives
   way only when somebody pushes it by more than 2° against a spring of 120 Nm/rad, some 4 Nm: 35 N at 120 mm from its axis, less further
   out. The servos give way after 3°. Whoever is still caught gets free with the button or `off`, and **both let the arm sink**: hold it first.
   **The hub knows what the arm weighs**, from the table `HUB_LINKS` in `fw/hub.c`, and each joint bears its share ahead of its spring. An arm with other
   links, or with something in its hand that stays there, needs other numbers: what is not in the table hangs on the springs as before, 1° for each
   2 Nm, and sinks by that once when the arm stops because something held it. With `start 1` and the like nothing is added.
6. After any stop only `clear`, then `start`, move it again; releasing the button does not. **`clear` does not let go**: an arm
   that is held stays held until `start` or `off`, and **`off` lets it sink**. A joint that had let go by itself comes back with
   `start`, where it is by then.
7. After the button or a loss of power the joints on CAN have forgotten their place: `where` says `?` for them. Lift the arm into a
   pose that you know, then `clear`, `here A B C`, `start`. By eye is enough: `here` has to be right within 12°, half a turn of a rotor.

`fw/hub.h` lists all lines.

## The board

| Plug | What | Contacts |
|---|---|---|
| `supply` | XT30, 24 V in | + and - |
| `joints`, `joints2`, `joints3` | XT30, 24 V out, one for each joint | + and - |
| `bus` | JST GH, to the first joint | CANH, CANL, stop, ground |
| `stop` | JST XH, the button `estop` | 1 and 2 the first contact that opens, 3 and 4 the second one |
| `j4`, `j5`, `j6` | Molex SPOX, one servo each | signal, 12 V, ground |
| `usb` | USB-C, text; no power is taken from it | |

An STM32G474: its smaller sister has a single CAN, on the pins of its USB. The hub is one end of the CAN bus, with its
resistor on the board; the last joint is the other.

**The button of the stop needs two contacts that open when it is pressed**, and four wires, two of each contact. The one in the parts list has them.

| `stop` | |
|---|---|
| 1 and 2 | the first contact: 5 V go out at 1, and come back at 2 into the line to the joints |
| 3 and 4 | the second one: only while it joins 3 to 4 does the board give 1 its 5 V |

Each of them ends the line by itself. So it still ends with one contact that has welded, with solder between two neighbouring pins of the plug, and with any two of
the four wires pinched together (scenarios `first-welded`, `second-welded` and `pinched`). A bridge from 3 to 4 in place of a second contact takes that away. **Nothing
tells that one of the two has failed.** That is for you to try, now and every few months: pull the plug of the button, press it, and measure at the plug from 1 to 2
and from 3 to 4. Both are open, or the button or its cable is done for. Let go, both are closed.

The line has about 4.3 V with no joint, 4.2 V with three and 4.1 V with six, while the button is not pressed: a joint
loads it with 10 kohm. Pressed, or with its cable off, the line falls, and three
things follow without the controller: each joint takes the gates of its motor away, the switch at the input takes 24 V
from the joints, and with that 12 V go away from the servos, whose converter hangs behind the same switch: not at once, for capacitors
feed it on. How long the wrist still pushes in the whole arm nobody has computed. The firmware
cannot hold the switch closed, it can only open it: 24 V need the line and a program that runs. The hub keeps its own
supply and says what happened.

A monitor measures what flows behind the switch and opens it within some 0.2 ms, without the program once that has set it up at the start: above 8 A while the
capacitors behind it fill, above 20 A afterwards. The hub says `power: short circuit behind the switch: clear` and does not try again
by itself. A supply that jumps up by some volts at once, such as a battery that is plugged in under voltage, fills the capacitors with as
much current and is called a short as well. After each opening the voltage behind the switch has to fall. Where it does not within 3 s, a transistor has died with a short:
`power: the switch does not open: pull the plug`, and it is never told to close again. `power` gives the voltages of the
supply, of the joints and of the servos.

The lamp blinks as long as the program lives: a short flash each second while the arm is off, a short gap while it is held,
five times a second when somebody has to do something.

A wire of the servos that touches ground takes their 12 V away, and the program then switches their converter off, after 50 ms: by itself that would go on
with 3.3 A on average, and its sheet allows 3 A. `power: short circuit at the servos: clear`, and the big joints hold the arm where it is.

`safety` in `hw/main.nhl` says what the button has to do with any firmware, and `nihilo redteam "mad in stops"` tries 57 that
hold the pins high, low, open or against each other. It does not try firmware that talks to the monitor. With the board as it is now that has not been run.

**What still goes wrong.** If the switch transistor fails shorted while the arm moves, the button no longer takes 24 V away; the
hub says so 3 s after the button was pressed. The joints still let go by the line, but the servos keep their 12 V, and the hub can
do no more than tell them to go loose. The two contacts of the button help nothing against that, for there is one switch and one line behind them. Nor do they
help where something else feeds the line: 24 V or 5 V that touch wire 2 of the button or contact 3 of the bus hold it, whatever the button does. Nor where two things have gone
wrong at once, such as a welded contact that nobody has found and then a pinched cable. This is a stop for a small arm on a table, not a safety function of any standard.

## Cables

- **The supply**: 24 V, 10 A, XT30, copper of 1.3 mm² (AWG 16) or 1.5 mm². The fuse on the board breaks 300 A at 24 V and no more: a battery that gives more
  in a short needs a fuse of its own at its terminals.
- **To the joints**: a cable of its own for each, XT30 at both ends, with 1.3 mm² (AWG 16) for plus and for minus, the first two at most 0.5 m
  and that to the elbow 0.7 m. The hub's fuse of 15 A protects that copper, so the cables need no fuse of their own; thinner ones would. Never put a
  joint on a supply directly: nothing would protect its cable.
- **Minus first.** Ground also runs through contact 4 of the thin bus cable. If the minus of a joint is loose in its XT30, the current
  of its motor looks for that way. The joint's board has 220 ohm in it (docs/JOINT.md, "The board"), so the joint gets too little supply and lets
  go. Pull on each wire before you use it.
- **The bus** goes from joint to joint, `CANH` and `CANL` twisted. The resistor of 120 ohm at its far end is switched on in the last joint
  only.
- **24 V on a wire of the servos** the hub is built to outlive. Whether the servos do nobody can say, for their maker publishes no limit:
  look at each of them afterwards.
- **One source for the line of the stop.** The hub feeds it with 5 V, and other boards may do the same, such as one with a computer for the robot. Two on one cable hold it
  high for each other: the button would stop nothing. Only one of them on contact 3 of the bus.

## First switch-on

Nobody has built it yet; these are the values of the simulation.

1. Without joints and servos, from a supply set to 24 V and 0.5 A. Pads: 3.3 V at `tlevel` against `tgnd`, 5 V at V5. If not, pull the plug.
2. The program goes in through SWDIO, SWCLK, NRST, `tlevel` and `tgnd`. Or through USB: hold the pad `tboot` to `tlevel`
   while the supply comes on, and the loader of the chip appears at the computer as `0483:df11`.
3. The lamp blinks fast. Press the button and let it go: now it flashes once a second, and `power` says about 24, 24 and 11.9.
4. Press the button: joints and servos go to 0 within some seconds. A voltage that stays is a fault of the board. Then each of its two contacts by itself, as above.
5. Before the first servo put a loose lead into its header: black is ground, red 12 V, and the third is the signal.
6. Give each joint on CAN its number with one joint at a time on the bus: all leave the factory as number 1.
7. **The servos leave the factory as number 1, too**, and three with one number talk over each other. Plug in one alone, in any of the
   three headers, and write `servo 4`; then the next one alone and `servo 5`, and the third with `servo 6`. Each is answered by `ok` within
   0.1 s. The hub refuses when it hears two different numbers; two with the *same* number may answer as one, and it cannot tell.
8. Before the forks are screwed on: turn the shaft of servo 4 by hand to where the wrist shall be at 0° and write `middle 4`; the same for
   5 and 6. The fork sits on 25 teeth, 14.4° apart: this takes the up to 7° that are left. The servo keeps both without a supply.
