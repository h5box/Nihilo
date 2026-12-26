# A page on which one can drive the toy car

`examples/blind/turtle-car/car` on a school desk, in a page that opens on a phone: one presses the arrows on it, then start, and it walks them, ten centimetres and ninety degrees at
a time. It stops by itself at the edge of the desk, in a hand, when somebody holds a wheel and at the charger, says why and shows its red lamp. Like the page of the sentinel beside it
it judges nothing, it shows what a product would be like. Made by hand on 26 December.

`out` is the page without the five files that are made: `car.wasm` (its program and its world), `car-shape.txt` (its bodies with their light), `car-board.webp`, `car-board-light.webp` and
`car-floor-light.webp` (the picture of the board, and tables of light).

| file | what it is |
|---|---|
| `out/car.html`, `car.css` | words, keys, the row of steps |
| `out/car.js` | what hands do, where the eye goes, what the car says, programs that press the keys themselves |
| `out/car-stage.js` | the picture: WebGL2, no library; colours, light, desk, car, things |
| `out/car-paper.js` | the sheet of paper with its drawings, painted when the page opens |
| `out/car-things.js` | star, small stars, pencil, eraser, paper tape, clothes peg, plug and cable |
| `out/car-sound.js` | buzzer, gears, clicks |
| `out/car-world.js` | gives the car's program time and hands, reads where it stands, what it shows, says and plays |
| `src/world` | the calculation around that program |
| `src/car.mjs`, `mesh.mjs`, `light.c`, `pack.mjs`, `pictures.py` | bodies, light and pictures |

## The car's mind and its world

The program is `fw/main.c` as it stands in the example, with the drivers of the button and the buzzer from their packages. For the sentinel the simulator itself was compiled for the page, and runs
the chip's machine code. Here that would be too slow: motors, gears, tyres and light barriers cost it about three times the clock. So the C source is compiled for wasm32 and
its `hal.h` ends in 480 lines (`src/world/world.c`) that reckon the rest: motors with resistance and voltage constant, gears that hold harder at rest than they take while they turn, tyres
that slip, a rear foot that rubs, four eyes at the edge, a gyro that is late and noisy, a cell. They are the equations of the fast world with which the car was judged, and each
visit builds another car within the tolerances of its parts.

Time passes only inside of the hal: when the program sleeps for a millisecond the world goes on by one. When the time that a picture has given is used up, Binaryen's Asyncify folds the
program's stack away and unfolds it for the next picture; not a line of the program had to change for that. A second of the car costs about 3 ms.
What this leaves out: the time that the chip itself needs for reckoning, and everything on the board that is neither pin nor sensor.

`test/world.mjs` lets twelve cars walk a square and come back within 2 cm and 5 degrees, drives over every edge, lifts, holds, charges, and lets it fall asleep.

*How the program could know:* pins, keys, lamps and sensors stand in the source, so the program could write such a `hal.h` for any device. What is missing is a small form of motor, gear and
tyre that is fast enough: that is the work of `plan/small.md`.

## The car

`src/car.mjs` takes the small parts of the board from the 3D page (`nihilo view`, read by `../src/meshes.mjs`) and adds by hand what that page does not hold, to the measures of the
assembly sheet: gear motors as one buys them, printed seats, ties, wheels, axles, slotted discs, cell with its straps and foam, plug and wires, feet, caps on the keys. Of the page's own bodies only the
stand-ins for motor seats, straps, feet and cell are left out, and the test points (flat, they are in the picture of the board). 92 000 triangles, of which 71 000 can be seen
from outside; `light cull` finds them with rays, the others are dropped. Eight things move by themselves: six keys, and each wheel with its axle and disc.

The board is one flat face with the picture on it. The picture has a margin of 1 mm on all sides. The shader reads the stuff from its colours: neutral and light is tinned
copper and shines, white is print and does not, dark is a hole; where green changes, copper ends, and the surface gets a small step there. That makes it look like a board and not like a
photograph of one.

## The light

Worked out once, by rays, before the page is ever opened (`src/light.c`, a minute or two on three cores), and not at the visitor's:

- for each corner of each body: how much it sees of the room above, of the table below, and of a window that stands in 16 directions around the car;
- for each half millimetre of the board the same (`car-board-light.webp`, 17 tables side by side);
- for the table around the car (380 x 380 mm, 2 mm apart), with the window in 32 directions, once with the car standing and once with the car 45 mm higher (`car-floor-light.webp`);
- around each wheel, for places instead of corners, because its corners move.

A picture then mixes the two tables that lie beside the way the car is turned. So the shadow turns and moves with the car, is as soft as that of a real window, gets paler and wanders
off when a hand lifts the car, and costs six looks into a small picture for each dot of the desk. By night the light comes from a lamp on the desk, seen from the car in another
direction wherever it drives; the same tables serve.

Nothing is drawn while nothing moves. The picture has at most two dots for a pixel of the page, and never more than 3.2 million.

## The desk

The wood is one picture of 2048 x 2048 for the whole desk (glued strips of oak, made by the graphics card when the page opens) and a second one with fibres and pores that repeats every
300 x 150 mm: the first alone is soft when one comes close. The sheet is painted into a canvas, five or 3.6 dots for a millimetre. The squares under the words of the page (at the first look, looked
at from 360 to 1920 pixels wide) and those that 走个正方形 walks through have no drawing. Afterwards the words go while a drawing or the car lies under them. Whether they are dark or light is decided by the
picture itself: once the eye has nearly come to rest the page reads the dots behind them (`brightness` in `car-stage.js`); while it moves an estimate from the place on the desk does, because reading makes the
graphics card wait.

## The steps and the car

The page knows only what the car says and what its lamps do: `+F 3` makes the third arrow, `go`, `done`, `stop 2: ...` mark the row, and between `go` and `done` each time
the lamp of an arrow goes on the next step has begun. The programs (走个正方形, 去桌边, 去找星星) press the same keys as a finger, 95 ms down and 150 ms up in the time of the car, so none is missed on
a slow machine. At the charger the car says `off` after ten seconds and only sleeps: its steps stay in the row, any key wakes it, and `unplugged, steps: 3` says that it still has them. Without the cable `off`
means dark and forgotten. 去找星星 looks for the fewest keys (turning costs a little more than walking). If the car does not stand in the middle of a square, a hand puts it there first.

Time: each picture gives the car the milliseconds since the last one, in pieces of at most 100. A page that is not visible stops the clock.

## What is not computed

Pencil, eraser, tape, peg, cable and star are not known to the calculation: the car drives over them. The peg stands for the fingers that hold a wheel. The print on the cell (18650,
2600 mAh, 3.7 V) is what the list of parts asks for; the wheels and motors are drawn after those that everybody sells, not after a measured one. The rings that rise from the buzzer while it sounds are there to
show where the sound comes from. The timbre of the buzzer and all of the sound of the gears are made up; the pitch of the gears follows the wheels (48 turns of the motor for one of the wheel, six clicks of the
brushes for one of the motor). A line behind the car shows its way: the car itself has no pen.

## Found on the way

- A curve through points that lie 10 mm and 400 mm apart makes loops at the short pieces unless its time goes with the root of the distance (cable).
- 96 rays to the window leave steps in a soft shadow. A blur of one cell of the table takes them away.
- Three classic scripts share one space of names: `LAMPS` was already taken by `car-world.js`.

- A curve that is flat at one point and falls steeply before it dips below that point afterwards: the cable lay inside the desk, and only its shadow was seen.
- Two rings of 40 and of 95 corners do not meet; one sees the light through the seam. A strip of the same stuff lies under it now.
- With `out` instead of `centroid out`, dots at the edge of a body take a direction from beyond the edge and glitter.
- A glow on a lamp that lies on the board must float a little before it, or the board cuts it in two.

## Measured, and not measured

On four shared cores without a graphics card (WebGL in software): the car is on the screen 0.5 to 0.9 s after the page was asked for, from the same machine; a picture costs 2.4 ms of script, a second of the car's
time 3 ms; about ten pictures a second are drawn while something moves, and none while everything stands; the car's clock keeps to that of the wall all the same. All files together have 2.85 MB. The three
notes at the end of a walk come out at 2100, 2625 and 3150 Hz (looked for in steps of 25 Hz; the program asks for 2093, 2637 and 3136), 47 ms after the car plays them, 40 of which are deliberate.
How many pictures a second a phone draws has not been measured: there was none. Nobody has listened to it either.

## How to build it

In a copy of the device, `nihilo view` writes `build/view.html`; `nihilo draft` writes `build/draft/board-top.png`, about ten dots for a millimetre. Both go into a directory `given`. Then, here:

    sh src/world/build.sh ../../../examples/blind/turtle-car/car/fw/main.c ../../../registry/switch/ts1187a ../../../registry/sounder/mlt8530 WASM_OPT out/car.wasm
    clang -O3 -march=native -ffast-math src/light.c -o work/light -lm -lpthread
    node src/car.mjs given/view.html work
    node src/pack.mjs work work/light out
    python3 src/pictures.py given work out
    node test/world.mjs
    node test/play.mjs [PICTURES]

`WASM_OPT` is the program `wasm-opt` of Binaryen (134 was used). `clang-18` needs `wasi-libc` and the runtime for wasm32 (`libclang-rt-18-dev-wasm32`). `pictures.py` needs numpy and Pillow, `play.mjs` Playwright.
