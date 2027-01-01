# Walker

Two legs, 17 cm high, 0.4 kg: four bus servos (Feetech STS3215, 12 V) on one wire turn the hips and lean the ankles. One board on top feeds
them from an adapter of 12 V, by a cable that somebody holds behind it, and listens to a computer. `hw/main.nhl` is the machine: its printed parts,
the joints, and what it has to do. `board/` is the board with its program, `board/fw/main.c`.

    nihilo check        # right after each change
    nihilo sim          # it stands, walks and goes back, on the ground, a minute at most; board and servos in full
    nihilo -C board sim # the board alone
    nihilo dev          # the page: touch it, send the joints somewhere
    nihilo fab          # everything for a factory and for the printer

At the socket for a computer, 115200 baud and 3.3 V: `walk 6`, `walk -6` (back), `stop`, `go 0 0 0 0` (left hip, left ankle, right hip, right
ankle, in degrees), `where`, `free` (no torque; the button does the same). After power on nothing moves until somebody asks.

## How it walks

It is slow enough to stand on one foot at each moment. The outer edge of one foot pushes the trunk over the other, then that foot hangs level, both hips
turn, and it lands ahead. So a step is geometry: the hips are 44 mm apart, 44 mm x sin 20 = 15.0 mm. In the simulation four steps are
61 mm, with a friction of 0.3 as with 1.0.

## Ankles that roll and pitch

`ankles/` is a second machine with the same board and program, on a bench: two servos and two rods for each foot, as humanoids have them. Both cranks alike and it
pitches, one against the other and it rolls. It is a sketch to calculate with: its links have weights that are estimates, and nothing of it is drawn for a printer.

    nihilo -C ankles sim
    nihilo -C ankles motion   # MJCF with the rods in it

## Three places make it yours

1. **How it looks**: `solid Trunk`, `Shank`, `LeftFoot` and `RightFoot` in `hw/main.nhl`. The inner edges of the feet have to pass each other.
2. **How it steps**: `step` and `TURN` in `board/fw/main.c`. The higher its weight, the less it has to lean: 22 mm x cos 17 less 52 mm x sin 17, the height of
   its middle above the ankles, puts it 6 mm beside the ankle, and the foot reaches 11 mm that way.
3. **What it has to do**: the scenarios in `hw/main.nhl`.

It feels nothing: pushed over it goes on stepping, and it cannot turn round yet. The cable is not in the simulation, so keep it slack. That rubber holds on your
table with 0.6 is an estimate.

What `fab` cannot judge (R028, R020): a short of the servo's cable is switched off, and for a moment a servo is 1.9 V below ground; a spark may hit its
data wire. No document of the maker says what it bears, so try it with one before you order more.
