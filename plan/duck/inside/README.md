# What the duck has in its belly

Where the main board, the battery, the loudspeaker, the charger's socket and the button of the back sit, which cable goes where and how long it is, and in which order everything is put
together. [inside.json](inside.json) holds the same as numbers. All of it was calculated on the bones in [frame](../frame) and under the shells of the look that was picked; nobody has printed or built it.

Axes: x ahead, y left, z up, in mm, 0 between the hips. Board and battery are parts of the trunk, so they stand there in every pose.

| | where |
|---|---|
| main board, 99 x 64 mm | upright across the duck, its parts look ahead, the edge with the plugs of the right leg is up, the one with charger and battery is left. Its corner (0, 0), on the side of the parts, is at (35.6, 49.5, 31.0); its x goes to the right of the duck, its y down, its z ahead. It lies on four rests of the gate, 4 M3 x 6 |
| battery, 72 x 58 x 22 mm | behind the hips, leaning back by 25 degrees, its middle at (-71, 0, 28), in the tray of the keel, held by a strap of 20 mm. It comes out through the hatch under the tail |
| loudspeaker, 40 x 20 mm | looks ahead, its middle at (36.2, 0, 64.2), glued into the cup of the gate |
| charger's socket, 5.5 x 2.1 mm | in the left flank, the middle of its flat spot at (-4.0, 73.8, 71.8), on a short extension: the socket of the board lies 65 mm deep, where no hand gets at it |
| button that lets all joints go | in the middle of the back, at (-94.0, 0.0, 103.4) |
| hole for the LEVEL button | 4.2 mm, in the breast at y -42.5, z 17; a stick of 3 to 4 mm reaches the button 33 mm behind it. Pressed once, at the first start |

It is the only way for this board: flat, or upright along the duck, it finds no place. With the belly off, two screws from below let the gate come down with board and loudspeaker in one piece;
its cables are 60 mm longer for that.

[carrier](carrier) is the source of the two parts that hold all this, `Keel` and `Gate`, in the language of Nihilo; `frame/keel.stl` and `frame/gate.stl` are made of it. `nihilo -C plan/duck/inside/carrier check`
finds no error; with ten times the weight of what they hold, a guess at a fall, they bear 4.2 times that or more.

## Cables

Longest way over the whole range of the joints, and 25 mm more; 60 mm more for what goes to the upper edge of the board. A leg has two of the bus, the neck has one for its four servos.

| from, to | what | length, mm |
|---|---|---|
| board to left hip yaw servo | bus, 3 wires | 230 |
| left hip yaw to hip roll servo | bus, 3 wires | 150 |
| board to left hip pitch servo | bus, 3 wires | 330 |
| left hip pitch to knee servo | bus, 3 wires | 120 |
| left knee to ankle servo | bus, 3 wires | 110 |
| board to right hip yaw servo | bus, 3 wires | 230 |
| right hip yaw to hip roll servo | bus, 3 wires | 150 |
| board to right hip pitch servo | bus, 3 wires | 370 |
| right hip pitch to knee servo | bus, 3 wires | 160 |
| right knee to ankle servo | bus, 3 wires | 110 |
| board to neck pitch servo | bus, 3 wires | 140 |
| neck pitch to head pitch servo | bus, 3 wires | 100 |
| head pitch to head yaw servo | bus, 3 wires | 110 |
| head yaw to head roll servo | bus, 3 wires | 130 |
| battery: board to the plug of the pack | two wires of 1.5 mm2 | 210 |
| charger: wall socket to board | two wires, a guess: 0.75 mm2 | 170 |
| loudspeaker to board | two wires, JST PH 2 | 140 |
| button on the back to board | two thin wires, JST XH 2 | 280 |

## In which order

1. **Inserts.** Press the M3 inserts in while the parts lie alone: trunk_bottom 4 below and 2 above, each of the four leg_spacer 4, keel 6 (four from below in its feet, two behind), gate 4 (ahead, in its four rests). 32 in all, 4.0 mm holes.
2. **Trunk.** Set trunk_top_short onto trunk_bottom from above, 2.5 mm too far back and with its front 6 to 8 degrees raised, and swing the front down (straight from above it would rub by up to 1.8 mm, this way by less than 0.5 mm), 2 M3 x 10 from above. The bearings stay out for now: the seats below them are the way of the screwdriver in steps 4 and 5. (2 screws)
3. **Neck servo.** Plug two cables into the neck pitch servo, lower it from above into trunk_top_short, 4 M2 x 6 from both sides. (4 screws)
4. **Hip yaw servos.** Slide both hip yaw servos from ahead into trunk_top_short, 8 M2 x 6 each: four from above, four from below, those further ahead through the empty bearing seats. (16 screws)
5. **Upper hip cups.** Slide roll_motor_top from ahead under the disc of each hip yaw servo, 4 M3 x 5 each, from below through the empty bearing seats. (8 screws)
6. **Hip roll servos.** Bring each bearing in from outside 8 mm too high and press it down into trunk_bottom, then roll_motor_bottom into it in the same way, plug the cable from the hip yaw servo into each hip roll servo and slide it from behind between the cups: 4 + 2 M2 x 6 each, from ahead and from behind. (12 screws)
7. **Shanks, Thighs.** On the bench: two cables into the ankle servo, the two sheets round servo and leg_spacer, 4 M2 x 6 and 4 M3 x 6 for each. Where a skin sits, its M3 x 10 comes later in place of the M3 x 6. Then: The same with the knee servos: 4 M2 x 6 and 4 M3 x 6 for each thigh. (32 screws)
8. **Feet.** Our feet onto the discs of the ankle servos, 4 + 4 M3 each (length: 2 mm of thread in the disc and the wall of the foot). (16 screws)
9. **Knees.** Each shank onto the discs of its knee servo, 4 + 4 M3 x 5. The cable from the knee goes through the channel of knee_to_ankle_right_sheet. (16 screws)
10. **Hip pitch servos.** Two cables into each hip pitch servo, the short one to the knee and the long one that goes to the board; then each thigh onto its discs, 4 + 4 M3 x 5. (16 screws)
11. **Hip brackets.** Slide each hip pitch servo from behind into its roll_to_pitch, cables out to the rear: 3 M2 x 6 from outside, 2 from inside. Turn the thigh away by hand where it covers a screw. (10 screws)
12. **Legs.** Slide each fork from outside over its hip roll servo, 4 M3 x 5 from ahead and 4 from behind; first pass the long cable of the leg from the back of the hip roll servo up beside the place of the pack, from there to the board. (16 screws)
13. **Keel.** Keel from below against trunk_bottom, 4 M3 x 8 button heads. Lay the cable to the pack along it. (4 screws)
14. **Neck, Neck onto the trunk.** On the bench: two cables into the head pitch servo, the two neck sheets onto it, 4 M2 x 6. Then: Lower the neck over the discs of the neck pitch servo, 4 + 4 M3 x 4 from both sides. (12 screws)
15. **Head roll servo, Head mount.** On the bench: the disc of the head roll servo onto head_yaw_to_roll, 4 M3 x 4 from inside. Then: head_roll_mount onto the head roll servo, 2 M2 x 5 from behind and 2 M2 x 6 from ahead; press the third bearing onto the boss behind. (8 screws)
16. **Head yaw servo, Head yaw and roll.** Two cables into the head yaw servo, head_pitch_to_yaw onto its discs, 4 M3 x 4 from above and 4 from below. Then: Pass head_pitch_to_yaw through the ring of head_yaw_to_roll and screw this onto the case of the head yaw servo, 4 M2 x 6, two from above and two from below. (12 screws)
17. **Head onto the neck.** head_pitch_to_yaw over the head pitch servo, 4 + 4 M3 x 4 from both sides; the cable goes up ahead of it through the ring. (8 screws)
18. **Trunk skin, Gate on the bench.** The button of the back and the charger's socket go into the trunk skin from outside, their cables first, ring nuts from inside. Then the trunk skin goes on, all but its belly: legs, neck and head are on already, so it has to come in two parts or more, how is for whoever draws it; both cables hang down through the opening. Then: Glue the loudspeaker from ahead into the cup of the gate. Lay the board with its back on the four rests, its edge with the charger to the left, seen as the duck stands, and the edge "right leg" up: 4 M3 x 6 from ahead. Plug the loudspeaker in. The card for the Pi goes in now. (4 screws)
19. **Gate, Cables.** Hold the gate about 50 mm below its place, between the two feet of the keel, and plug in what goes to its upper edge: right leg twice, the button of the back. Push it straight up until its shoes touch the feet, 2 M3 x 12 from below. It comes out the same way: battery first, then the other plugs of the lower, left and right edge, the two screws, 50 mm down, the plugs of the upper edge. Then: From below, belly open: left leg twice at the lower edge of the board, neck at the right, charger and last the battery at the left, with the lengths and loops of the table above. (2 screws)
20. **Skins, Pack.** The belly, with its two screws from below, and the skins of neck, head, thighs and shanks; the inner thigh shells went on before the legs (step 12). Then: Through the hatch under the tail: slide the pack up along the tray until it stands on the ledge, lay the strap of 20 mm round wall and pack into the two notches, join its XT30 to the leads that come from the board and push both behind the hatch.

## Guesses

The weight of the board with its computer (90 g) and of the loudspeaker (40 g); how far plugs stand out (3.9 mm from the case of a servo); the sizes of the charger's socket and of the button of the
back (hole 12 mm, 25 mm deep); the wires of the charger (0.75 mm2); a bearing 18 g. Not calculated: how warm the board gets in there with up to 3 W, and cables that move with the duck.
