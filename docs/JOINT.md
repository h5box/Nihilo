# A brushless joint

What every brushless joint needs, as packages without parts: portable C that runs on the chip as
on the computer that tests it.

| package | what it holds |
|---|---|
| `firmware/foc` | `foc.h`: transforms, modulation, current loop, filter of the encoder. `joint.h`: the joint around it, with limits, faults, reactions and calibration |
| `firmware/joint-can` | `joint_can.h`: the frames, for both ends of the bus. `joint_node.h`: the joint as a node, with its parameters and what it keeps in flash |
| `firmware/motion` | `motion.h`: ways of joints within limits of speed, acceleration and jerk, several that arrive together |
| `firmware/joint-group` | `joint_group.h`: the other end of the bus, up to eight joints as one arm |

The firmware of a board calls it in two places. The interrupt that comes when the three currents
have been converted fills a `joint_sense`, calls `joint_step()` and writes duties and enable of the
`joint_drive`. The main loop brings temperatures and commands: `joint_temperatures()`,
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

## How it behaves

**Command.** `torque = kp (position - p) + kd (speed - v) + torque`, at the joint, within `limit`. A
stiffness needs a reference first: the encoder on the rotor does not know which turn of the gear it
is in. `joint_reference(j, about, zero)` takes a position that is right within half a turn of the
rotor. A lost encoder loses the reference as well.

**Current loop.** Zero of the controller on the pole of the motor, gain 1 / (1 + sqrt `delay`)^2 per period.
What the current does then does not depend on the motor, foc.h has the formula: at 20 kHz and with a delay of half
a period it is within 5 % after five periods, 0.25 ms, and does not overshoot. Resistance and inductance come from
the calibration.

**Limits.** Current: `amps_max`, less when board or winding get warm. The winding is calculated for
each phase alone, since a rotor that stands may heat one of them alone. Speed: no torque in the
direction of the motion above `speed_max`. Position: no torque that leads out of the range. Supply:
above `volts_soft` the joint gives back less and less and burns what comes in the winding; within
the last volt above `volts_min` it draws less.

**Faults** stay until `joint_clear()`. After `JOINT_SILENCE` the joint does what `silent` says, after the
others what `failed` says: `COAST`, `DAMP`, `HOLD` or `BRAKE`. Without a valid angle, with a supply out of its
range or too hot, `DAMP` and `HOLD` become `BRAKE`, the short through the low sides. When the bridge itself is in
doubt, all transistors stay off.

**Calibration** needs a rotor that can turn freely by a little more than two turns and takes five
seconds. It finds resistance, inductance, pole pairs, direction and angle of the encoder, and the
error of a magnet that sits beside the axis.

## On the bus

CAN FD with standard identifiers, made for 1 Mbit/s and 5 Mbit/s in the fast part. Numbers are
little-endian, units SI, positions in rad at the joint. The identifier is a kind plus the number of the
node, 1 to 127; of two frames the one with the lower identifier goes first.

| identifier | from | bytes | |
|---|---|---|---|
| `0x000`, or plus node | anybody | 0 | stop: all nodes, or this one, react as to silence, fault `STOPPED`. No answer |
| `0x100` + node | hub | 16 | command |
| `0x180` + node | node | 16 | answer to each command; also once unasked when a fault comes |
| `0x200` + node | hub | 8 | request |
| `0x280` + node | node | 8 or 48 | reply |

**Command**

| byte | type | |
|---|---|---|
| 0 | 4 + 4 bits | low: 0 off, 1 move; high: counter. A command with the counter of the one before is answered but counts as silence: so a computer that hangs while its controller repeats itself stops the joint |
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
| 4 do | index 1 clear a fault, 2 calibrate, 3 reference: the joint is at about `value`, 4 the joint is at 0 now, 5 save |

Written parameters are lost with the supply unless they are saved. A calibration and a new zero save themselves.
With `wakes_at_rest` the joint takes the position `rest` as its reference when it gets its supply: only for a
machine that cannot move without it by more than half a turn of a rotor.

| fault | | fault | |
|---|---|---|---|
| 1 | too much current, or the gate driver | 9 | silence |
| 2 | shunts do not add up | 10 | stopped |
| 3 | supply too high | 11 | calibration: current without voltage |
| 4 | supply too low | 12 | calibration: a phase is open |
| 5 | encoder | 13 | calibration: the rotor does not follow |
| 6 | angle does not fit to the induced voltage | 14 | calibration: other pole pairs |
| 7 | too hot | | |
| 8 | thermometer | | |

## Several joints as one arm

`firmware/joint-group` sends every joint its place, speed and torque in each tick, 500 times a second for six joints:
at 1 and
5 Mbit/s a frame of 16 bytes takes up to 70 us, so that the twelve of a tick fill 40 % of the bus. A goal for all of them may come at any time.

| what happens | what the group does |
|---|---|
| a joint does not answer for `missing` ticks | that one gets `0x000` + node until all start again, so that it reacts as to silence and does not jump if it comes back; the others come to rest within their limits and are held |
| a joint has a fault or does not follow commands | the others come to rest and are held; its fault stands in `answer` |
| a joint is further than `astray` from where it should be | all come to rest; that one is held where it is and does not press on |
| the computer says nothing for `patience_s` | all come to rest and are held |
| `joint_group_drop()` | one frame, `0x000`, to all |

After any of these nothing moves until `joint_group_clear()` and `joint_group_start()`, and that starts only if
every joint answers, is calibrated and referenced, and is within its range. `cargo test -p nihilo-native --test group`
does all of it with six simulated motors.

A member without a node is a joint on another bus, such as a servo in the wrist. It moves in step with the others
and stops with them: the board drives it by `order` after each tick and says with `joint_group_heard()` how it is.
`missing` counts for all of them, so it has to be longer than the slowest takes to answer.

## What is shown, and how

`cargo test -p nihilo-native --test joint` closes the loops around a motor in
`crates/nihilo-native/tests/joint/bench.c`: the mj5208 in a joint of 15:1 on 24 V, with an average bridge,
dead time, 12-bit converters with noise, offset and wrong gain, an encoder that is 100 us late. Shown
there against formulas: step of the current within 1 %, at 500 rad/s within 5 %; torque at stall and at
speed within 5 % of kt times current; stiffness and damping within 3 % of the pendulum of second order. And
against the state of the simulated motor: what every fault and limit above does.

Not shown, not modelled:

- nothing has run on a chip or a real motor yet;
- the bench averages the bridge: ripple and what switching does to the samples are not there;
- a motor with different inductance along and across the magnets is regulated with the one along
  them; saturation, field weakening and compensation of cogging are left out;
- an encoder that keeps saying the same valid angle looks like a blocked rotor: the torque stays
  within its limits, and nothing is reported;
- the temperature of the winding begins at that of the housing after every start: whoever switches off
  and on again while it is hot loses what was calculated.
