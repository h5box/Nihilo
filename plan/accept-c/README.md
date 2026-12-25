# Machine C, the arm with six joints, tried by somebody who has not built it

25 December 2026, `examples/arm6` of ba4884cd0. The tester had the README of the machine, the program, MuJoCo, OpenCASCADE and the makers' pages, and nothing from those who built it. The work goes on: this is what is written
down so far, and the report below it is the tester's own text. `mine/`, `dl/`, `work/` are places in the tester's directory; what others can use of it comes here when it is done.

## What follows from it

| | what is decided | whose | by |
|---|---|---|---|
| H1 | The first screen of the page says that the arm falls when it is stopped, how fast (4 m/s, 4 J at the last disc) and what not to have below it. `safe` says what happens and not `damp`. The program says so by itself where a promise of damping hangs on the supply that the stop takes away (J027) | ~~page: `dynamics`~~; rule: `machine`; brake before ENABLE goes: `joint` | ninth, tenth |
| H2 | A joint that is held is waited for; the elbow presses with no more than 3 Nm; no joint of this arm turns faster than 2.2 rad/s, also after it was let go, and that is a promise in the scenario `blocked` | hub: `arm`; limits, scenario: `dynamics`; `speed_max`: `joint` | tenth |
| ~~W1~~ | The stand is cut so that the shoulder reaches its range, or the range is what the bodies allow | `dynamics` | ninth |
| W1 | `solids` turns every joint through its range by itself and names the first angle at which two bodies meet | `solids` | tenth |
| ~~W2, W4~~ | `do N 4 0` once for each joint; `ratio -15` and its firmware; the comparison with MuJoCo again | `dynamics` | ninth |
| W3 | An order that can be followed with one joint on the bench; the hub names the button in every state | page: `dynamics`; hub: `arm` | tenth |
| W5, ~~W6~~ | The cables of the servos are parts of the machine; ~~the thermistor of the motor stands on both lists~~ | `dynamics`, `joint` | tenth |
| ~~F1..F3, F6..F8~~ | The page | `dynamics` | ninth, else tenth |
| F4, F5 | The hub's page | `arm` | ninth |

## The report

## Could hurt somebody

### H1. The stop lets the arm drop at up to 4 m/s onto the table; nothing brakes it, though the source promises `safe damp`
My model (`mine/dampfall.py`): pressed at the page's own moment (shoulder at 9 deg, 0.86 rad/s) the last disc meets the table after 0.51 s with 11.4 rad/s, 4.05 m/s,
4.1 J in the moving masses; let go at rest 5 deg beside upright: 4.0 m/s, 4.0 J after 0.82 s; let go stretched out level: 2.4 m/s after 0.17 s. The driven arm does 0.7 m/s.
A hand between disc and table: ISO/TS 15066 allows 280 N for a moment and gives 75 N/mm for the back of a hand, that is 0.5 J. This is eight times as much.
The page warns ("It falls when it is stopped"), but gives an angle after 0.4 s and neither speed nor energy, and `safe damp` in `hw/main.nhl` means "slowed by the shorted motor"
(`nihilo explain language`). That is not what happens: the line takes ENABLE from the gate driver, all six gates go off, the motor turns freely.
What I would do: let the line, and a missing supply, short the three phases: a relay whose contacts close without current, or the three lower gates from a stored charge.
Same model with shorted phases (2.2 Nm s/rad at the joint): 0.32 m/s and 0.02 J at the table, 2 s to get there. That is the difference between a stop and a trap.

### H2. A joint that was held jumps when it is let go: up to twice its limit and more
My model with the hub's gains (`mine/letgo.py`): the elbow on the page's way, held for 70 ms, then free: 3.1 rad/s; held for 109 ms, just before the hub gives up: 4.4 rad/s; the base held at
full speed for 55 ms: 5.2 rad/s. The source limits all three to 2.2 rad/s, the hub to 2. The hub lets the goal run on while the joint stands, the spring of 120 Nm/rad fills up to 8 Nm,
and on the joint's own board the limit is `speed_max = 20` rad/s (`examples/joint24/fw/main.c`), nine times that of the arm.
What I would do: `speed_max` 2.2 rad/s for this arm; let the way wait for a joint that is more than 1-2 degrees behind; 2-3 Nm as the most for the elbow, which needs 0.41 to hold itself, not 8.

## Would not work

### W1. The shoulder cannot pass 61 degrees: the elbow's drive runs into the Stand
`examples/arm6/build/solids/machine.step` (written by `nihilo -C examples/arm6 solids`), the exact solids cut with each other by OpenCASCADE (`mine/exact.py`):
60 deg: 0.26 mm of air; 62 deg: they overlap; 69 deg: 16 mm3 of Housing and 16 mm3 of BackPlate inside the Stand; 76 deg still; 77 deg free again. The same at -69.
Why: the elbow's drive has a radius of 55 mm at 120 mm from the shoulder axis, so it needs everything within 65 mm; the two side plates of the Stand
reach out to 66.5 mm (corner at y = +-62, 98 mm above its foot). Range in the source, in hub.c and on the page: +-100 deg.
So "stretched out" (90 deg) is never reached, and `go 0 90 0 0 0 0` presses the drive with 8 Nm / 0.066 m = 120 N onto a printed corner until the hub calls it held. A falling arm hits it too.
`check` and `solids` say nothing of it; the page says "Nothing keeps the links from running into each other" and means the elbow and the wrist.
What I would do: cut the slanted edge of the two side plates 4 mm lower, and let `solids` or `check` turn every joint through its range.

### W2. `here 0 0 0` does not set the axes to 0 ("The first time", step 6)
`nihilo explain firmware/foc`, joint.h: "The joint is at about `position`: right within half a turn of the rotor, for the encoder on the rotor knows the rest", against a zero that is kept in the joint
and that only action 4 ("the joint is at 0 now", JOINT.md) sets. The page never tells to do that. The magnet is glued at any angle, so on a real arm that stands upright `where` says anything between
-12 and +12 degrees after `here 0 0 0`, each joint its own, and `go 0 0 0 0 0 0` leans it by that much. In the simulation every rotor happens to have its zero at 0.
What I would do: one line more in step 6: upright, `do 1 4 0`, `do 2 4 0`, `do 3 4 0` once, then `here 0 0 0` after each power-up.

### W3. "The first time" cannot be followed with one joint on the bench (steps 2 to 4)
Step 4 wants the button pressed "while a motor turns" and the hub to say `stopped: the stop is pressed`. A motor turns by `start` and `go`, and `start` is refused unless all six joints answer
(`cannot_start()` in `hub/fw/hub.c`: "joint 2 says nothing"); the only other motion, the calibration, runs while the hub counts as off, and off it says nothing when the button is pressed
(`hub_tick()`: only if `state != JOINT_GROUP_OFF`).
What I would do: tell to connect all three drives and the three servos on the bench for step 4; let the hub report the button in every state.

### W4. The gear turns the other way round than the source says
16 rollers stand in the housing, each disc has 15 lobes (`mine/lobes.py` counts them in machine.step), the pins take off: output = -1/15 of the crank. `nihilo explain gear/reducer`: "output turns the other way round",
and `nihilo explain language`: "`ratio -15` ... as behind a cycloidal gear whose ring stands still". The arm's source says `ratio 15` three times, the firmware `.ratio = 15` without its `.reversed`.
So base, shoulder and elbow of a real arm go the opposite way of every scenario here, or the right way if the motor's wires happen to be crossed. Step 6 lets the builder find that out ("the signs as well"),
but no page says what to do then.
What I would do: `ratio -15`, `.reversed = true`, and in step 6: "wrong sign: swap two wires of that motor and calibrate again".

### W5. The three servos hang on cables that no list has
`machine.md`, the README and `hw/main.nhl` know six cables, p1-p3 and b1-b3. The servos plug into `j4`, `j5`, `j6` of the hub, which lies on the table; their way goes over base, shoulder and elbow:
by hand (loops of 62 mm radius round the base for +-170 deg, 60 mm round the shoulder) about 0.7, 0.8 and 0.85 m, three wires each, 12 V and 1 Mbit/s on them. The leads that come with such a servo are a fraction of that.
What I would do: put them into the machine as cables with length and gauge, so that `machine.md` counts them, or one bus from servo to servo.

### W6. A motor as it comes does not run: the board wants a thermistor that nobody tells to buy
`examples/joint24/hw/main.nhl`: "The thermistor on the motor comes in by two wires. One that is cut reads as very cold ... the firmware knows both", and `celsius()` in `fw/main.c` gives -273 for an open input: fault 8, "thermometer".
The maker's page of the mj5208 lists no sensor (https://mjbots.com/products/mj5208), and neither the README's "What to buy" nor `machine.md` nor JOINT.md's "First switch-on" says that 10 kohm (B 3988) have to be glued to the motor.
What I would do: a line on both lists and one in step 2 of "The first time".

## False statements

F1. README, "The first time", 2: "`NUMBER` 1, 2, 3 in `examples/joint24/hw/main.nhl`". There is no NUMBER in that file (`grep -rn NUMBER examples`): it stands in `examples/arm6/hw/main.nhl` and `examples/joint24/fw/main.c`.
    JOINT.md tells another way ("Number the joints one at a time": parameter 1 over the bus, action 5), hub/README.md a third ("Give each joint its number with one joint at a time on the bus"). One of them should be the way.
F2. README, "What it bears": "The motor of a drive gives 3.7 Nm for long ... That leaves about 0.24 kg at the last disc for long". 3.7 Nm are 10 A x 0.0273 Nm/A x 15 x 0.90. This arm's gears are 0.78 everywhere else on the page
    and in the source: (10 x 0.0273 - 0.0129) x 15 x 0.78 = 3.04 Nm. Minus the 2.93 Nm that the arm needs for itself that lifts 0.03 kg at 0.36 m, not 0.24 kg. Only to hold still, where friction helps, 0.24 kg are fine.
F3. README, "What to buy": the table charges twice. `nihilo -C examples/arm6/hub check`: 204.62 USD; the same hub without the three servos and the button: 20.40 USD. So the 205 USD contain the servos (87.30) and the button (96.92),
    which stand below once more, one with "29 USD each", the other without a price. The 103 USD of a joint contain its motor: 29.34 USD without it. Whoever adds the table up pays 309 USD too much.
F4. hub/README.md: "the board has never been routed". README: "`nihilo fab --draft` lays out both with every connection". One of them is old.
F5. hub/README.md: "1.5 mm2 for plus and for minus ... thinner ones would [need a fuse]"; README and source: 1.3 mm2 (gauge 16, 1.31 mm2). The fuse of 15 A does protect 1.31 mm2; the sentence is wrong, not the cable.
F6. README: "the blow that stops the rotor was three times as strong for a moment". `nihilo explain status`: "The force of a blow depends on the step", "A stop is as good as rigid ... so the force of a blow is not the real one". By hand:
    the rotor has 0.0073 J at the 1.08 rad/s of that scenario; with the stiffness that `solids` gives the discs (8 Nm turn them by 0.04 deg) the peak is 13 Nm, with the 320 Nm/rad measured on a printed one (`explain gear/reducer`) 2 Nm;
    at 2 rad/s 24 and 4 Nm. `solids` says the discs hold 2.9 x 8 = 23 Nm.
F7. README names the elbow as the one joint for which hub.c allows more than the arm. It allows more for three others, too: nod 100 for 90, aside 100 for 80, roll 170 for 150 degrees. Turned in the exact solids, `WristTurn` meets the servo of the
    wrist from 85 deg aside on and `WristNod` the servo of the forearm from 93 deg on (`mine/collide2.py`); `go 0 0 0 0 95 0` is taken.
F8. `hw/main.nhl` of the arm: "Computing one takes ten to thirty minutes" against 8 minutes in the README; `examples/joint24/hw/main.nhl`: "10 A at stall ..., 2.6 Nm at the joint" against 4.1 Nm in the scenario above it and in JOINT.md.
