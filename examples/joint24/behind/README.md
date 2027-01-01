# Where a joint stands after power-up

An MT6701 on a board of 28 x 26 mm, for the axis behind the gear. The encoder on the rotor cannot say which of its turns the joint is in; this one does, and
the board of the joint puts the two together ([docs/JOINT.md](../../../docs/JOINT.md), "An encoder behind the gear").

- **Magnet:** round, 6 x 2.5 mm, N35, magnetised across, glued to the axis, 1.8 to 3 mm above the chip and within 0.3 mm of its middle.
- **Cable:** six wires, JST GH on both ends, contact 1 to contact 1, into the plug with six contacts of `joint24`. 5 V, ground, clock, data, select, ground.
- **Setting up:** calibrate the joint; write 1 into parameter 28, or 2 if the magnet turns the other way round as seen by the chip; bring the joint to its 0; action 4, then action 5.

`nihilo fab` passes it, some 8 USD each for five of them without shipping. In its attacks every contact got 5 V, ground and every other contact, and the supply 9 V and the wrong way round. Nobody has built one.
