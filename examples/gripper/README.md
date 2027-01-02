# Gripper

One bus servo (Feetech STS3215, 12 V) turns a finger against another that stands still. One board feeds it from an adapter of 12 V
and listens to one button and to a computer. `hw/main.nhl` is the machine: two printed parts, the joint, and what it has to do.
`board/` is the board with its program, `board/fw/main.c`.

    nihilo check        # right after each change
    nihilo sim          # four scenarios, a minute at most; board and servo in full
    nihilo -C board sim # the board alone
    nihilo dev          # the page: touch it, press the button, send the finger somewhere
    nihilo fab          # everything for a factory and for the printer

The button closes the fingers, and opens them again. At the socket for a computer, 115200 baud and 3.3 V: `grip`, `go 40` (degrees),
`where`. After power on nothing moves until somebody asks.

## Three places make it yours

1. **The fingers**: `solid Palm` and `solid Finger` in `hw/main.nhl`. 78 mm is where both end; `load grip` is what they have to bear.
2. **How hard it grips**: `GRIP_LIMIT` in `board/fw/main.c`, in tenths of a percent of what the servo gives at most.
3. **What it has to hold**: `pinch` in the scenario `holds_a_cube`: how thick, how far from the shaft, how stiff.

At the fingers there are `GRIP_LIMIT / 1000 x 2.94 Nm / distance from the shaft`: 11.3 N at 52 mm, and the simulation finds 12.3 N. With a
friction of 0.3 that holds 2 x 0.3 x 11.3 N / 9.81 m/s2 = 0.7 kg. Put your own
friction into this line; the example `fetch` of Nihilo computes it, with a cup in a scene. For good the servo bears 0.9 A, a third of what it takes
when it is blocked: keep `GRIP_LIMIT` below 330.

What `fab` cannot judge (R028, R020): a short of the servo's cable is switched off, and for a moment the servo is 1.6 V below ground; a spark may hit its
data wire. No document of the maker says what it bears, so try it with one before you order more.
