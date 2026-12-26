# The frame of the duck

What is printed and screwed together below the skin. `examples/duck` takes these files with `solid NAME { file ".." in mm; .. }`.

**From Open Duck Mini v2** (Apache-2.0, [NOTICE](../../../NOTICE)): 14 files, 25 prints. People have built the robot with them, around the same servos, so the
holes, the seats of the bearings and the ways of a screwdriver have been tried by hand. One is changed: `trunk_top_short.stl` is `print/trunk_top.stl` without all that lies
behind x -59.11 of the pose at 0, and with the cut closed. The shelf that is gone there carried a servo driver and a motion sensor that our main board replaces, and
the battery needs its room.

**Ours:** `keel.stl` and `gate.stl`, written by `nihilo solids` from [carrier](carrier/hw/main.nhl). The keel hangs under `trunk_bottom` on the four inserts that this has, and holds the
battery behind the hips in a tray that leans back by 25°. The gate hangs under the two feet of the keel and holds the main board by its four holes, upright across the
duck with its parts ahead, and the loudspeaker above it. Two screws from below, and the gate comes straight down with both.

**frame.json** says for each file how often it is printed, on which link each copy sits and where, in two poses: all joints of the public robot at 0, and the pose in which
the duck stands, which is 0 in `examples/duck`. Places are in the axes of the trunk for every link, `at` and `turn` as the language writes them, and once more as a matrix.
With the screws of each part, the inserts, and the joints with the range in which nothing meets.

## What has been looked at

- `nihilo check` over all sixteen files as one machine, in the standing pose and with every joint turned: one error is left. M009: `trunk_top_short` would rub by 0.13 mm if it came
  straight down on `trunk_bottom`. It does not: its front is raised by 6 to 8° and swung down, and the language has no word for that.
- The ranges of the public robot are too wide for its own brackets in four joints: `free_deg` says how far they are free. Hip yaw and hip roll of one leg may not both stand at
  their ends either: 30° and 25° together are 2.3 mm too much. In walking neither passes 10°.
- With battery, board, loudspeaker, plugs, cables and the way of a screwdriver to each of the 198 screws: a program of our own, not here. The skins were outer forms then.
- The two pockets of `head_roll_mount` for the heads of its M3 screws are 5.5 mm wide, and so is the head of an M3 cap screw at most (ISO 4762): run a drill of 5.5 mm
  through them after printing.
- What the two parts of ours bear: `nihilo -C carrier check`, for ten times the weights that hang on them.

`order_of_assembly` in frame.json is the order in which every screw can be reached.

## What is not known

- Nobody has printed or built this with our two parts. The public robot has a body of its own, its skin, which carried part of what these carry now.
- The weights of the prints are computed, 369 g in all: PLA of 1.24 g/cm³, two walls of 0.45 mm, closed floors and roofs, 15 % inside.
- The board was still being laid out: 99 x 64 mm, 90 g with its small computer. The loudspeaker, 40 mm wide and 40 g, is a guess.
- The feet: ours are part of the skin and not here.
