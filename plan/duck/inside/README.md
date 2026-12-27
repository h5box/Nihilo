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

`nihilo -C examples/duck solids` draws it: `build/solids/steps.html` in [examples/duck](../../../examples/duck), 243 steps, frame and shells together, a picture for each. Every screw is in it, and a
screw of the frame whose hole a shell wants is not put in first. When which cable goes in stands between the pictures. Two orders that were written by hand, here and with the shells, are gone.
What the steps do not say:

- **Before everything** each servo gets its number and is turned to its middle, and both its discs are put on in that position. Built in, they can no longer be told apart: new ones all have the number 1.
- **Inserts** go in with a soldering iron, while the parts still lie alone, until they are flush. 41 of them, holes of 4.0 mm.
- **What covers a screw** may be turned away by hand: without supply the joints are free.
- **The soles** go into the feet until their bead snaps behind the ledge, **the orange discs** into the caps until they snap; a blade lifts them out again. **The eyes** go in from inside, each flange with a drop
  of glue, and one goes below the wings ahead, where the screws have only 1.5 mm of thread.
- **The cable of a knee** lies on the inner sheet of the left leg and on the outer sheet of the right one.

## Guesses

The weight of the board with its computer (90 g) and of the loudspeaker (40 g); how far plugs stand out (3.9 mm from the case of a servo); the sizes of the charger's socket and of the button of the
back (hole 12 mm, 25 mm deep); the wires of the charger (0.75 mm2); a bearing 18 g. Not calculated: how warm the board gets in there with up to 3 W, and cables that move with the duck.
