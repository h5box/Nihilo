# The bones of a duck

Fourteen bus servos STS3215 (12 V, 3 Nm) that will walk: five in each leg, four in neck and head. Nobody has built it.

    nihilo -C examples/duck check     # does every joint turn through its range without two parts meeting
    nihilo -C examples/duck solids    # STEP and STL of the parts, mass and inertia

At 0 the duck stands with bent knees, and all links have the axes of the trunk: x to the front, y to the left, z up, 0 where the hips roll.

**From Open Duck Mini v2** (Apache-2.0, [NOTICE](../../NOTICE)): where the joints are, their axes and ranges, and which way each servo lies, by
[bones.json](../../plan/duck/bones.json). Its ranges are kept but for one: the head turns by 110 degrees to either side and not by 160, for behind that the servo
meets the bow that carries it.

**Ours:** the forks, bows and plates. They are plain forms that keep the servos in place and the room free. The solid of the servo is that of
[registry/link/sts3215](../../registry/link/sts3215/package.nhl), from Waveshare's drawing.

## What `check` says

- Each joint alone turns through its range, and nothing meets.
- Two joints at their ends can: head on the back when neck and head both lean, a sole against a cell of the battery when a leg turns in and the knee is folded, the soles
  when both hips roll inwards. The firmware or the computer that leads has to keep out of these poses.
- It weighs 1.17 kg as it stands here, with two cells and without board, cables, screws and skin.

## What is missing

- The walk. It comes from outside, as a table of the base and the fourteen angles: `nihilo -C examples/duck motion --play walk.csv` plays it with all
  that the links wear and says what hits what on the way, but not what meets the ground.
- The main board, its firmware and the battery's protection: no joint has a drive yet, and nothing has walked.
- The skin, and with it seats and screws. Until then everything is `glued`, which no servo should be.
- The foot. The bones do not say what theirs is like; a sole of 100 x 53 mm, 31 mm below the ankle, is ours.
- The joints' 4.9 rad/s are the fastest that the servo's package lets its inner goal move, 3 Nm its stall torque. The weight of a cell, 47 g, is an estimate.
