# A brushless joint

What every brushless joint needs, as packages without parts: portable C that runs on the chip as
on the computer that tests it.

| package | what it holds |
|---|---|
| `firmware/foc` | `foc.h`: transforms, modulation, current loop, filter of the encoder. `joint.h`: the joint around it, with limits, faults, reactions and calibration |
| `firmware/joint-can` | `joint_can.h`: the frames, for both ends of the bus. `joint_node.h`: the joint as a node, with its parameters and what it keeps in flash |
| `firmware/motion` | `motion.h`: ways of joints within limits of speed, acceleration and jerk, several that arrive together |
| `firmware/joint-group` | `joint_group.h`: the other end of the bus, up to eight joints as one arm |
| `firmware/joint-buses` | `joint_buses.h`: up to three such groups on a bus each, that obey at the same moment. `joint_beat.h`: one time for two chips, by a wire |
| `firmware/arm-weight` | `arm_weight.h`: the torque with which each joint bears what hangs on it, from masses and angles, for `feed` of the group |
| `firmware/bus-loader` | `bus_loader.h`: new firmware for a board over its CAN bus, `bus_update.h`: the hub's half |
| `motor/brushless` | motors for the harness of a device: the mjbots mj5208, with friction, cogging, saturation, heat and the thermistor beside it |
| `gear/reducer` | gears between two shafts: a printed cycloidal gear 15:1 with the efficiency, stiffness and backlash that were measured on one |

The firmware of a board calls it in two places. The interrupt that comes when the three currents
have been converted fills a `joint_sense`, calls `joint_step()`, writes duties and enable of the
`joint_drive` and then calls `joint_rest()`, which does what can wait. The main loop brings temperatures and commands: `joint_temperatures()`,
`joint_order()`, `joint_reference()`, `joint_calibrate()`, `joint_clear()`.

## What it expects of a board

- Three shunts below the low sides, sampled in the middle of the time for which all low sides are on;
  a duty takes effect `delay` periods later and stays for one: half a period with `hal_motor.h`. The voltage
  is therefore centred `delay` + 1/2 periods behind the sample, and the loop turns it on by as much.
- `amps` positive out of the bridge into the motor. Their zero is measured whenever the joint is off.
- An encoder that is absolute within a turn of the rotor. `encoder_ok` is false when the parity is
  wrong or the encoder reports a fault. A wire that is cut must not look like a valid angle: with a
  pull-up on the data line all bits are 1, which the AS5047P would call an error.
- `tripped` from the gate driver, which has to switch off by itself. A phase that touches ground
  carries its current past the shunts below the low sides: only a driver that watches the voltage across
  the high side can see it.

- `asleep` when something other than the firmware has taken the gate driver's enable away, such as the
  line of an emergency stop: the joint is then `STOPPED`, and does nothing when it wakes up until it is told to.
- `unguarded` when an emergency stop has not come through on every way that it has: the joint is then `UNGUARDED`, 15, and
  stays off until a stop has shown that both work again.

## How it behaves

**Command.** `torque = kp (position - p) + kd (speed - v) + torque`, at the joint, within `limit`. A
stiffness needs a reference first: the encoder on the rotor does not know which turn of the gear it
is in. `joint_reference(j, about, zero)` takes a position that is right within half a turn of the
rotor. A lost encoder loses the reference as well. An encoder behind the gear can say it instead of somebody: "On the bus".

**Current loop.** Zero of the controller on the pole of the motor, gain 1 / (1 + sqrt `delay`)^2 per period.
What the current does then does not depend on the motor, foc.h has the formula: at 20 kHz and with a delay of half
a period it is within 5 % after five periods, 0.25 ms, and does not overshoot. Resistance and inductance come from
the calibration.

**Limits.** Current: `amps_max`, less when board or winding get warm. The winding is calculated for
each phase alone, since a rotor that stands may heat one of them alone. Speed: no torque in the
direction of the motion above `speed_max`. Position: no torque that leads out of the range. Supply:
above `volts_soft` the joint gives back less and less and burns what comes in the winding; within
the last volt above `volts_min` it draws less.

On a supply that takes nothing back, which is every ordinary one and a battery that is nearly full, the joint of `examples/joint24`
therefore brakes with some 2 Nm and not with 8: the 30 W that 20 A burn in winding, transistors and shunts are all that it gets rid of.
From 20 rad/s an arm of 0.1 kg m² then comes to rest after 0.85 s and 11 rad, not after 0.33 s and 3.3 rad.

**Faults** stay until `joint_clear()`, but not over a loss of the supply or a reset, not even that of an emergency stop. A command with
torque or speed alone is obeyed at once after that; only one with a stiffness waits for a reference. So a hub commands a joint that fell
silent only after somebody has started it again, as `joint-group` does.

Silence is `patience_s` without a command, 0.1 s in `examples/joint24`. Until then the joint goes on with the last one, in the simulation
by 1.67 rad on its way to 20 rad/s. Whoever sends every 2 ms can write 0.02 into parameter 7, `patience`.

After `JOINT_SILENCE` the joint does what `silent` says, after the
others what `failed` says: `COAST`, `DAMP`, `HOLD` or `BRAKE`. Without a valid angle `DAMP` and `HOLD` become
`BRAKE`, the short through the low sides. The short of a fast motor drives more current than the bridge bears, and
each time the bridge lets go of it, that current runs into the supply. So after the first time the short waits as long as
the supply is above `volts_soft`: into a supply that takes nothing back a fast motor then turns freely, held by friction alone.
When the bridge itself is in doubt, all transistors stay off; that is watched while a joint damps or holds after another
fault, too.

**Calibration** needs a rotor that can turn freely by a little more than two turns and takes five
seconds. It finds resistance, inductance, pole pairs, direction and angle of the encoder, and the
error of a magnet that sits beside the axis. It also finds what each leg loses of its pulse: that is the dead
time and what gate driver and transistors take to switch, which no setting of the timer tells.
Relay contacts in two of the three wires count as resistance: with 0.1 ohm in each it finds 0.126 ohm, two thirds of `u + v w / (v + w)`,
0.127. A phase is open (fault 12) when more than 0.4 of the current goes sideways: a wire that is off gives 0.58, a contact of 0.1 ohm 0.29.

## On the bus

CAN FD with standard identifiers, made for 1 Mbit/s and 5 Mbit/s in the fast part. Numbers are
little-endian, units SI, positions in rad at the joint. The identifier is a kind plus the number of the
node, 1 to 127; of two frames the one with the lower identifier goes first.

| identifier | from | bytes | |
|---|---|---|---|
| `0x000`, or plus node | anybody | 0 | stop: all nodes, or this one, react as to silence, fault `STOPPED`. No answer |
| `0x080` | hub | 2 | beat: counter, version. The held commands with this counter count from now on. No answer |
| `0x100` + node | hub | 16 | command |
| `0x180` + node | node | 16 | answer to each command; also once unasked when a fault comes |
| `0x200` + node | hub | 8 | request |
| `0x280` + node | node | 8 or 48 | reply |

**Command**

| byte | type | |
|---|---|---|
| 0 | 4 + 4 bits | low: 0 off, 1 move, 2 the same but held until the beat with this counter; high: counter. A command with the counter of the one before is answered but counts as silence: so a computer that hangs while its controller repeats itself stops the joint |
| 1 | u8 | version of the protocol, 1 |
| 2 | i32 | position, urad |
| 6 | i16 | speed, 0.01 rad/s |
| 8 | i16 | torque, 0.01 Nm |
| 10 | u16 | limit of the torque, 0.01 Nm |
| 12 | u16 | kp, 0.1 Nm/rad |
| 14 | u16 | kd, 0.01 Nm s/rad |

**Answer**

| byte | type | |
|---|---|---|
| 0 | 4 + 4 bits | low: 0 off, 1 running, 2 calibrating, 3 fault; high: counter of the command |
| 1 | u8 | fault, see below |
| 2 | i32 | position, urad |
| 6 | i16 | speed, 0.01 rad/s |
| 8 | i16 | torque of the magnets times the ratio, 0.01 Nm |
| 10 | u16 | supply, 0.01 V |
| 12 | i8 | winding, calculated, C |
| 13 | i8 | board, C |
| 14 | bits | 0 referenced, 1 calibrated, 2 gives less than full current because of heat, 3 last command refused |
| 15 | u8 | version, 1 |

**Request**: operation (u8), a tag that comes back (u8), index (u16), value (32 bits). The reply begins with
the same four bytes, with `0x80` added to the operation where it was refused; the value then says why: 1 unknown, 2 read
only, 3 out of range or not fitting to the other parameters, 4 not now.

| operation | |
|---|---|
| 1 read, 2 write | a parameter by its index; the reply has its value. Written only while the joint is off |
| 3 describe | reply of 48 bytes: from byte 4 type (0 `f32`, 1 `u32`), writable, two of 0, lowest and highest value (`f32`), unit (8 letters), name (24 letters), filled up with 0. A program that asks for the indices 1 to 99 learns all there is |
| 4 do | index 1 clear a fault, 2 calibrate, 3 reference: the joint is at about `value`, 4 the joint is at 0 now, 5 save, 6 take the calibration that was written |

A calibration can be read, kept elsewhere and given back, to a new board on the old motor for instance: write the
parameters 64 to 69, which until then only wait, and take them with action 6. It is refused unless all of them make
sense together with the configuration, and saves them. Reading tells the calibration in use. What the calibration
found of a magnet beside the axis is not among them.

Written parameters are lost with the supply unless they are saved. A calibration and a new zero save themselves.
With `wakes_at_rest` the joint takes the position `rest` as its reference when it gets its supply: only for a
machine that cannot move without it by more than half a turn of a rotor.

An encoder behind the gear, absolute within a turn of the joint, makes `wakes_at_rest` and action 3 needless: whoever has one on the board calls
`joint_node_output()` with its reading a hundred times a second. Parameter 28, `output_encoder`, says that there is one: 1 counts up with the joint, 2 down.
Action 4, "the joint is at 0 now", keeps its reading too, as parameter 29, `output_zero`, in turns; until then it counts for nothing, so a motor can be
calibrated on the bench without it. From then on a joint that gets its supply knows its place 40 ms after that encoder has woken up, without moving: the encoder behind the gear says
which turn the rotor is in, the one on the rotor the rest. The range, parameters 5 and 6, may not be wider than one turn, or the joint waits for action 3 as before.

- It says nothing for 0.1 s, because a wire is off or its magnet is gone: fault 16. The joint does what `failed` says and forgets its place. After `clear` it is the same again
  until the cause is gone; then the place comes back by itself.
- The two are a quarter of a turn of the rotor apart or more, for 30 ms: fault 16 as well. At 15:1 that is 6 degrees of the joint, so encoder, play and what the load bends have
  to stay below that together. A sensor that counts the wrong way is found at once, or where the joint wakes up near 0 or a place at which both fit, after 3 degrees of movement.
- **What nobody sees:** a magnet that has slipped behind the gear by nearly a whole turn of the rotor, 24 degrees at 15:1, or a multiple of it, while the supply was off. The joint then
  believes to be one such turn beside its place. Glue it, and look at the arm after work on it.

`examples/joint24` has a plug for such an encoder, and `examples/joint24/behind` is one, an MT6701 on a board of 28 x 26 mm. The scenario `turned-while-off` turns the joint by four turns of its
rotor while nothing has a supply, asks for a torque afterwards, and then cuts the wire.

| fault | | fault | |
|---|---|---|---|
| 1 | too much current, or the gate driver | 9 | silence |
| 2 | shunts do not add up | 10 | stopped |
| 3 | supply too high | 11 | calibration: current without voltage |
| 4 | supply too low | 12 | calibration: a phase is open |
| 5 | encoder | 13 | calibration: the rotor does not follow |
| 6 | angle does not fit to the induced voltage | 14 | calibration: other pole pairs |
| 7 | too hot | 15 | one of two ways to stop does not work, or a relay of the brake; parameter 27 at 1: it fell when it was let go |
| 8 | thermometer | 16 | an encoder behind the gear says nothing, or another place than the one on the rotor |

## Several joints as one arm

`firmware/joint-group` sends every joint its place, speed and torque in each tick, 500 times a second for six joints:
at 1 and
5 Mbit/s a frame of 16 bytes takes up to 70 us, so that the twelve of a tick fill 40 % of the bus. At 80 % load one bus
reaches eight joints 700 times a second: a machine with more of them, or a faster beat, takes more buses, as below. A goal for all of them may come at any time. `pace`, from 0 to 1, slows down what the
next goals begin.

Each joint puts its transceiver and the clamps at both of its plugs on the two lines, and the level falls more slowly when a dominant bit ends. By hand, for the program
moves whole frames and sees no edges: a bit of 200 ns is read four fifths into it, at 160 ns. By its datasheet (TI SLLSFS8A, 5 Mbit/s, 60 ohm, 100 pF) the
TCAN3414 may report the end of a dominant bit 70 ns late, which leaves 90. A joint adds up to 65 pF between the lines: 20 pF and half of 40 pF of the transceiver, half of 2 x 25 pF of the clamps, whose
maker gives only the typical value. A hub and eight joints are 585 pF at 60 ohm, and from 3 V down to the 0.5 V of the receiver that takes 63 ns. So 5 Mbit/s hold with
eight joints, with 27 ns to spare for clocks and for echoes of the cable, which nobody has worked out; with twelve and more nothing is left, so take 2 Mbit/s or a second bus there. Look at the bus with an oscilloscope before you trust it.

| what happens | what the group does |
|---|---|
| a joint does not answer for `missing` ticks | that one gets `0x000` + node until all start again, so that it reacts as to silence and does not jump if it comes back; the others come to rest within their limits and are held |
| a joint has a fault or does not follow commands | the others come to rest and are held; its fault stands in `answer` |
| a joint falls `give` further behind than it usually does | all stop for it, and go on when it follows again: whoever lets it go lets no wound-up spring go. After 0.1 s it counts as astray |
| a joint is further than `astray` from where it should be, or `arrives` beside its goal 0.3 s after its time | all come to rest; that one and every other that is pushed away are held where they are and do not press on |
| the computer says nothing for `patience_s` | all come to rest and are held |
| `joint_group_drop()` | one frame, `0x000`, to all |

After any of these nothing moves until `joint_group_clear()` and `joint_group_start()`. Joints that are held stay held in
between, for an arm that lets go falls; `joint_group_release()` lets go. One that is pushed `give` further away than its load
does stays where it is pushed. It starts only if
every joint answers, is calibrated and referenced, and is within its range; `joint_group_start_some()` asks that only
of the joints that it names, and leaves the others off. `cargo test -p nihilo-native --test group`
does all of it with six simulated motors.

A joint measures its motor only while nobody tells it to be off, and that is what the group tells it in every tick: `joint_group_calibrate()`
starts it, and until it has ended the group only asks how it is, by a move with the counter of the command before.

A member without a node is a joint on another bus, such as a servo in the wrist. It moves in step with the others
and stops with them: the board drives it by `order` after each tick and says with `joint_group_heard()` how it is.
`missing` counts for all of them, so it has to be longer than the slowest takes to answer.

## More joints than one bus can bear

`firmware/joint-buses` runs a `joint-group` on each of up to three buses. Its joints get held commands: each one answers at once and waits, and a frame
that goes out on all buses at the same moment, the beat, lets all of them obey. A joint that
hears a beat of another counter throws away what it holds, and beats without a new command are silence to it. Joints whose firmware is older do not
answer held commands, so the hub calls them lost and does not start them.

So a command comes true one beat after it was computed, 2 ms at 500 a second. It therefore says where the joint should be then: of six joints under way
at up to 3.5 rad/s none was told a place more than 0.6 urad beside its way, where it had been 5.5 mrad without that. What cannot be foreseen, a stop or
a joint that is held, is still later by this beat.

Eight joints and 5 Mbit/s are the most for a cable, see above, so 32 joints take four cables, and an STM32G474 has three controllers. Two chips keep one
time by a wire, `joint_beat.h`: the second one beats when it sees the edge of the first. Without the wire it goes on by its own clock and says so,
and when the wire is back it comes near by a hundredth of a period with each beat.

`registry/firmware/joint-buses/test` is such a hub: two STM32G474 with two buses each, and 32 joints that are played by a model, for they answer and obey
but have no motor. With 500 beats a second, and all crystals exactly alike:

| | by hand | simulated |
|---|---|---|
| a command or an answer on the bus | 70 us at most | 63 to 65 us |
| the 16 of a beat, share of the bus | 1.12 ms, 56 % | 1.03 ms, 52 % |
| the frame of the beat | 40 us at most, 2 % | not measured by itself |
| the last answer is there after | | 1.32 ms of 2 ms |
| the core has the commands of 16 joints after | | 0.24 ms |
| the four buses hear the beat within | 50 us wanted | 10 us; 11 us at 700 beats a second |

What a real joint adds is not in that: it looks at its commands once in each period of its current, so up to 50 us of its own come on top.
`examples/joint24/pair` has two of them, whole boards with motors and firmware on a bus each: sent 23 degrees with one beat, they are never more than
0.03 mrad apart on the way, which at their 1.6 rad/s are some 20 us. Alike as they are they show the time of the buses. With 3 Nm on one of them it is up to 34 mrad behind, and
7 mrad when the hub knows of the load and gives it as `feed`: the spring `kp` bears what nobody has told, and what the friction of the gear keeps. So several buses keep one time far
better than joints keep one place, and whoever wants them closer has to know the weights (`firmware/arm-weight`). Nobody has
measured that on real chips. With clocks that run 100 millionths apart and main loops that ask every 1 to 10 us, the beats of both chips lie within 10 us
(`cargo test -p nihilo-native --test group`).

| what happens | |
|---|---|
| a cable is torn off on the way | `joint_buses_tick()` says which bus in the beat in which it gives it up, here the sixth, and `good` which beat was the last with all answers. The 24 other joints arrive within 30 us of each other |
| the frame of a beat is lost once, or ten times | its joints go on with the last command, 7 mrad behind for each beat at 3.5 rad/s, no fault; with the next beat they are where they should be |
| it is lost for longer than the patience of a joint | the joints stop for silence, and the hub for their fault, while the cable counts as whole |
| the wire between the chips is torn off | nobody misses a beat; told after 6 ms |

- A new goal is computed in advance, `joint_buses_think()`, in steps of some 20 us: at once it takes half a millisecond for each joint, and 16 joints
  missed three beats. Each chip knows only its own joints. To arrive together both have to be told the same number of the beat and the same time for the way.
- The rows know nothing of each other: when a joint is held or lost, its row rests and the others go on. That is only what happens if nobody says
  otherwise: whether the machine squats or stops is for its program to decide, with what `joint_buses_tick()` tells.

## What is shown, and how

`cargo test -p nihilo-native --test joint` closes the loops around a motor in
`crates/nihilo-native/tests/joint/bench.c`: the mj5208 in a joint of 15:1 on 24 V, with an average bridge,
dead time, 12-bit converters with noise, offset and wrong gain, an encoder that is 100 us late. Shown
there against formulas: step of the current within 1 %, at 500 rad/s within 5 %; torque at stall and at
speed within 5 % of kt times current; stiffness and damping within 3 % of the pendulum of second order. And
against the state of the simulated motor: what every fault and limit above does.

`examples/joint24/fw/main.c` runs there as well, between a played chip and a played hub on the bus
(`crates/nihilo-native/tests/joint/host`): set-up of a new board, torque, the line of the emergency stop, a broken
wire of the encoder, faults of the gate driver, a hub that falls silent, thermometers.

`registry/firmware/foc/test` has the bridge itself: a DRV8323H, six BSC014N06NS, shunts of 1 mohm and the
motor as models that switch, and the same `joint.c` in the place of a chip. There the current is within 5 % after 0.35 ms,
the held shaft feels kt times current less friction, at 40 turns in a second the current stays on its axis, and a phase that touches
ground is switched off by the gate driver and becomes a fault. One calibration there, too slow to be repeated in every test,
found 28.7 uH of 28.6, 7 pairs, 52.7 mohm where winding, transistor and shunt have about 49, and 406 ns lost of each
pulse with a dead time of 200. `registry/motor/brushless/test` holds the motor
against its maker's numbers: torque, saturation, voltage without a load, friction, and heat over ten minutes, which are
calculated in six seconds with a hundredth of the heat capacity.

`examples/joint24` as a whole runs with its firmware on the simulated STM32G431, and a test repeats all
its scenarios but the longest. In five seconds of its time it calibrated itself over the bus: 53.5 mohm and 28.6 uH, 7
pairs, 0.04 degrees beside the electrical zero, 391 ns lost of each pulse, against 50.4 mohm of winding, transistor and
shunt at 25 C, 28.6 uH, 7, 0 and about 406. With a calibration given over the bus, a brake that feels 0.0129 Nm of friction less
than the magnets give:

| | expected | at the brake |
|---|---|---|
| 10 A at stall, 4.1 Nm at the joint | 0.260 Nm | 0.260 to 0.261 Nm |
| 20 A at stall, 8 Nm at the joint | 0.520 Nm | 0.520 to 0.521 Nm |
| plug pulled at 240 rad/s of the motor, then a stop | supply below 34 V | 30.6 V |

Ten minutes at 10 A at stall in a room of 40 C, by the physics stage: the gate
driver is the hottest part with 76 C inside, and the board at its thermistor is 26 K warmer than the room. By hand, before that:
two of the six transistors and the shunts 0.4 W, switching, dead time, output capacitances and gates 1.8 W, the 5 V and what
hangs on it 0.6 W, together 2.7 W; a disc of 76 mm loses about 0.1 W per kelvin from both faces, which makes 27 K. Both hold for a board
in the open, without the warmth of the motor beside it, which nobody has calculated.
The busiest second of any scenario would bring the driver to 79 C if it lasted ten minutes. With 20 A at stall, played for two seconds,
the board turns 4.0 W into heat, with 10 A only 2.2 W. The bare disc of glass and copper stores 16 J/K: even if no heat left it, two minutes
would pass from 40 C to the 70 C at which the firmware begins to take the current back. That is by hand, for the board as a whole; how
warm the spot below one transistor gets in that time nobody has calculated. For good the thermistor would come to 49 K above the room,
so 20 A do not last. The motor turns 27 W into heat meanwhile, and its winding has a limit of its own.

Of 278 attacks, sparks, wrong wires, a plug that bounces, supplies that sag and ripple, heat, a supply cut at any moment, firmware gone mad, 240 leave the
joint as it was and after 35 it works again, some of them after its supply was off and on. None does damage, and 3, about the angle of the encoder, no scenario
can judge. A motor that somebody turns at 120 turns a second, 8 behind a gear of 15:1, sends more through the closed contacts of the
relays than they are made for. By flux, resistance and inductance of the motor the shorted wires carry 86 A at the peaks, 61 A effective, where the sheet allows 25 A to switch and
30 A for good. 25 A effective are there from 17 turns a second on, 7 rad/s of the joint, and 30 A from 21, 9 rad/s. At 120 the winding turns some 540 W into heat and warms by some 13 K in
each second, and a closed contact of 3.6 mohm, as the model of the relay reckons, 13 W: seconds, not minutes, and no document says how many. The run of that attack only reports when its mean passes 25 A. **Do not
turn the joint from outside for good, not faster than 7 rad/s**; it takes 13 Nm to do so. The contacts do not open under that current: the joint waits until it is slower. Until 28 December 2026 they did,
under 80 A, because the firmware took a shaft that turned faster than some 118 times a second for one at rest; `spun-fast` keeps it from coming back.
What no datasheet promises, and what comes of it: at 14.4 V of supply, or 5 V by mistake, one piece of the transistor `enough` conducts and another does not, so the relays may still hold or
have let go; the bridge is off by then, and either is a joint that is off. With the minus of its own plug open the ground of the board climbs by volts against pin 4, and with it goes the line of the stop:
the bridge lets go within 5 ms and the hub reads fault 10. Which level `edge`, `falls`, `PC13` and the enable of `let_in` see later is up to the piece, but not whether
the joint moves: it stays off. Firmware gone mad that drives the pins on which the transceiver and the encoder
answer pushes 22 mA against outputs that their sheets rate for 2, until the watchdog or the supply ends it. Nobody promises that they bear it. To hold that down to 2 mA takes
1.8 kohm in each of these lines, which makes them some 20 ns slower by estimate. That is not done: look at both chips when a joint has run firmware that you do not trust.
One is called harmless only because it is short: a supply with 2.4 V of ripple at 10 kHz drives some 3.9 A through each of the three
capacitors at the supply, by hand from the voltage of a run, where they bear 2.6 A for good. The program does not know that they bear less there
than at 100 kHz.

The same control, built for a Cortex-M4F and run by QEMU, comes to the same bits over some hundred
thousand periods. A period takes 1440 instructions, 1800 at most. `hal_motor.h` leaves 25 us at 20 kHz from the middle
of a period until the duties have to be written. On the simulated STM32G431 at 170 MHz the firmware of `examples/joint24` begins
6.6 us behind the middle, has written them after some 22 us and reads the encoder afterwards; interrupts keep the core busy for
30 us of each 50. That holds with the code of the loop in RAM: from the flash of this chip, with its wait states and 1 KiB
of cache, the interrupt took 48 us, the main loop starved and the joint took its hub for silent. So `foc.c` and `joint.c` ask for
the section `.ramcode` when clang builds them for an Arm core, some 11 KiB together with the interrupt of the example; for
another compiler or chip that is up to whoever uses them. Duties that come late count one period later: the current then
overshoots.

### On a chip with 16 KiB of RAM

The AT32M416 has as much flash as the STM32G431, half of its RAM, a clock of 180 MHz and CAN FD. Its flash waits five cycles and has no cache. Can it
carry this joint? A copy of `examples/joint24` with that chip in the place of the other was built and simulated; the example itself stays on its
STM32G431. All of the code that runs in every period has to be in RAM, `period()` of the example too, and that does not fit together with all the
rest of `foc.c` and `joint.c`:

| what stands in RAM | bytes without the stack |
|---|---|
| all of `foc.c` and `joint.c`, `period()`, the interrupt of `hal_motor.h` | 18644: does not link |
| without what runs once, or when somebody asks for it: `joint_temperatures()`, `foc_tune()`, `foc_tracker_init()` and all of `joint.c` from `joint_sane()` on | 15776: links, and the stack does not fit |
| without `calibrate()` as well | 13324 |

The stack takes 1208 bytes, and 1308 while the joint calibrates itself, so the last cut leaves some 1.7 KiB. Of these 13324 bytes 8.9 KB are code; the
joint has 1.4 KB, received frames 1.4 KB, received characters 0.5 KB.

With it the duties are written 23.3 us behind the middle of a period, 23.6 at most, where 25 are allowed: the converters are done 6.9 us behind the
middle, the rest is `period()`. That already has `sinks_step()` behind `read_encoder()`, for the duties do not need it, which saves 0.4 us. The whole
interrupt takes 30 us of 50, 40 at most. With `period()` and the interrupt of the driver in flash the duties came after 27.3 us, every one a period late. All 23 scenarios
of the example pass on this chip. Calibrated from flash it finds 55.5 mohm, 27.8 uH and 7 pole pairs, where the same scenario on the
STM32G431 finds 54.6 mohm, 27.8 uH and 7; one single period, soon after its start, takes 120 us there and 83 on the STM32G431, and the measurement bears it.

What is open: 1.4 us of 25 are little room, and what the flash of this chip costs is an estimate (docs/ESTIMATES.md): no real one was asked. The board was not laid out with this chip, and `redteam` did not attack it.

## The board

`examples/joint24` sits behind the motor. What it asks of whoever builds it in:

- a magnet of 6 mm x 2.5 mm, N35, magnetized across, on the axis of the motor, 0.7 to 2 mm above the encoder and within 0.5 mm of
  its middle. The chip wants 35 to 70 mT, and by calculation this one gives 68 at 0.5 mm, where the strongest and coldest exceeds 70, 35 at 2 mm and 27 at 2.5 mm. When the chip
  says that the field is too weak, the firmware refuses its angle (fault 5). A stronger grade is too strong close by;
- spacers of 3 mm between the board and the plate of the motor, which is of aluminium: the parts on that side are up to 1.2 mm high. Cut
  what comes through the board of plugs, relays and capacitors to 2 mm;
- no washers under the four screws: one of 7 mm covers copper that carries up to 32 V, with nothing but solder mask between;
- a fuse of 15 A in the cable of the supply: nothing on the board switches off a supply that feeds a broken transistor. It does not see
  what the capacitors of the other joints send into a short, more than 200 A out of each;
- both plugs of the bus have the same contacts: 1 CANH, 2 CANL, 3 the line of the emergency stop, 4 the ground of the bus. None of them
  gives the 3.3 V for that line: they come from the hub;
- pin 4 of the bus is the ground the bus is measured against, and no path for power. Supply and bus of a chain have one
  ground, joined where the supply comes from. Between pin 4 and the minus of its own plug each joint has 220 ohm
  and 2 uF: were that minus to open, 10 A of the motor would go home through the thin wire of the bus. So the joint goes off;
- while joints brake, the 24 V may stand at 32 V: a joint gives everything back up to 27 V, less and less above, and
  nothing from 32 V on. Whatever else hangs on the same 24 V works up to 33 V, and no clamp conducts below that;
- nobody turns the motor faster from outside than it goes by itself, some 120 turns in a second with 24 V, 8 of the joint behind the
  gear: above that it feeds the supply through the transistors, whatever the firmware does;
- a wire of the motor that touched ground can have broken the gate driver, although the joint switched off as it should: over half a
  metre of cable 270 A flow after 4 us, and the pins of the driver see more than they bear for some tens of ns, by calculation. Do not trust
  such a joint again;
- a controller that stands still leaves its last duties on the bridge until the watchdog acts, 0.15 to 0.17 s later. A motor that turns
  slowly can then press on the gear with up to 27 Nm, by calculation: more than three times what the firmware allows;
- 10 A may flow for good in free air of 25 C. At 40 C the firmware takes current back for the sake of the winding and settles at some 9 A,
  in a closed joint lower: by hand, from the numbers of `motor/brushless`;
- the two lines of the bus may touch 24 V by mistake. From 28 V on the clamp that takes sparks conducts: a wire of the bus
  that lies on the supply while joints brake costs that clamp. Each clamp loads a line with 25 pF;
- the line of the emergency stop is closed, 3.3 V against pin 4, while the machine may move. Open or cut takes the gates away.
  It does so in two ways: two inverters and an AND take the enable of the gate driver away, and the firmware, which looks at the line
  through a resistor of its own, ends the pulses. When the line has been open for 4 ms the firmware looks whether the
  other way has worked, and does not start again otherwise (fault 15). So open the line now and then: a stop that is
  never used does not tell that half of it is broken.
  Each joint loads the line with 10 kohm. Whoever drives it pulls it down with 2 kohm or less as well: then no broken
  joint can hold up a line that is open for the others.
  It is a single line all the same, and a wire of it that touches 3.3 V is not noticed: this is no stop of any safety category, and a
  machine that can hurt somebody needs a switch in its supply as well. After a stop the joint brakes by its relays, see below:
  an arm that nothing else holds sinks;

### The brake

Two relays at rest join the three wires of the motor. A motor that is turned then brakes itself, without a supply, a gate driver or
firmware: a joint sinks and does not fall. **It holds nothing**: at rest a shorted motor has no torque. The relays pull in when somebody
wants the joint to move and drop when it is off, when the line of the stop opens, when the supply falls below some 16 V, when the
bridge is in doubt and when the controller dies.

*Why these contacts.* Two wirings were compared. Contacts **across** the phases carry no current while the motor runs, but a coil that
breaks, a blow, or a weld shorts the bridge at work, and finding out before each start that they are open takes a source of current: the
winding between two wires has 94 mohm itself. Here the contacts **change over**: motor at the middle, bridge at one side, the third
phase at the other. A relay that drops opens the bridge and shorts nothing, and one that sticks shows. The price: the current of
two phases goes through contacts for good.

| | |
|---|---|
| relay | QLRELAY GRK-S-112D, two, coils of 12 V in series: 53 mA, 1.3 W of 24 V while the joint is on |
| supply | they pull in from 14.4 V on at 23 C, from 18 V at 85 C, from 21 V when they are warm there, and 1.4 V more for the resistors that measure their current. Below 20 V the joint waits and does not start |
| heat of the contacts | the sheet allows 100 mohm for a new one, measured with 1 A, and 30 A for good. Both cannot be: 30 A into 100 mohm are 90 W. At 10 A of the motor, 7.1 A in each contact, 100 mohm would be 5 W each, 5 mohm 0.25 W. **Measure it** at the first switch-on |
| heat of the coils | they are on all the time, for that keeps the joint free. The sheet of the GRK gives 130 % of the rated voltage for good at 23 °C, pull-in at no more than 60 % and release at no less than 10 %, and nothing on the heat of the coil, its insulation, a lower voltage to hold with or the board below. Makers of other relays allow 35 to 50 % after 100 to 200 ms (Omron G5NB, Panasonic HE-R), which says nothing of this one. **Ask the maker before the voltage is lowered**, and measure the board below the relay |
| closing | the current with which the contacts close, at most, with a cold motor and contacts of 0 ohm: 13 A at 2.2 rad/s of the joint, 20 A at 3.5, 25 A at 4.5, 70 A at 16. The sheet gives 25 A for a resistor, 30 A for a motor at 14 V, and not which of the two contacts it means. So `speed_max` is 3.4 rad/s unless somebody writes another one: **faster, and a contact may weld** |
| starting | a joint that somebody turns faster than 3.4 rad/s does not start until it is slower: its shorted motor may carry more than 20 A, and its contacts would have to break that. One that carried more than 1 Nm when it was let go has measured its contacts after 0.3 s and goes by that: sinking on contacts of 100 mohm it can be caught up to some 11 rad/s. The computer sees it stay off, without a fault |
| opening | under current the contacts open only if a relay fails or is shaken off: the gates go within microseconds, the contacts need milliseconds. The curve of the sheet ends at 16 V, and here are 24 |
| shaking | the sheet names 10 g and 100 g for shocks, and the two look exchanged. Count on 10 g. A blow that lifts a contact opens the bridge for a moment |

*What is told, and what is not.* While the gates are off a resistor lifts the third phase to 2.4 V. The wires of the bridge follow only
through a contact that stands at the bridge: none may while the relays are at rest, both have to once they have pulled in. A joint with a
contact that sticks on either side, or with a coil that draws no current, says fault 15 and does not start; an open and closed
stop makes it look again. `ENABLE` hangs on the current of the coils, not on their voltage: with a coil or a wire of it broken no gate moves.
The line of the stop opens both transistors of the coils, the one below them through the gate that also asks the firmware, the one above them by an inverter and a transistor of its own:
one that has burnt through, or a gate that says yes to everything, leaves the other.
And with one relay stuck at the bridge when the stop comes, one pair of wires is
left: half the brake, in pulses. The promise of the example is about the mean of one electrical turn and allows that, but not less than 0.4 of the whole brake.
**With one broken contact the arm sinks twice as fast**: a rod of 1 kg and 400 mm that lies level pulls with 1.96 Nm and sinks with 0.84 rad/s where all is well, and with
1.7 rad/s then, 1.8 for moments, by the equations of the motor with contacts of 11 mohm. What the contacts carry when they close stays below their 25 A: at the same speed one pair of wires takes
0.87 of what three take, 17 A at 3.4 rad/s, 9 A at 1.7.
The coils have a transistor at each end. Both were below them once, and the lower end of the coils, `COIL_END`, joined with ground by a splash of solder
went past the two: the relays stayed pulled, and an arm that was stopped fell. Now the upper one takes the supply away, and the whole brake is there.

*Broken one by one*, as `nihilo faults` does it: each pin of a part open, joined with its neighbour, its supply or ground, each part shorted, burnt through or stuck, put in
just before the stop of a joint that is turned; what makes no difference to the circuit is left out. The brake has to hold back within 40 ms.
All rows but the last two were counted in three scenarios. `nihilo faults` of the example now hits the stop and turns the joint at the end of each of its 23.
The relays, their diodes and transistors, `halt` and `falls` were counted there again: of 56 circuits the same ten take all of the brake or half of it.
The table is that of the board with both transistors below the coils. With one at each end, `COIL_END` or `COIL_MIDDLE` joined with ground leaves the whole brake, as two
scenarios in `crates/nihilo/tests/joint.rs` show. The board as it is now, with 24 stories, is being counted again. The 153 circuits of the coils and relays
are done, each fault alone, and so are 218 of the 965 of the whole board: none takes the brake away. Of the 218, 116 are noticed, 87 do no harm, 10 no story shows, 3 took too long
and 2 cannot be played. That was the program before it learnt to find a shaft that spins when it wakes up.

| parts | the brake is there | half of it | none |
|---|---|---|---|
| the two relays and their coils, both diodes there, the gates that remember a stop, the inverter of its line | 48 circuits | 9: a contact that is broken or stays open, a coil that breaks and burns the resistor beside it, `COIL_MIDDLE` to ground | `COIL_END` to ground |
| the two transistors, their gates, the transistor of the stop, all gates and inverters between its line and these, among them those of the first row again | 62 circuits | none | none |
| the driver of the bridge | 174 circuits, 100 of them noticed | none | none. Not worked out: 3, two pins of its settings or inputs joined. Not shown by any story: 1 |
| the six transistors of the bridge | 42 circuits, all noticed | none | none |
| the resistors, capacitors and small transistors around the coils and the measurement of the brake | 74 circuits | none | none. Not shown by any story: 6 |
| the controller | 153 circuits, 87 of them noticed | none | none. Not worked out: 2, a capacitor shorted and `EP` of the driver joined with its neighbour. Not shown by any story: 7. Not played: 2, its clock too fast or too slow |
| the transceiver of the bus | 33 circuits, 27 of them noticed | none | none |

For the controller each fault was put in at one moment of each of the 23 stories only, the first.

Ten faults of the whole board were shown by no story then. The scenario `motor-too-hot` was written for the two that concern the thermistor of the motor, and they were played in it by hand:

- The pin of that thermistor open: the joint says fault 8, no thermometer, and lets go.
- That pin joined with the pin beside it. Until 1 January 2027 this was the one of the thermistor of the board, `PA4` beside `PA5`, and the joint did not notice: it saw one temperature for both and
  pushed on with a motor of 82 C on a cool board. Now the motor has `PB0`. `PA7` beside it selects the encoder behind the gear and is high but for 0.1 ms in 10 ms, which reads as a cut wire, and `PB1`, the pin of `CAL`, is on ground, which reads as no thermometer: fault 8 both.

`CAL` of the driver on ground drew 66 mA from `PB1`, which bears 20. Now only the pull-up in the pin lifts it, and the joint works as before. By hand it still reaches 1.8 V with the worst
resistors, where 1.5 V are asked for; the model of the driver does not have the resistor to ground at `CAL`, so no simulation shows that. `crates/nihilo/tests/joint.rs` plays both bridges of solder. The crystal has no circuit in
the simulation, so a shorted capacitor beside it changes nothing there and says nothing about a real board. Not looked at again: `PB1` open, `cmotor` open, `PA14` or `PB8` on ground, the
pull-up of the USB.

*A contact at rest that has become bad* shows in how the joint sinks. Each time it is let go the joint measures its speed three times
within 0.3 s, reckons which speed that leads to, and compares: the torque that it carried just before, `kt` and the resistance of the
winding say how fast it may sink in the end if a contact has the 100 mohm that the sheet allows. More than half as fast again, and it says
fault 15, writes `brake_weak` (parameter 27) to its flash and does not start any more, not after an open and closed stop or a new
supply either. **Do not hold the arm up by that joint**; change the relays, then write 0 to parameter 27, which saves itself, and clear the fault.
Parameter 87, `brake`, is the resistance of one phase of the shorted motor as the last release showed it: some 0.05 ohm with good contacts,
0.15 with 100 mohm, right to about a fifth, for the friction of the gear counts as brake. Write it down now and then.

What this does not see:
- **A supply that fails.** The controller dies with it and measures nothing. The next release with a supply does.
- A joint that carries less than 1 Nm, unless it turns on by itself faster than 2 rad/s. With so little load parameter 87 keeps its value.
- A joint that was moving when it was let go is judged by the most that it carried since its relays pulled in, so only a plain fall is seen.
- A joint that lies on something, or meets it within 0.3 s.
- A hand that pushes a loaded joint down in that time looks like a bad contact: keep off it.

*What it costs in time.* From the first word to move until the joint obeys pass some 20 ms, with the 10 ms that the sheet
allows the relays up to 30, and for most of that nothing holds the joint: neither brake nor bridge. `joint-group` lets nobody set out before all obey.

The lamp, in each second:

| lamp | |
|---|---|
| one short flash | awake, off |
| two short flashes | a fault, the answer on the bus says which |
| steady | running or calibrating |
| ten flashes | the bus of the encoder, that of the hub or the timer of the motor did not start: nothing answers |
| dark | no supply, or no firmware |

### First switch-on

1. Without a motor, 24 V from a supply of the laboratory, limited to 0.5 A. Against the middle pad of the row on the side of the
   motor (3.3 V, SWDIO, ground, SWCLK, reset): 3.3 V at the first pad; 5 V and 24 V at the capacitors of the converter.
   Anything else: switch off and look for it, there is no point in writing firmware.
2. Connect a probe for SWD to the same row. `nihilo firmware` builds the firmware and says which command writes it. The lamp
   then gives one short flash a second.
3. **Number the joints one at a time.** Every new board is node 1, and two of the same number answer over each other: errors on
   the bus, and neither can be reached. So: only this joint and the hub on the bus, with the four levers of its terminating switch at ON; write
   parameter 1, `node`, a number from 1 to 127; save (action 5), which goes to the new number already, for the board answers to it
   from the next frame on; switch off; the next one. A new board that joins an old
   chain first gets its number alone, too.
4. Turn the shaft of the motor by hand with the board connected and without a supply: it has to feel stiff, stiffer the faster. With the
   three wires off the board it runs easily. No difference: the relays do not brake.
5. Close the line of the emergency stop, connect the motor, its shaft free, the limit of the supply at 3 A. Calibrate (action 2): it
   takes some seconds, turns the shaft and saves itself. Fault 11 to 14 says what it did not like.
6. Set the reference (action 3 or 4), then command a small torque.
7. With every board: open the line of the emergency stop while the motor turns slowly. It has to stop at once, and the bus has to say fault 10. Fault 15 says
   that one of the two ways does not work, or, if parameter 27 is 1, that the brake is weak. The test of finished boards does not try this: a board that lacks a part of its stop passes it.
8. With the first board of a series: 10 A in the motor for ten minutes, and the volts between the wire of the motor and the bridge at both
   relays: more than 0.1 V, and the contact is worse than 10 mohm and gets hot.
9. With the first board of a series, too: the limit still at 3 A, the shaft in a clamp, 20 A in the motor for no longer than the two seconds
   that were played, and an oscilloscope at GLx and SPx of the gate driver. By calculation a lower gate is lifted to 2.6 to 5.4 V for 6 to
   18 ns each time the upper transistor takes the current over, and SPx may see more than the 3 V that it bears. No scenario shows that, for
   tracks have no inductance there. If it is so, 75 kohm from IDRIVE to ground halve the current for the gates.
10. The limit of the supply goes up last.

Not shown, not modelled:

- nothing has run on a real chip or with a real motor yet;
- the bench that calibrates averages the bridge; with one that switches only the scenarios above are shown;
- a motor with different inductance along and across the magnets is regulated with the one along
  them; saturation, field weakening and compensation of cogging are left out;
- an encoder that keeps saying the same valid angle looks like a blocked rotor: the torque stays
  within its limits, and nothing is reported;
- the temperature of the winding begins at that of the housing after every start: whoever switches off
  and on again while it is hot loses what was calculated.
