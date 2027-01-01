# Fetch

The arm of `examples/arm` carries the gripper of `examples/gripper`, takes a cup from a table and puts it on a shelf, past a second cup that it must
not touch. `hw/main.nhl` has all that is new: the bracket between the two, strips of rubber on the fingers, what stands around, and what it has to do.

    nihilo check        # right after each change
    nihilo sim          # the whole way, half a minute: both boards with their firmware, servos, links and cups
    nihilo dev          # the page: touch it, send it somewhere

The scenario sends the orders that a person would type, `go 6 70 20` to the arm and `grip` to the gripper, and holds the machine to what has to
come of it: how hard it presses, that the cup leaves the table, stays upright, stands on the shelf and is let go, and that the other one has not moved.

## A program that looks for itself

`brain.py` is told nothing but where the cup has to go. It sees where the cup is and what touches what, works out how to hold the arm, and
looks again if the fingers close on nothing. It steps the simulation, so nothing runs away while it thinks:

    PYTHONPATH=python python3 examples/fetch/brain.py 234 50

It sees the cup without a camera: the simulation tells it. On a table of your own something else has to, such as a camera above it.

## What to know before you change it

- **Level fingers get to one distance only.** With three joints, shoulder + elbow = 90 degrees keeps the cup upright, and then how far away it may be
  hangs on how high it stands: 24 cm on this table. `brain.py` says so of a cup that is nearer or farther.
- **How hard it grips.** Both fingers press with 13 N. 60 g weigh 0.59 N, so a friction of 0.59 / (2 x 13) = 0.023 would do; in the simulation
  the cup slips at 0.018 and stays at 0.03. The 0.8 of rubber on a smooth cup and the 0.4 of a cup on wood are estimates.
- **The gripper sits 24 mm beside the forearm**, so that the upper arm gets past it when the elbow folds back. With the shoulder at -60 and the
  elbow at -110 degrees at once a finger meets the foot (J028): the firmware of the arm knows nothing of a gripper, keep out of there.
- **All orders are in time, none waits for an answer** in the scenario. `brain.py` waits for each.
- Nothing of it has been built.
