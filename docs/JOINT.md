# A brushless joint

What every brushless joint needs, as packages without parts: portable C that runs on the chip as
on the computer that tests it.

| package | what it holds |
|---|---|
| `firmware/foc` | `foc.h`: transforms, modulation, current loop, filter of the encoder. `joint.h`: the joint around it, with limits, faults, reactions and calibration |

The firmware of a board calls it in two places. The interrupt that comes when the three currents
have been converted fills a `joint_sense`, calls `joint_step()` and writes duties and enable of the
`joint_drive`. The main loop brings temperatures and commands: `joint_temperatures()`,
`joint_order()`, `joint_reference()`, `joint_calibrate()`, `joint_clear()`.

## What it expects of a board

- Three shunts below the low sides, sampled in the middle of the time for which all low sides are on;
  a duty takes effect at the next such moment and stays for one period. The voltage is therefore
  centred 1.5 periods behind the sample, and the loop turns it on by as much.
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

**Current loop.** Zero of the controller on the pole of the motor, gain 1/4 per period. The current
then follows `i[k+1] = i[k] + (r[k-1] - i[k-1]) / 4` with any motor: at 20 kHz it is within 5 % after eight
periods, 0.4 ms, and does not overshoot. Resistance and inductance come from the calibration.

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
