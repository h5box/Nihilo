# joint24

A drive for a brushless joint: 24 V, 10 A for good and 20 A for seconds, STM32G431, magnetic encoder on the axis, CAN FD. It
sits behind the motor on a round board of 76 mm with four layers.

    nihilo check                  # the circuit against its rules
    nihilo sim stall strong       # torque at stall with 5, 10 and 20 A, the firmware on the simulated chip
    nihilo sim                    # everything; `ten-amps` alone, two seconds of the joint, takes minutes
    nihilo firmware               # builds the firmware and says which command writes it
    nihilo fab                    # board, checks, files for the factory; hours

[pair](pair) is a machine with two of these joints on two buses of one chip, that obey the same beat: `nihilo -C pair sim`, some minutes. Its hub is a
bench, not a board to order: it has no emergency stop.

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
| the plug with six contacts on the left | an encoder on the axis behind the gear, [`behind/`](behind/README.md), for a joint that knows after power-up where it stands |

**Before you build it in: the housing of the motor needs metal that takes its heat away.** The plugs of the board bear 85 °C, and the motor behind it heats them more than the board itself.
Worked out for air of 40 °C, the board 3 mm behind the motor on four brass posts, 10 A for good:

| the motor gives off all the time | 1 K/W from the housing to the air | 4.55 K/W, the motor all by itself |
|---|---|---|
| 7 W | 71 °C at the hotter plug | **87 °C, too hot** |
| 20.3 W | 78 °C | **115 °C, too hot** |

So with 20 W for good the housing may have no more than some 1.7 K/W to the air, as when it is screwed to a thick part of aluminium; a frame of printed plastic is not enough. The bare board, with nothing behind
it, came to 78 °C there. Nobody has measured any of it: 1 K/W is an example, not a value of a joint that somebody has built, 20.3 W are the losses of the simulated motor
as if they never stopped, and inside of a closed joint the air is warmer than 40 °C. Measure the plugs of the first one.

The source of the board says so too: `fab` judges it with a housing of 1 K/W that takes 20.3 W from the motor. The table was worked out before the plug on the left was there. With that
plug and nothing behind the board, 10 A for good bring the plugs beside the relays to 87 °C.

Under the relay of phase W the board gets to 114 °C on the bare board, for its coils are on all the time. The document of the relay allows air of 105 °C around it and says nothing of its coil or
of the board below it, so nobody can say that this passes. Inside, 166 °C are computed for the worst new contact at 10 A; Panasonic measured 47 to 57 K above the air in a relay of
the same size at that current, which would be some 130 °C, and shows its own up to 185 °C.

Nobody has built one yet, and there are no files to build this version from: `fab` refused an earlier state, and the run on this one has not ended, see [STATUS](../../docs/STATUS.md).
