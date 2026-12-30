# Arm

Three bus servos (Feetech STS3215, 12 V) on one wire: turn, shoulder, elbow. One board feeds them from an adapter of 12 V and listens to a
computer. `hw/main.nhl` is the machine: four printed parts, the joints, and what it has to do. `board/` is the board with its program,
`board/fw/main.c`.

    nihilo check        # right after each change
    nihilo sim          # the arm; board and servos in full
    nihilo -C board sim # the board alone
    nihilo dev          # the page: touch it, send the joints somewhere
    nihilo fab          # everything for a factory and for the printer

At the socket for a computer, 115200 baud and 3.3 V: `go 0 40 60` (degrees; all arrive together), `where`, `free` (no torque; the button does the
same). After power on nothing moves until somebody asks. Without torque a loaded arm sinks: hold it.

## Three places make it yours

1. **How long it is**: `solid Upper` and `solid Fore` in `hw/main.nhl`, and `at` of the joints `elbow` and `tool`.
2. **How far each joint goes, and how hard and fast**: `joints`, `LIMIT` and `SPEED` in `board/fw/main.c`; `range` in `hw/main.nhl` says the same.
3. **What it carries and where to**: `push` and `go` in the scenario `carries`.

Where the hand gets to is geometry: 88.6 mm + 100 mm cos 40 + 82 mm cos 100 = 151 mm high; the simulation finds 150 mm, for the servos give way
a little under 200 g. What it can carry stretched out: `LIMIT / 1000 x 2.94 Nm`, less the 0.10 Nm of the arm itself, over 0.182 m, is 4.9 N. A third
is what a servo gives for good (0.9 A of 2.7 A), so do not raise `LIMIT`. The three share a contact of 3 A.

The holes `tool` at the end of the forearm are for whatever you make, such as the gripper of `nihilo init --from gripper`.

What `fab` cannot judge (R028, R020): a short of the servo's cable is switched off, and for a moment a servo is 1.9 V below ground; a spark may hit its
data wire. No document of the maker says what it bears, so try it with one before you order more.
