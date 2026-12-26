# joint24

A drive for a brushless joint: 24 V, 10 A for good and 20 A for seconds, STM32G431, magnetic encoder on the axis, CAN FD. It
sits behind the motor on a round board of 76 mm with four layers.

    nihilo check                  # the circuit against its rules
    nihilo sim stall strong       # torque at stall with 5, 10 and 20 A, the firmware on the simulated chip
    nihilo sim                    # everything; `ten-amps` alone, two seconds of the joint, takes minutes
    nihilo firmware               # builds the firmware and says which command writes it
    nihilo fab                    # board, checks, files for the factory; hours

[docs/JOINT.md](../../docs/JOINT.md) has the protocol on the bus, what the board asks of whoever builds it in, what the lamp says, and
the first switch-on step by step. **Never on a battery without a fuse of 15 A in the cable**, and new joints get their numbers
one at a time: every one is node 1 at first.

Where to touch it with a probe:

| | |
|---|---|
| five pads in a row on the side of the motor | 3.3 V (the square one), SWDIO, ground, SWCLK, reset |
| holes for the wires of the motor | the three phases |
| pins of the XT30 | the supply in front of the switch |
| tabs of the upper transistors | the supply behind it |

Nobody has built one yet, and there are no files to build this version from: `fab` refused an earlier state, and the run on this one has not ended, see [STATUS](../../docs/STATUS.md).
