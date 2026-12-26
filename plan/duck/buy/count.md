# How the screws were counted

[count.py](count.py) counts them from the files that ask for them:

    python3 count.py REPOSITORY            # counts and compares; standard library only
    python3 count.py REPOSITORY --holes    # also measures in the STL files whether heads and lengths fit; numpy, two minutes

It reads `plan/duck/frame/frame.json` (screws, inserts, bearings of each printed part), `plan/duck/skin/skin.json` (screws of each shell) and `plan/duck/inside/inside.json` (screws of each
step), and compares them with each other and with the READMEs beside them.

**What it is based on:** these files as they stood on 26 December 2026, and the changes decided that day, when the whole duck had been put together in the computer and some screws did not
reach. The files do not hold the changes yet; they stand at the head of `count.py` and below under "What has changed since". The low round heads are counted for all M3x5 and M3x6 of the
frame. Should the final table leave a few as they were, the packs of the [list](purchases.md) still cover it.

**Result:** 243 screws in 16 sizes, 41 inserts, 3 bearings, 14 servos.

## What did not fit, and is changed

Measured here once more in the files, with `--holes`; the numbers bear out each change. Countersunk heads are reckoned as a cone 6 mm wide at the top (M3) and 3.8 mm (M2 and 2.2); one with a
rim stands 0.2 to 0.4 mm higher and reaches that much less deep.

1. **Shanks.** Four of the eight M2x8 ended 0.7 to 0.9 mm before the case of the servo, the other four held 0.5 to 0.7 mm in it. The first four are M2x12 now and
   hold 3.1 to 3.3. The others, behind the right sheet of each shank, are M2x10 and hold 2.5 to 2.7: M2x12 would go 4.5 to 4.7 mm into holes that are 5 deep by an estimate, and if a real hole
   is less deep they end before the head holds.
2. **Neck.** The M2x10 on the left just touched the case (0.0 mm), those on the right held 1.1. Now M2x14 left, 4.0, and M2x12 right, 3.1.
3. **Outer thigh shells.** M3x8 countersunk held 1.6 to 1.8 mm in the insert, M3x10 hold 3.6 to 3.8.
4. **Wings, ahead.** The hole is 0.5 mm too shallow for M2x4; M2x3 has 0.5 to spare.
5. **roll_motor_bottom.** Over the outer screw behind, one on each side, are 0.30 mm to the fork, at every angle of the hip: no head goes in there. It is left out.
6. **Heads of the frame.** `frame.json` names none, and a bare M3 is a cylinder head in our language (docs/LANGUAGE.md), 3 mm high. Over 32 of the 56 M3x5, at hip pitch and knee, are only 1.74
   to 1.94 mm, over the 8 M3x6 of the shanks 2.74 to 2.89, over the whole way of the joints. A low round head has 1.65 at most.

## What is still open

1. **The M3x4 cannot have the same low round heads.** 20 of the 28 sit in recesses drawn 5.5 mm wide, 5.4 across the flats of the polygon. A low round head is 5.7 wide; a cylinder head is 5.5 and
   needs a little scraping. `frame.json` should name the head for each screw. Whether the walls allow a wider recess was not looked at.
2. **20 screws are put in and taken out again.** A shell screw takes the hole of a frame screw 20 times: 12 M2x6 (8 at the shanks, 4 at the neck) and 8 M3x6 (thighs) are left over. The README of
   the shells says so for the shanks and the inner thighs, not for the outer thighs and the neck.
3. **Screws that no list has.** The two discs of each servo are held by a screw each, 28 in all. They lie in the box of the servo; its maker's drawing calls them M3x6 (at the gears) and PA3.0x5 (at the
   back). No step says when they go in.
4. **No step gives the servos their numbers.** The board wants 1 to 14, new ones are all 1. The adapter for it is in the list; it has to be done one servo at a time, before they are built in.
5. `examples/duck/board/HANDOVER.md` names five servo cables, the README of the inside fourteen. Both are right: the other nine go from servo to servo.
6. The discs are 19.2 mm wide in our solid and 19.95 in the sheet of the servo's maker. No print and no shell has a wall between, so either goes in.

## What the program prints

### Frame, per printed part (frame.json, `prints`)

| part | copies | screw | for each | in all | into |
|---|---|---|---|---|---|
| trunk_top_short | 1 | M3x10 | 2 | 2 | insert in trunk_bottom |
| trunk_top_short | 1 | M2x6 self-tapping | 4 | 4 | servo case |
| trunk_top_short | 1 | M2x6 self-tapping | 2 | 2 | servo case, back |
| trunk_top_short | 1 | M2x6 self-tapping | 4 | 4 | servo case, back |
| trunk_top_short | 1 | M2x6 self-tapping | 2 | 2 | servo case, gear side |
| trunk_top_short | 1 | M2x6 self-tapping | 8 | 8 | servo case, gear side |
| roll_motor_bottom | 2 | M2x6 self-tapping | 2 | 4 | servo case |
| roll_motor_top | 2 | M3x5 | 4 | 8 | drive_disc of the servo of trunk |
| roll_motor_top | 2 | M2x6 self-tapping | 4 | 8 | servo case |
| left_roll_to_pitch | 1 | M3x5 | 4 | 4 | drive_disc of the servo of left_yaw |
| left_roll_to_pitch | 1 | M3x5 | 1 | 1 | passive_disc of the servo of left_yaw |
| left_roll_to_pitch | 1 | M3x5 | 3 | 3 | passive_disc of the servo of left_yaw |
| left_roll_to_pitch | 1 | M2x6 self-tapping | 2 | 2 | servo case |
| left_roll_to_pitch | 1 | M2x6 self-tapping | 3 | 3 | servo case, gear side |
| right_roll_to_pitch | 1 | M3x5 | 4 | 4 | drive_disc of the servo of right_yaw |
| right_roll_to_pitch | 1 | M3x5 | 1 | 1 | passive_disc of the servo of right_yaw |
| right_roll_to_pitch | 1 | M3x5 | 3 | 3 | passive_disc of the servo of right_yaw |
| right_roll_to_pitch | 1 | M2x6 self-tapping | 2 | 2 | servo case |
| right_roll_to_pitch | 1 | M2x6 self-tapping | 3 | 3 | servo case, gear side |
| knee_to_ankle_left_sheet | 4 | M3x5 | 4 | 16 | drive_disc of the servo of left_hip |
| knee_to_ankle_left_sheet | 4 | M3x6 | 2 | 8 | insert in leg_spacer |
| knee_to_ankle_left_sheet | 4 | M2x6 self-tapping | 2 | 8 | servo case, gear side |
| knee_to_ankle_right_sheet | 4 | M3x6 | 2 | 8 | insert in leg_spacer |
| knee_to_ankle_right_sheet | 4 | M3x5 | 4 | 16 | passive_disc of the servo of left_hip |
| knee_to_ankle_right_sheet | 4 | M2x6 self-tapping | 2 | 8 | servo case, back |
| neck_left_sheet | 1 | M3x4 | 4 | 4 | drive_disc of the servo of trunk |
| neck_left_sheet | 1 | M2x6 self-tapping | 2 | 2 | servo case, gear side |
| neck_right_sheet | 1 | M3x4 | 1 | 1 | passive_disc of the servo of trunk |
| neck_right_sheet | 1 | M3x4 | 3 | 3 | passive_disc of the servo of trunk |
| neck_right_sheet | 1 | M2x6 self-tapping | 2 | 2 | servo case, back |
| head_pitch_to_yaw | 1 | M3x4 | 4 | 4 | drive_disc of the servo of neck |
| head_pitch_to_yaw | 1 | M3x4 | 4 | 4 | drive_disc of the servo of turn |
| head_pitch_to_yaw | 1 | M3x4 | 4 | 4 | passive_disc of the servo of neck |
| head_pitch_to_yaw | 1 | M3x4 | 4 | 4 | passive_disc of the servo of turn |
| head_yaw_to_roll | 1 | M3x4 | 4 | 4 | drive_disc of the servo of head |
| head_yaw_to_roll | 1 | M2x6 self-tapping | 2 | 2 | servo case, back |
| head_yaw_to_roll | 1 | M2x6 self-tapping | 2 | 2 | servo case, gear side |
| head_roll_mount | 1 | M2x6 self-tapping | 2 | 2 | servo case, back |
| head_roll_mount | 1 | M2x5 self-tapping | 2 | 2 | servo case, gear side |

Keel and gate have no `screws` of their own; frame.json names their button heads in its sums: 4 M3x6 button, 4 M3x8 button, 2 M3x12 button.

### Shells, per piece (skin.json, `screws`)

| piece | screw | in all | into |
|---|---|---|---|
| trunk_back | M3x8 | 2 | insert in the keel |
| trunk_front | M3x8 | 2 | insert in trunk_back |
| trunk_belly | M3x8 | 2 | insert in the keel |
| wing | M2x4 countersunk self-tapping | 4 | wing |
| head_top | M3x8 | 2 | insert in head_top |
| bill | M3x12 | 2 | insert in the bill |
| thigh_outer | M3x8 countersunk | 4 | insert of leg_spacer |
| thigh_inner | M3x10 countersunk | 4 | insert of leg_spacer |
| shank_outer | M2x8 self-tapping | 4 | case of the ankle servo |
| shank_inner | M2x8 self-tapping | 4 | case of the ankle servo |
| foot | M3x6 countersunk | 16 | disc of the ankle servo |
| cap_hip | 2.2x6.5 countersunk self-tapping | 2 | thigh_outer |
| cap_knee_outer | 2.2x6.5 countersunk self-tapping | 2 | thigh_outer |
| cap_knee_inner | 2.2x6.5 countersunk self-tapping | 2 | thigh_inner |
| cap_ankle_outer | 2.2x6.5 countersunk self-tapping | 2 | shank_outer |
| cap_ankle_inner | 2.2x6.5 countersunk self-tapping | 2 | shank_inner |
| trunk_hatch | M3x8 | 1 | insert in trunk_back |
| head_bottom | M3x8 | 2 | insert in head_top |
| neck_back | M2x10 self-tapping | 2 | case of the head pitch servo |
| neck_front | M2x10 self-tapping | 2 | case of the head pitch servo |

### By size

| screw | frame | shells | in all |
|---|---|---|---|
| M2x5 self-tapping | 2 |  | 2 |
| M2x6 self-tapping | 68 |  | 68 |
| M2x8 self-tapping |  | 8 | 8 |
| M2x10 self-tapping |  | 4 | 4 |
| M2x4 countersunk self-tapping |  | 4 | 4 |
| 2.2x6.5 countersunk self-tapping |  | 10 | 10 |
| M3x4 | 28 |  | 28 |
| M3x5 | 56 |  | 56 |
| M3x6 | 16 |  | 16 |
| M3x6 button | 4 |  | 4 |
| M3x8 |  | 11 | 11 |
| M3x8 button | 4 |  | 4 |
| M3x10 | 2 |  | 2 |
| M3x12 |  | 2 | 2 |
| M3x12 button | 2 |  | 2 |
| M3x6 countersunk |  | 16 | 16 |
| M3x8 countersunk |  | 4 | 4 |
| M3x10 countersunk |  | 4 | 4 |
| **all** | 182 | 63 | 245 |

Threaded inserts M3 from the parts: trunk_bottom 6, leg_spacer 16, trunk_back 3, head_top 4, bill 2; 22 in the frame and 9 in the shells.
Bought besides (frame.json): 14 x servo STS3215, 3 x ball bearing 32 x 20 x 7 mm, 32 x M3 insert for a hole of 4 mm.

### Do the files agree

- screws of the `prints` in frame.json, and the sums it states without keel and gate: 172 in 6 sizes, they agree
- screws of the shells in skin.json and in their README: 63 in 9 sizes, they agree
- inserts of the shells in skin.json and in their README: 9, they agree
- screws in the steps of inside.json, and those of the frame with the 16 of the feet: 198, they agree
- screws in the steps of plan/duck/inside/README.md, and in inside.json: 198, they agree
- screws in plan/duck/frame/README.md, and in the steps: 198, they agree
- inserts that frame.json says to buy, and those of its parts with the 6 of the keel and the 4 of the gate: 32, they agree
- screws of frame.json as examples/duck/README.md counts them, and in frame.json: 182, they agree

### Two screws for one hole

A shell screw that runs through the hole of a frame screw takes its place; the frame screw is left over when the shells are on.

| shell screw | size | in place of | of | how many |
|---|---|---|---|---|
| neck, * | M2x10 self-tapping | M2x6 self-tapping | neck_left_sheet | 2 |
| neck, * | M2x10 self-tapping | M2x6 self-tapping | neck_right_sheet | 2 |
| shank inner, * | M2x8 self-tapping | M2x6 self-tapping | knee_to_ankle_left_sheet | 2 |
| shank inner, * | M2x8 self-tapping | M2x6 self-tapping | knee_to_ankle_right_sheet | 2 |
| shank outer, * | M2x8 self-tapping | M2x6 self-tapping | knee_to_ankle_left_sheet | 2 |
| shank outer, * | M2x8 self-tapping | M2x6 self-tapping | knee_to_ankle_right_sheet | 2 |
| thigh inside, * | M3x10 countersunk | M3x6 | knee_to_ankle_left_sheet | 2 |
| thigh inside, * | M3x10 countersunk | M3x6 | knee_to_ankle_right_sheet | 2 |
| thigh outside, * | M3x8 countersunk | M3x6 | knee_to_ankle_left_sheet | 2 |
| thigh outside, * | M3x8 countersunk | M3x6 | knee_to_ankle_right_sheet | 2 |

Left over in the end: 12 M2x6 self-tapping, 8 M3x6.

### What has changed since

| screws | in the files | now | of |
|---|---|---|---|
| 2 | M2x4 countersunk self-tapping | M2x3 countersunk self-tapping | shells |
| 4 | M3x8 countersunk | M3x10 countersunk | shells |
| 4 | M2x8 self-tapping | M2x12 self-tapping | shells |
| 4 | M2x8 self-tapping | M2x10 self-tapping | shells |
| 2 | M2x10 self-tapping | M2x14 self-tapping | shells |
| 2 | M2x10 self-tapping | M2x12 self-tapping | shells |
| 2 | M2x6 self-tapping | none | roll_motor_bottom |

### To buy

| screw | pieces |
|---|---|
| M2x5 self-tapping | 2 |
| M2x6 self-tapping | 66 |
| M2x10 self-tapping | 4 |
| M2x12 self-tapping | 6 |
| M2x14 self-tapping | 2 |
| M2x3 countersunk self-tapping | 2 |
| M2x4 countersunk self-tapping | 2 |
| 2.2x6.5 countersunk self-tapping | 10 |
| M3x4 cylinder head | 28 |
| M3x5 button head | 56 |
| M3x6 button head | 20 |
| M3x8 button head | 15 |
| M3x10 button head | 2 |
| M3x12 button head | 4 |
| M3x6 countersunk | 16 |
| M3x10 countersunk | 8 |
| **all** | 243 |

Inserts M3 for holes of 4.0 mm: 41.

### How deep the screws of the shells go

Along the axis of each screw. `holds` is how much of the screw is in what it is screwed into: an insert (5.7 mm long), a disc, the case of a servo or the
print; below 0 it ends before. `spare` is what is free beyond its tip, `-` if the hole is open; in a servo it counts on holes 5 mm deep, an estimate.

| screws | place | into | size in the files | holds | spare | size now | holds | spare |
|---|---|---|---|---|---|---|---|---|
| 2 | back, * | insert in keel | M3x8 | 4.8 | 1.5 |  |  |  |
| 2 | seam of the body, * | insert in trunk_back | M3x8 | 4.3 | 2.4 |  |  |  |
| 2 | belly, * | insert in keel | M3x8 | 4.8 | - |  |  |  |
| 2 | wing, *, ahead | wing | M2x4 countersunk self-tapping | 2.5 | -0.5 | M2x3 countersunk self-tapping | 1.5 | 0.5 |
| 2 | wing, *, behind | wing | M2x4 countersunk self-tapping | 2.5 | 0.5 |  |  |  |
| 2 | head, *, x 46 | insert in head_top | M3x8 | 6.0 | 0.6 |  |  |  |
| 2 | bill, * | insert in bill | M3x12 | 5.3 | 0.5 |  |  |  |
| 2 | thigh outside, * | insert in leg_spacer | M3x8 countersunk | 1.6 | - | M3x10 countersunk | 3.6 | - |
| 2 | thigh inside, * | insert in leg_spacer | M3x10 countersunk | 3.4 | - |  |  |  |
| 2 | shank outer, * | case behind knee_to_ankle_left_sheet | M2x8 self-tapping | -0.9 | 5.9 | M2x12 self-tapping | 3.1 | 1.9 |
| 2 | shank inner, * | case behind knee_to_ankle_right_sheet | M2x8 self-tapping | 0.7 | 4.3 | M2x10 self-tapping | 2.7 | 2.3 |
| 8 | foot outside, * | disc | M3x6 countersunk | 2.0 | - |  |  |  |
| 8 | foot inside, * | disc | M3x6 countersunk | 2.2 | - |  |  |  |
| 2 | cap hip, * | thigh_outer | 2.2x6.5 countersunk self-tapping | 5.0 | - |  |  |  |
| 2 | cap knee, outer, * | thigh_outer | 2.2x6.5 countersunk self-tapping | 5.0 | - |  |  |  |
| 2 | cap knee, inner, * | thigh_inner | 2.2x6.5 countersunk self-tapping | 5.0 | - |  |  |  |
| 2 | cap ankle, outer, * | shank_outer | 2.2x6.5 countersunk self-tapping | 5.0 | - |  |  |  |
| 2 | cap ankle, inner, * | shank_inner | 2.2x6.5 countersunk self-tapping | 5.0 | - |  |  |  |
| 2 | thigh outside, * | insert in leg_spacer | M3x8 countersunk | 1.8 | - | M3x10 countersunk | 3.8 | - |
| 2 | thigh inside, * | insert in leg_spacer | M3x10 countersunk | 3.2 | - |  |  |  |
| 2 | shank outer, * | case behind knee_to_ankle_right_sheet | M2x8 self-tapping | 0.5 | 4.5 | M2x10 self-tapping | 2.5 | 2.5 |
| 2 | shank inner, * | case behind knee_to_ankle_left_sheet | M2x8 self-tapping | -0.7 | 5.7 | M2x12 self-tapping | 3.3 | 1.7 |
| 1 | hatch | insert in trunk_back | M3x8 | 5.9 | 1.0 |  |  |  |
| 2 | seam of the head | insert in head_top | M3x8 | 4.2 | 1.9 |  |  |  |
| 1 | neck, *, behind | case behind neck_left_sheet | M2x10 self-tapping | 0.0 | 5.0 | M2x14 self-tapping | 4.0 | 1.0 |
| 1 | neck, *, ahead | case behind neck_left_sheet | M2x10 self-tapping | 0.0 | 5.0 | M2x14 self-tapping | 4.0 | 1.0 |
| 1 | neck, *, behind | case behind neck_right_sheet | M2x10 self-tapping | 1.1 | 3.9 | M2x12 self-tapping | 3.1 | 1.9 |
| 1 | neck, *, ahead | case behind neck_right_sheet | M2x10 self-tapping | 1.1 | 3.9 | M2x12 self-tapping | 3.1 | 1.9 |

### How high the heads of the frame may be

Free height above the seat of the head up to the next print, over the whole width of the head, in the standing duck with its shells on. More than 4 mm is left out.

| screws | part | on | size | free height | up to |
|---|---|---|---|---|---|
| 4 | trunk_top_short | trunk | M2x6 self-tapping | 2.75 | roll_motor_top |
| 1 | roll_motor_bottom | right_yaw | M2x6 self-tapping | 0.30 | right_roll_to_pitch |
| 1 | roll_motor_bottom | left_yaw | M2x6 self-tapping | 0.30 | left_roll_to_pitch |
| 4 | knee_to_ankle_left_sheet | left_thigh | M3x5 | 1.84 | thigh_outer_left |
| 4 | knee_to_ankle_left_sheet | left_shank | M3x5 | 1.94 | thigh_outer_left |
| 4 | knee_to_ankle_left_sheet | right_thigh | M3x5 | 1.78 | right_roll_to_pitch |
| 4 | knee_to_ankle_left_sheet | right_shank | M3x5 | 1.84 | thigh_inner_right |
| 2 | knee_to_ankle_left_sheet | left_thigh | M3x6 | 2.10 | thigh_outer_left |
| 2 | knee_to_ankle_left_sheet | left_shank | M3x6 | 2.89 | thigh_outer_left |
| 2 | knee_to_ankle_left_sheet | right_thigh | M3x6 | 2.05 | thigh_inner_right |
| 2 | knee_to_ankle_left_sheet | right_shank | M3x6 | 2.79 | thigh_inner_right |
| 2 | knee_to_ankle_right_sheet | left_thigh | M3x6 | 0.10 | thigh_inner_left |
| 2 | knee_to_ankle_right_sheet | left_shank | M3x6 | 2.74 | thigh_inner_left |
| 2 | knee_to_ankle_right_sheet | right_thigh | M3x6 | 0.15 | thigh_outer_right |
| 2 | knee_to_ankle_right_sheet | right_shank | M3x6 | 2.84 | thigh_outer_right |
| 4 | knee_to_ankle_right_sheet | left_thigh | M3x5 | 1.88 | left_roll_to_pitch |
| 4 | knee_to_ankle_right_sheet | left_shank | M3x5 | 1.74 | thigh_inner_left |
| 4 | knee_to_ankle_right_sheet | right_thigh | M3x5 | 1.94 | thigh_outer_right |
| 4 | knee_to_ankle_right_sheet | right_shank | M3x5 | 1.84 | thigh_outer_right |
| 2 | knee_to_ankle_right_sheet | left_shank | M2x6 self-tapping | 3.90 | shank_inner_left |
| 2 | knee_to_ankle_right_sheet | right_shank | M2x6 self-tapping | 3.90 | shank_outer_right |

### How wide the recesses for the heads are

| screws | part | size | frame.json says | free all round, at least |
|---|---|---|---|---|
| 2 | trunk_top_short | M3x10 | 6.5 | 6.4 |
| 8 | roll_motor_top | M3x5 | 6.5 | 6.4 |
| 8 | left_roll_to_pitch | M3x5 | 6.5 | 6.4 |
| 8 | right_roll_to_pitch | M3x5 | 6.5 | 6.4 |
| 16 | knee_to_ankle_left_sheet | M3x5 | 6.5 | 6.3 |
| 8 | knee_to_ankle_left_sheet | M3x6 | 6.5 | 6.3 |
| 8 | knee_to_ankle_right_sheet | M3x6 | 6.5 | 6.3 |
| 16 | knee_to_ankle_right_sheet | M3x5 | 6.5 | 6.3 |
| 4 | neck_left_sheet | M3x4 | 6.5 | 6.4 |
| 4 | neck_right_sheet | M3x4 | 6.5 | 6.4 |
| 16 | head_pitch_to_yaw | M3x4 | 5.5 | 5.4 |
| 4 | head_yaw_to_roll | M3x4 | 5.5 | 5.4 |

All comparisons agree.
