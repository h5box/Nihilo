# Two joints on two buses

Two [joint24](..) with their motors, each on a bus of its own, and one chip that commands both, `firmware/joint-buses`. They hold every command until the
beat, which goes out on both buses at the same moment.

    nihilo sim            # `together`, about a minute

Sent 23 degrees with one beat they arrive together and are never more than 0.03 mrad apart on the way, some 20 us at their 1.6 rad/s. A beat is 2 ms.
Both boards are alike to the last resistor: what motors, gears and crystals differ in is not in that number. `hub` is a bench and not a board to order. It has
no supply of its own and no emergency stop: the line of the stop is closed for good.

**What happens when a cable is torn off on the way was not played here.** The simulator gives up before the end, and that is a mistake of its own: with two of these
boards on one supply it loses count of a charge (S020), and with three chips in one device it once let time pass a chip that had something to do (S021).
With 32 joints that are played by a model that scenario runs, see `registry/firmware/joint-buses/test`: the hub says which bus is gone, and the others arrive.

Nobody has built any of it.
