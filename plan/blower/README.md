# The pieces of the hand blower

    python plan/blower/make.py            # all of them, half a minute
    python plan/blower/make.py shell foot # some

writes the STL files of [examples/blower/skins](../../examples/blower/skins), in millimetres, each where it stands in the machine. It needs numpy, scipy, manifold3d 4.0.0 and
fast_simplification 0.2.0; the same versions write the same bytes. **Nobody has printed or run any of it.**

| | |
|---|---|
| [size.py](size.py) | what more than one piece has to know: heights, radii, where cells, board, button, lights and screws are |
| [skin.py](skin.py) | the outside, as a field. Only this file knows what the blower looks like; another look needs another one, and nothing else changes |
| [surface.py](surface.py) | smooth unions of fields, and a mesh from a field |
| [air.py](air.py) | speeds of the air, blades and vanes |
| [tube.py](tube.py) | what stands in the tube: guard, wheel, stator, cone, ring of the outlet, and the motor as others meet it |
| [handle.py](handle.py) | shell, tray, foot, button, lights |
| [extra.py](extra.py) | what one can put on: the bill, a nozzle for dust, and the cup for storage bags |

## The air

First guesses, all of them: 55 W at the shaft at 25 000 rpm and 30 m/s along the tube. That is 146 m3/h and 1131 J/kg. The wheel gives the same work at every radius, a free vortex, so the
speed along the tube stays even. It turns against the clock, seen from where the air comes in: then the nut on its shaft, whose thread is a usual one, tightens itself.

| radius | of the blade | swirl behind it | air meets the blade at | leaves it at | blade ends at | air meets the vane at | vane ends at |
|---|---|---|---|---|---|---|---|
| 16.5 mm | 43.2 m/s | 26.2 m/s | 55.2° | 29.6° | 21.6° | 41.1° | -7.7° |
| 21.25 mm | 55.6 m/s | 20.3 m/s | 61.7° | 49.6° | 44.6° | 34.1° | -7.4° |
| 26 mm | 68.1 m/s | 16.6 m/s | 66.2° | 59.8° | 56.5° | 29.0° | -7.2° |

Angles from the axis. Blades and vanes end a few degrees further round than the air shall leave them, for it does not follow them all the way (Carter's rule). 13 blades with chords of
12 to 13.5 mm, 1.7 to 0.9 mm thick, 11 vanes of 18 mm along the axis: two prime numbers, so that no two blades pass a vane at the same time.

At the hub the wheel is loaded as far as one can hope: the air leaves a blade with 0.66 of the speed at which it met it, and de Haller asks for 0.72; Lieblein's diffusion factor
is 0.51, and 0.6 is where the flow lets go. So more than 55 W will not get into the air at 25 000 rpm. All of this is arithmetic; nobody has measured it.

**The bill** narrows from 22 cm2 at the outlet to 12 cm2. The 27 W that 50 % efficiency leaves of 55 W are 680 Pa at 146 m3/h, and 680 Pa drive air at 34 m/s: with 12 cm2 that is again 146 m3/h.
So the wheel meets the air as it was drawn for, and the jet has 34 m/s instead of 18 m/s in front of the open outlet. A narrower mouth would take air from the wheel until the flow lets go of
its blades. Six tongues, 0.25 mm wider than the ring they go into, hold it by friction, so it can be turned; how firmly depends on the printer.

**The cup** goes on the valve of a storage bag. Once the bag is empty nothing flows any more, and what a wheel of this speed can pull then is about 1 kPa, a guess; a vacuum cleaner pulls
fifteen times as much. So it takes the air out of a bag and does not press it flat. No air cools the motor and its board then either: see [below](#how-warm-the-motor-gets).
It hides the five lights from the front, so it is printed without colour and they shine through; whether one can still count them nobody has tried.

## The wheel must not break

It is the one piece that could hurt somebody. The program of the motor board stops asking for more at 26 400 turns a minute and lets go of the motor above 28 000; its wheel is
**PA12 from powder** (HP Multi Jet Fusion), made by a service, and of nothing else. One printed at home of ASA would, by the same sums, have to stay below 18 000, and warm below that.

What pulls at it is its own mass, by its drawing and 1.01 g/cm3, and a little of the air (0.02 Nm, 2 N):

| turns a minute | tips | a blade pulls with | root of a blade, pull alone | ring of the hub, by hand | most, finite elements |
|---|---|---|---|---|---|
| 26 400 | 72 m/s | 19 N | 1.1 MPa | 4.5 MPa | 6.5 MPa |
| 28 000 | 76 m/s | 22 N | 1.3 MPa | 5.1 MPa | 7.3 MPa |

By hand: the ring carries itself and the thirteen blades. The finite elements are 135 000 cubes of 0.35 mm, one material alike in all directions; on a disc clamped in its middle they give what the
formula says within 3 %. The most stands in the ring at the front of a blade, and at the edge of what the nut clamps; all but one cube in a thousand have less than 6 MPa. The windows in the disc have
round corners because sharp ones had more.

| what PA12 bears | | against 6.5 MPa |
|---|---|---|
| 47 ± 4 MPa across the layers, 49 along them, at room temperature | data sheet "PA12 Black" of Protolabs, December 2024, for HP 3D High Reusability PA12 | 7.2 times |
| half of that at 70 °C | an estimate, no table found | 3.6 times |
| 10 MPa for 1000 hours at 100 °C: it stretches by 4 % and does not break | [Moeskops and others, 2004](https://utw10945.utweb.utexas.edu/Manuscripts/2004/2004-07-Moeskops.pdf), for PA12 sintered by laser, a relative | 1.5 times |
| 27.7 MPa a million times, 19.1 MPa with a sharp notch, at room temperature | [Avanzini and others, 2022](https://doi.org/10.1016/j.ijfatigue.2022.106912), for this material | 4.3 times, 2.9 with a notch |

- **Starts.** Each one loads the wheel anew. Twenty a day for five years are 36 500: far below that million. For a warm wheel under repeated load I found nothing.
- **Creep.** 5 MPa stretch it by 1.6 % in 1000 hours at 100 °C, by the test above. That moves the tips by some 0.3 mm; 0.5 mm are free. A pack lasts less than half an hour at full speed.
- **Above 100 °C no source says anything.** The disc touches the bell of the motor, and in a warm room the bell may get there: see [below](#how-warm-the-motor-gets).
- **If it breaks all the same.** A blade has 0.13 g and flies with 56 m/s: 0.2 J. A third of the wheel has 1.8 J, its turning counted. Around it are 1.5 mm of PA12, the tube of the stator, and
  2 mm of PETG, the shell, nowhere less opposite the wheel; below, where the neck begins, only the tube, and behind it the closed neck. PA12 stretches by 9 to 12 % before it breaks, by the data sheet above: some 4 J for each cm3. If a
  strip twice as wide as the wall is thick gives way, a blade needs 0.5 J to get through the tube and a third of the wheel 1.6 J. So the tube alone should hold a blade and just fails to hold a third
  of the wheel; for that it takes the shell as well. How fast it is hit is left out. **Nobody has tried it.** Edge on, a blade is thin enough to pass between two arms of the guard, or between two vanes.
- **Therefore** the first run at full speed, and the first after each fall, is under a steel pot, with nobody near. A wheel with a crack, a white line or a nick goes into the bin.
- The washer below the nut spreads its force over 58 mm2; 1 Nm presses with some 17 MPa then.

## How warm the motor gets

By a sum of heat paths with many guesses in it, once the motor is as warm as it gets, which takes some two minutes:

| | loss | windings and base above the air | bell above the air |
|---|---|---|---|
| 26 400 rpm | 20 W | 43 to 120 K, 70 likely | 25 to 80 K, 45 likely |
| 12 A for good | 27 W | 60 to 165 K, 95 likely | 35 to 110 K, 60 likely |
| 20 000 rpm | 11.5 W | 30 to 75 K, 45 likely | 20 to 55 K, 30 likely |
| 8000 rpm | 3 W | 13 to 27 K, 20 likely | 9 to 19 K, 14 likely |

- The loss is that of the model of the motor board: its copper follows from the resistance its maker states, but 16 W of the 20 are iron and friction, taken from another motor of this size.
- The wheel surrounds the bell. So the stream takes little of the heat, some 0.08 W/K through 0.4 mm of air and the ring of the hub. Most has to leave with air that goes through the motor itself:
  0.15 to 0.5 L/s, if its base has openings as drawn here. Nobody has looked.
- **So the stator is of PA12, too**, and the spinner, which sits on the disc of the wheel. ASA gets soft from 86 °C on (data sheet of Prusament ASA, 20 May 2024), and nobody can promise that the base
  stays below that. PA12 bends at 95 °C below 1.8 MPa, but at 175 °C only below 0.46 MPa (the data sheet above); thrust and torque of the motor, 2 N and 0.02 Nm, make less than 0.2 MPa in seat and vanes.
- Four screws M3 hold the motor. Drawn up as one does in metal, their heads would press the warm plastic flat; hence only two fingers' worth, and thread lock.
- **When no air flows, nothing cools it**: a hand over the inlet, or the cup on an empty bag. 20 W warm the 32 g of the motor by 1.5 K each second. What protects the motor board feels the board, not
  the motor, and comes too late for it.
- **Therefore full speed has a limit** until somebody has [measured the bell](../../examples/blower/MEASURE.md): the program of the motor board counts the heat of the motor from current and speed, with
  13 J/K and 7 K/W, a little worse than the worst case above, and takes speed back from 75 K above its own thermistor on, and from 115 °C in any case. By its own count that is 38 s of full speed
  from cold, and some 18 200 turns a minute after that. At 115 °C the bell should have 85 to 90 °C with a stream, and 100 °C without one in a room of 40 °C.

## Air for the motor board

The board loses 1.9 W at full speed and 3.4 W at 12 A for good, and would reach some 114 °C at full speed in still air of 25 °C, by its own model. So some air goes backwards. Between the vanes it does
39 m/s, at the outlet 24, so the pressure is higher outside than behind the wheel. Through nine slots of 1.5 mm near the tip of the cone, 0.6 L/s come in, 1 % of the stream. The front plate of the
cone has nine holes of 2.5 mm, 3 mm in front of the six transistors and three shunts: jets of 14 to 15 m/s at 26 400 rpm, 11 at 20 000, 5 at 8000. The air leaves through the windows of the seat, past the
motor, and through the gap behind the wheel. By a formula for rows of jets (Martin, 1977; the holes sit a little closer than it was made for) 1.9 W then keep the board some 15 to 30 K above the air, 3.4 W
some 30 to 50 K. It costs 0.04 of 1.5 N of thrust. All of that is arithmetic with areas from the drawings; nobody has measured it. A tooth lets the cone go in one way only, so that holes and
transistors meet.

## Fingers

Measured on the drawings:

- Between two arms of the guard 4.6 mm are open, the same everywhere, for the arms are involutes of one circle. 75 % of the hole is free.
- The guard goes in with 30 degrees of a turn, and a tongue clicks behind an edge of the shell. Only a wire of 1.5 mm through the small hole in its rim lets it go.
- Behind the stator nothing turns. The blades end 45.7 mm behind the edge of the outlet, and no straight rod thicker than 4.4 mm gets to them between vanes, ring and hub.

## How they are printed

FDM, 0.2 mm layers, except the three pieces of PA12, which come from a service in one order. White, anthracite and orange are the colours of the duck.

| piece | colour | of | g | lies on the bed on | supports |
|---|---|---|---|---|---|
| `shell` | warm white #f4efe4 | PETG | 79 | the rear edge of its foot end, leaned back by 35 degrees | see below |
| `stator` | black | PA12 from powder | 20.3 | not at home; some 10 to 20 USD, an estimate | none |
| `impeller` | black | PA12 from powder | 5.4 | not at home: see [above](#the-wheel-must-not-break). Small pieces from 1 USD at [a service](https://jlc3dp.com/help/article/PA12-HP-Nylon), read on 27 December 2026, and shipping | none |
| `spinner` | black | PA12 from powder | 1.1 | not at home | none |
| `tail` | orange #f08a1c | ASA | 3.8 | its front plate | 2 mm high, under the shoulder of the rim |
| `guard` | anthracite | PETG | 6.6 | its face | under three lugs; the hollow for `core` spans 15 mm, which `core` hides |
| `lip`, `ring`, `core` | anthracite, `core` orange | PETG | 2.7, 0.2, 0.4 | their face | none |
| `strip` | anthracite | PETG | 0.1 | its back | none |
| `button` | orange | PETG | 0.5 | the end of its stem, in layers of 0.1 mm: its hollow face has to be on top | under its flange, 3 mm high |
| `lights` | clear | PETG | 0.3 | its back | under the bar |
| `tray` | anthracite | PETG | 11.3 | its lower side | under its rim, and up to the plate above the cells |
| `foot` | orange | PETG | 6.0 | its lower side | none |
| `bill` | orange | PETG | 35.7 | its six tongues, with a brim | none; its edge steps out by 1 mm above the ring |
| `cup` | natural, without colour | TPU 95A | 19.8 | its wide rim | under the three arms |

**The shell** is the only one of which everybody sees everything. Leaned back by 35 degrees it needs supports in four places: below its foot end, which the foot hides, in the seat of the guard,
in the bore, which the stator hides, and in the seat of the ring at the outlet. Tell the slicer to support only what hangs over by more than 53 degrees from the upright: of the skin itself
that is 0.4 cm2, at the lower rims of inlet and outlet. It is 170 mm high then and stands on an edge: give it a broad brim, or supports from the bed.
`nihilo solids` chooses by time and by supports and lays the shell flat in its `print.md`: 52 g of supports, and many of them on skin that everybody sees.

The wheel wants balance: turn it on its shaft before the spinner goes on, and take off a little from the blade that comes to rest below.
