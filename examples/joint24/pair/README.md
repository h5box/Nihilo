# Two joints on two buses

Two [joint24](..) with their motors, each on a bus of its own, and one chip that commands both, `firmware/joint-buses`. They hold every command until the
beat, which goes out on both buses at the same moment.

    nihilo sim            # all four scenarios, some minutes on several cores

Sent 23 degrees with one beat they arrive together and are never more than 0.03 mrad apart on the way, some 20 us at their 1.6 rad/s. A beat is 2 ms.
Both boards are alike to the last resistor there. `hub` is a bench and not a board to order. It has
no supply of its own and no emergency stop: the line of the stop is closed for good.

**What a joint carries matters a thousand times more.** In `unlike` the motor of the left joint is 40 K warmer and the right one carries 3 Nm: it is up to 34 mrad behind, on the way and
at the goal. That is the spring with which the hub holds a joint, 120 Nm/rad, under 3 Nm and what the gear keeps of them. In `unlike-and-told` the hub knows
of the 3 Nm (`bear 3`, the `feed` of the group) and 7 mrad are left, those of the gear. `firmware/arm-weight` reckons such torques from masses and angles. Crystals that differ are not tried here.

In `torn` the cable of the right bus tears off on the way. Some 11 ms later the hub says `bus 2 stopped: lost`, the right joint holds itself back at 3.9 degrees, and the
left one arrives. With 32 joints that are played by a model the same is tried in `registry/firmware/joint-buses/test`.

Nobody has built any of it.
