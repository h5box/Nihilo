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
12 to 13.5 mm, 1.6 to 1.1 mm thick, 11 vanes of 18 mm along the axis: two prime numbers, so that no two blades pass a vane at the same time.

At the hub the wheel is loaded as far as one can hope: the air leaves a blade with 0.66 of the speed at which it met it, and de Haller asks for 0.72; Lieblein's diffusion factor
is 0.51, and 0.6 is where the flow lets go. So more than 55 W will not get into the air at 25 000 rpm. All of this is arithmetic; nobody has measured it.

**The bill** narrows from 22 cm2 at the outlet to 12 cm2. The 27 W that 50 % efficiency leaves of 55 W are 680 Pa at 146 m3/h, and 680 Pa drive air at 34 m/s: with 12 cm2 that is again 146 m3/h.
So the wheel meets the air as it was drawn for, and the jet has 34 m/s instead of 18 m/s in front of the open outlet. A narrower mouth would take air from the wheel until the flow lets go of
its blades. Six tongues, 0.25 mm wider than the ring they go into, hold it by friction, so it can be turned; how firmly depends on the printer.

**The cup** goes on the valve of a storage bag. Once the bag is empty nothing flows any more, and what a wheel of this speed can pull then is about 1 kPa, a guess; a vacuum cleaner pulls
fifteen times as much. So it takes the air out of a bag and does not press it flat. No air flows past the motor then either: be brief.

## Fingers

Measured on the drawings:

- Between two arms of the guard 4.6 mm are open, the same everywhere, for the arms are involutes of one circle. 75 % of the hole is free.
- The guard goes in with 30 degrees of a turn, and a tongue clicks behind an edge of the shell. Only a wire of 1.5 mm through the small hole in its rim lets it go.
- Behind the stator nothing turns. The blades end 45.7 mm behind the edge of the outlet, and no straight rod thicker than 4.4 mm gets to them between vanes, ring and hub.

## How they are printed

FDM, 0.2 mm layers. White, anthracite and orange are the colours of the duck. PETG, and ASA for what stands in the warm air of the motor.

| piece | colour | of | g | lies on the bed on | supports |
|---|---|---|---|---|---|
| `shell` | warm white #f4efe4 | PETG | 79 | the rear edge of its foot end, leaned back by 35 degrees | see below |
| `stator` | #e9e2d4 | ASA | 22 | its outlet end: there tube, ring, hub and vanes begin together | under the seat of the motor |
| `impeller` | anthracite #3a3d42 | ASA | 5.5 | its front, the cup open above | under all blades. Better: a service that prints nylon in powder, which needs none |
| `spinner` | warm white | ASA | 1.7 | its rim | inside |
| `tail` | orange #f08a1c | ASA | 3.1 | its rim | 2 mm high, under the shoulder of the rim |
| `guard` | anthracite | PETG | 4.1 | its face | under three lugs; the hollow for `core` spans 15 mm, which `core` hides |
| `lip`, `ring`, `core` | anthracite, `core` orange | PETG | 2.7, 0.2, 0.4 | their face | none |
| `strip` | anthracite | PETG | 0.1 | its back | none |
| `button` | orange | PETG | 0.5 | the end of its stem, in layers of 0.1 mm: its hollow face has to be on top | under its flange, 3 mm high |
| `lights` | clear | PETG | 0.3 | its back | under the bar |
| `tray` | anthracite | PETG | 11.4 | its lower side | under its rim, and up to the plate above the cells |
| `foot` | orange | PETG | 6.0 | its lower side | none |
| `bill` | orange | PETG | 35.7 | its six tongues, with a brim | none; its edge steps out by 1 mm above the ring |
| `cup` | anthracite | TPU 95A | 19.6 | its wide rim | under the three arms |

**The shell** is the only one of which everybody sees everything. Leaned back by 35 degrees it needs supports in four places: below its foot end, which the foot hides, in the seat of the guard,
in the bore, which the stator hides, and in the seat of the ring at the outlet. Tell the slicer to support only what hangs over by more than 53 degrees from the upright: of the skin itself
that is 0.4 cm2, at the lower rims of inlet and outlet. It is 170 mm high then and stands on an edge: give it a broad brim, or supports from the bed.
`nihilo solids` chooses by time and by supports and lays the shell flat in its `print.md`: 52 g of supports, and many of them on skin that everybody sees.

The impeller turns 25 000 times a minute. What pulls at the root of a blade is 1.5 MPa and in the cup 2 MPa, by density and speed; layers of printed ASA bear 15 MPa or more, an estimate.
What shakes it is the balance: turn it on its shaft before the spinner goes on, and take off a little from the blade that comes to rest below.
