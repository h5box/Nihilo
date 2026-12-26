# The shells of the robot duckling

![The duck in its shells: from its right, straight from ahead, from its left and from the side](duckling.png)

49 printed pieces round the [frame](../frame), with [battery, board and loudspeaker](../inside) in them: warm white shells, dark caps with orange discs at hip, knee and ankle, a
ribbed neck, orange bill and feet.
The owner picked this look out of three. The forms were drawn for this duck and are under the licence of this repository. **Nobody has printed them yet.**

- The files are in [examples/duck/skins](../../../examples/duck/skins): STL in millimetres, in the axes of the trunk of the standing duck.
- [skin.json](skin.json) has each piece with its colour, material, mass and how it lies on the bed of the printer, each screw with its place, and the order.
- The button LEVEL of the main board sits behind the hole of 4.2 mm low on the right of the breast, 33 mm deep: a stick of 3 to 4 mm, once, while the duck stands still.
- [ground.py](ground.py) finds the 92 places where the shells meet the floor when the duck lies, for `pad` in examples/duck.
- [skin.nhl](skin.nhl) is the same in the words of Nihilo: the pieces, the assemblies in the order in which hands put them on, and how far the joints turn.

## The pieces

800 g in all, printed with three lines of 0.45 mm all round and 15 % inside, on a bed of 220 x 220 mm.

| piece | sits on the | colour | of | g each | lies on the bed on |
|---|---|---|---|---|---|
| `trunk_back` | trunk | warm white | PLA | 116.5 | the seam to the front, the tail points up |
| `trunk_front` | trunk | warm white | PLA | 85.9 | the seam to the back, the breast points up |
| `trunk_belly` | trunk | warm white | PLA | 31.7 | the seam to the back, the breast points up |
| `trunk_hatch` | trunk | warm white | PLA | 18.6 | its inner side |
| `wing_left`, `_right` | trunk | warm white | PLA | 14.6 | its open inner side |
| `neck_front` | neck | anthracite | PLA | 16.5 | its lower rim |
| `neck_back` | neck | anthracite | PLA | 18.3 | its lower rim |
| `head_top` | head | warm white | PLA | 70.3 | the seam |
| `head_bottom` | head | warm white | PLA | 44.5 | the tongue of the seam |
| `bill` | head | orange | PLA | 17.3 | the lower side of the jaw, whose first millimetres are printed in the darker orange #cf6424 |
| `eye_ring_left`, `_right` | head | anthracite | PLA | 3.7 | the flange |
| `eye_dome_left`, `_right` | head | black | PLA | 3.0 | its open side |
| `eye_glint_left`, `_right` | head | white | PLA | 0.2 | its flange |
| `thigh_outer_left`, `_right` | thigh | warm white | PLA | 45.2 | its flat outer face |
| `thigh_inner_left`, `_right` | thigh | warm white | PLA | 23.1 | its flat outer face |
| `shank_outer_left`, `_right` | shank | warm white | PLA | 15.9 | its flat outer face |
| `shank_inner_left`, `_right` | shank | warm white | PLA | 7.9 | its flat outer face |
| `foot_left`, `_right` | foot | orange | PLA | 45.4 | its lower side |
| `sole_left`, `_right` | foot | black | TPU 95A | 8.9 | its lower side |
| `cap_hip_left`, `_right` | thigh | anthracite | PLA | 10.0 | its face |
| `disc_hip_left`, `_right` | thigh | orange | TPU 95A | 1.3 | its face |
| `cap_knee_outer_left`, `_right` | thigh | anthracite | PLA | 3.1 | its face |
| `disc_knee_outer_left`, `_right` | thigh | orange | TPU 95A | 0.5 | its face |
| `cap_knee_inner_left`, `_right` | thigh | anthracite | PLA | 3.1 | its face |
| `disc_knee_inner_left`, `_right` | thigh | orange | TPU 95A | 0.5 | its face |
| `cap_ankle_outer_left`, `_right` | shank | anthracite | PLA | 1.7 | its face |
| `disc_ankle_outer_left`, `_right` | shank | orange | TPU 95A | 0.3 | its face |
| `cap_ankle_inner_left`, `_right` | shank | anthracite | PLA | 1.7 | its face |
| `disc_ankle_inner_left`, `_right` | shank | orange | TPU 95A | 0.3 | its face |

To buy for them: 16 M3x6 countersunk, 11 M3x8, 10 2.2x6.5 countersunk, self-tapping, 6 M2x12, 4 M2x10 and 2 M2x14, self-tapping, 4 M2x4 countersunk, self-tapping,
8 M3x10 countersunk, 2 M3x12; 9 threaded inserts M3 for holes of 4.0 mm.

## How they go on

The steps are those of [inside](../inside).

1. **Inserts and bench** (before step 1). Press M3 inserts into the skin, 4.0 mm holes: trunk_back 3 (two for the seam, one for the hatch), head_top 4, bill 2. Put each eye
   together from inside: the ring into head_top until its flange meets the wall, the white light spot into the dome, the dome into the ring until its flange meets that, a drop of
   glue on each flange; every flange is wider than its hole, so an eye or its light spot can only fall into the head, and no child gets one off. The bill against head_top, 2 M3x12
   from inside.
2. **Feet** (step 8). Press each sole of TPU into its foot until its bead snaps behind the ledge. Then the feet onto the discs of the ankle servos, 4 + 4 M3x6 countersunk: the
   discs have 2.1 and 2.5 mm of thread, 6 mm screws reach 1.85 and 2.05 mm into them.
3. **Shanks** (after step 9). shank_inner and shank_outer round the shank, 2 screws each into the case of the ankle servo in place of the M2x6: M2x12 on
   the side of its gears, which is the left one in both legs, M2x10 on the other. The cable from the knee lies on the
   inner sheet of the left leg and on the outer sheet of the right one.
4. **Inner thigh shells** (before step 12). thigh_inner from inside onto each thigh, 2 M3x10 countersunk in place of the M3x6 of leg_spacer; cap_knee_inner with one screw of
   2.2x6.5. On the left leg the cable from the knee servo runs out through the open knee.
5. **Outer thigh shells and caps** (after step 12). thigh_outer over the tongue of thigh_inner, 2 M3x10 countersunk; the hip cap covers them. Each cap with one screw of 2.2x6.5 in
   its middle, then press the orange disc in until it snaps; to take it out, lift it with a blade.
6. **head_bottom** (before step 17). Hang head_bottom round the neck, before the head comes onto the neck: afterwards the ring of the head no longer passes through it.
7. **Neck** (after step 17). neck_front and neck_back round the neck, 2 M2x14 on the left and 2 M2x12 on the right into the case of the head pitch servo. Before the body: their ball below is wider than the
   collar.
8. **Head** (after step 17). head_top from above onto head_roll_mount, its half seat onto the third bearing, 2 M3x8 from below through the two holes of head_bottom; the seat of the
   bearing behind carries the rest. Then head_bottom: first ahead, until its hook snaps into the window behind the bill, then up behind, 2 M3x8 from below, behind the neck.
9. **Body** (step 18). Bench: the wings onto trunk_back, 2 M2x4 countersunk each from inside; the button into trunk_back, the socket of the charger into wing_left. trunk_back from
   behind over the hip brackets and the neck, 2 M3x8 under the hatch. trunk_front from ahead and a little below, its shoulders under the front ends of the wings, 2 M3x8 through the
   open belly, before the gate.
10. **Belly** (step 20). trunk_belly from below over the tongue of trunk_front, its two upright corners behind the flanks of the breast; 2 M3x8 from below. These two screws open
   the way to the board.
11. **Hatch** (step 20). The pack through the hatch under the tail; hook trunk_hatch in below, 1 M3x8 above.

## How far the joints turn in them

Degrees from the pose in which the duck stands. A shell stops a joint earlier than the frame does, 0.3 degrees before the first two pieces meet. `program.py` in [walk](../walk)
asks for nothing beyond.

| joint | |
|---|---|
| neck pitch | -18.7 to 16.9 |
| head pitch | -23.7 to 21.2 |
| head yaw | -110 to 110 |
| head roll | -14.3 to 14.3 |
| left hip yaw | -12.5 to 15.1 |
| left hip roll | -13.2 to 21.7 |
| left hip pitch | -33.9 to 34.1 |
| left knee | -34.9 to 14 |
| left ankle | -34.6 to 32.5 |
| right hip yaw | -15.1 to 12.5 |
| right hip roll | -21.8 to 13.2 |
| right hip pitch | -34.1 to 33.9 |
| right knee | -34.9 to 14.1 |
| right ankle | -34.6 to 32.5 |

Two joints at their ends together may still meet: `check` of `examples/duck` names them.

## What was tried, in the computer

- Each of the 49 files is one closed body, and no two of them overlap.
- `nihilo check` of `examples/duck` in these shells, with everything inside and its [main board](../../../examples/duck/board): no error. Every piece comes from its side to its
  place in this order. Of `trunk_front`, `trunk_hatch`, `head_bottom` and the eyes, which go in tilted, only the end was looked at. No joint brings two links together within the
  table above.
- It weighs 2.57 kg, battery, board and loudspeaker included. With that weight the duck [walks in the simulator](../walk): thirty walks on other floors, with other volts, pushed,
  turning, one of a minute, and no fall.
- Three of these ways were played in the shells themselves with `nihilo motion --play`: nothing touched.
- Whoever drew them checked their own work with rays from every side: closed when it stands, but for what is said below. Four copies spoilt on purpose were refused.

## What is open

- The openings behind the flanks are as wide as the walk needs: the legs may yaw from -13 to 15 degrees and roll 13 degrees to both sides of standing. At the ends of their way (yaw
  30, roll 25) a hip bracket would meet the edge. The control has to keep to these angles while the skin is on. From behind and from below one still sees the dark bracket in the
  slot.
- Behind the neck a dark sliver opens when the head nods far down. Seen from straight behind it is closed up to about 12 degrees in the middle and 8 degrees beside it; at 20
  degrees it is 4 mm high in the middle and up to 7 mm beside it.
- A corner of trunk_top stands 1.8 mm out of the body at each shoulder. There the wall has a clean oval on each side; the wing hides it.
- The socket of the charger looks out of the left wing at x -2.6, y 70, z 71 and not out of the flank below it.
- The lamps of the main board have no window in the skin.
- Support is needed below the rims beside the tongues of trunk_back, head_top and head_bottom and inside the bowls of front, belly and bill. All of it can be reached by hand.
- The hold of the orange discs of TPU in their caps (a bead of 0.35 mm), of the soles in their feet and of the snaps was drawn, not measured on a print.
- Thighs and shanks are 51 mm wide, 5 to 6 mm more than in the picture that was picked: servo, brackets and 2 mm of wall leave no less.
- The white light spot of each eye is pushed into its dome from behind and glued, with a flange inside, so that no child gets it off.
- The right ankle servo sits 0.15 mm farther out than the left one; one form of the foot serves both.
- Beside the brackets at the knee the wall of the shanks is 1.3 mm over less than 1 % of its surface, not 1.6.
- Masses come from the volume and the surface of the pieces, not from a scale.
- The two screw holes in the underside of the head leave it through a slope: a few square millimetres of their edge are sharp, about 45 degrees.
- In the groove between front and back, beside the lug above each hip, the floor has a few teeth of up to half a millimetre.
