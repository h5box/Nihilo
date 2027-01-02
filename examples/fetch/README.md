# Fetch

The arm of `examples/arm` carries the gripper of `examples/gripper`, takes a cup from a table and puts it on a shelf, past a second cup that it must
not touch. `hw/main.nhl` has all that is new: the bracket between the two, strips of rubber on the fingers, a camera on a post, what stands around, and what it
has to do.

    nihilo check        # right after each change
    nihilo sim          # the whole way, half a minute: both boards with their firmware, servos, links and cups
    nihilo dev          # the page: touch it, send it somewhere

The scenario sends the orders that a person would type, `go 6 70 20` to the arm and `grip` to the gripper, and holds the machine to what has to
come of it: how hard it presses, that the cup leaves the table, stays upright, stands on the shelf and is let go, and that the other one has not moved.

**Why it comes from above.** The arm has to turn before it reaches out, and it turns high, with the open fingers above all that stands around: at the height of
the cups it would sweep them away. Then shoulder and elbow bring it forward and down in one go, 7 cm each way, so that the cup comes to stand between the
fingers, and one of them closes. It leaves the same way: first up and back, then round.

## A program that looks for itself

`brain.py` is told nothing but where the cup has to go. It sees where the cup is and what touches what, works out how to hold the arm, and
looks again if the fingers close on nothing. It steps the simulation, so nothing runs away while it thinks:

    PYTHONPATH=python python3 examples/fetch/brain.py 234 50

## The same with a camera

`brain.py` is told by the simulation where the cup is. `looks.py` is not: a camera hangs above the table, and the program gets its pictures, twice a second
and each 60 ms after it was taken. `nihilo dev --steps` runs in this directory, and beside it, with `numpy` and `websockets` installed,

    PYTHONPATH=../../python python3 looks.py 234 50

It turns the arm out of the picture, waits for one that was taken after that, and finds the rim of the blue cup to a tenth of a millimetre. What does not look
like a cup that stands, because it lies or is cut off, it does not touch: it says what it sees and stops. Whether it holds the cup it knows from the
fingers, which would have closed without it.

**How often it works.** `trials.py` puts the cup anywhere within reach, 23.7 to 24.2 cm away and over the whole width of the table, in any light from 20 to 2000 lx. Of 200 such trials, number 0 to 199,
all 200 brought the cup to the shelf: half of them less than 3.7 mm beside its place, none more than 7.4 mm, and the red cup never moved. 38 of them had less than 50 lx. Two things had to change for that: a cup known
by a fixed brightness was lost in the first picture that a camera had exposed, and below 50 lx single pixels led it astray until each was taken with those around it. What this does not try: a cup that stands
elsewhere on the table, which is out of reach, a camera that hangs other than measured, blur, and somebody's hand.

## What to know before you change it

- **Level fingers get to one distance only.** With three joints, shoulder + elbow = 90 degrees keeps the cup upright, and then how far away it may be
  hangs on how high it stands: 24 cm on this table. `brain.py` says so of a cup that is nearer or farther.
- **How hard it grips.** Both fingers press with 13 N. 60 g weigh 0.59 N, so a friction of 0.59 / (2 x 13) = 0.023 would do; in the simulation
  the cup slips at 0.018 and stays at 0.03. The 0.8 of rubber on a smooth cup and the 0.4 of a cup on wood are estimates.
- **The gripper sits 24 mm beside the forearm**, so that the upper arm gets past it when the elbow folds back. With the shoulder at -60 and the
  elbow at -110 degrees at once a finger meets the foot (J028): the firmware of the arm knows nothing of a gripper, keep out of there.
- **All orders are in time, none waits for an answer** in the scenario. `brain.py` waits for each.
- **The pictures are still too good**: they have noise and the exposure of the camera in 300 lx, `light` in the `scene` is another one, but no blur, one even light, and the camera hangs exactly
  where `looks.py` believes (docs/LIMITS.md). A real one has to be measured first. The 60 ms are an estimate; `late` in `hw/main.nhl` has them.
- Nothing of it has been built.
