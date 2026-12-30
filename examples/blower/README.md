# A hand blower

A fan in a short tube on a handle: dust out of a keyboard, snow off a car, a breeze while one waits. A wheel of 52 mm on a motor 2306, three cells 18650, USB-C, one button and five lights.
66 x 73 x 169 mm. A bill makes its air faster where dust is, and a soft cup takes the air out of a storage bag. **Nobody has built it yet**, and nobody has measured what it blows.

    nihilo -C examples/blower check          # does every piece get to its place, does every screw find its thread, does every wire fit its hole
    nihilo -C examples/blower sim first-press    # a press on the button, and the fan turns; both programs run in full, so it is slow
    nihilo -C examples/blower view --page    # the machine to turn and to take apart, one file for any browser
    nihilo -C examples/blower solids --words words.zh.csv    # what to print and to buy, and how it goes together, with pictures, in English and Chinese

x points to the right, y the way the air goes, z up; 0 is the middle of the foot. The printed pieces are in `skins/`; [plan/blower](../../plan/blower/README.md) draws them and says how to
print them.

## How it is made

- **In the tube**, one behind the other: guard, spinner, wheel, motor, stator, the round board of the motor, cone. The stator is the tube itself with eleven vanes; it slides into the shell from
  behind, and the guard closes it with a click.
- **In the handle** a tray holds the cells and the board of the handle. It goes in from below, and the foot closes it.
- **Two boards**, each a device of its own with its own tests: [grip/](grip/README.md) in the handle charges and protects the cells, reads the button and says how fast; [drive/](drive/README.md)
  behind the motor turns it. Two wires of 0.75 mm2 and five thin ones join them, soldered into holes at both ends. They run through the lowest vane, which is thicker and hollow.
- **The shell is printed leaned back by 35 degrees**, on the rear edge of its foot end, 170 mm high. All supports then end where foot, guard, stator or the ring of the outlet cover them, but
  for 0.4 cm2 of skin. `build/solids/print.md` lays it flat, for it looks at time and supports only; that needs 52 g of supports, many of them on skin that everybody sees.
  [plan/blower](../../plan/blower/README.md#how-they-are-printed) has the other pieces.
- Nine screws. Two of them can be seen, from below.
- **Wheel, spinner and stator are of PA12 from powder**, made by a service in one order, never printed at home: the wheel turns up to 26 400 times a minute, and it may get warm.
  [What it bears, and what happens if it breaks](../../plan/blower/README.md#the-wheel-must-not-break), stands with the drawings. The first run, and the first after a fall, is under a steel pot.
- Some of the air comes back in through the slots of the cone and blows onto the transistors of the motor board.
- What each piece must keep away from fingers is in [plan/blower](../../plan/blower/README.md#fingers), measured on the drawings.
- The tray keeps the strips on the cells apart with walls and has a floor of its own above the foot, so the foot pinches no wire. The sheet between cells and board is no option: the can of
  a cell is its minus.

## What a powder printer has to make

One order, all of PA12, HP Multi Jet Fusion, dyed black, neither filled with glass nor smoothed:

| file | pieces | cm3 each | USD, an estimate |
|---|---|---|---|
| `skins/stator.stl` | 1 | 20.1 | 10 to 20 |
| `skins/impeller.stl` | 2, one to spare: a nick or a fall may cost one | 5.3 | 3 to 5 each |
| `skins/spinner.stl` | 1 | 1.1 | 1 to 3 |
| together, without shipping | | | **17 to 33** |

Nobody has asked for an offer. Only that small pieces begin at 1 USD is from [the page of a service](https://jlc3dp.com/help/article/PA12-HP-Nylon), read on 27 December 2026. Measure the motor first
([line 1](MEASURE.md)): its base decides how the stator looks inside.

## If it falls

The foot and the shell hold the rim of the tray between them all around. So the cells push against shell or foot themselves, and the two screws M2.5 only pull the foot, 6 g, after the shell. Each
has 5.6 mm of thread in the plastic. Between its layers printed PETG bears 18 ± 4 MPa (data sheet of Prusament PETG, 16 February 2022); if a thread bears half of that, one holds 300 to 480 N; the foot alone pulls with 120 N if a floor stops it with 2000 g. That
is arithmetic; nobody has dropped one.

## What is a guess

Nearly all of it. [MEASURE.md](MEASURE.md) is one page with what to measure on the first one built, and where each number goes.

- **Weight.** `check` finds 338 g. Of that the cells are 141 g and the motor 32.5 g, by their makers. The two boards, 4 g and 8.4 g, are reckoned from their volumes, the nut is an estimate. Screws, wires
  and strips are counted with 12 g, an estimate. The printed pieces are counted full; with 15 % inside the shell weighs some 14 g less. So expect 325 to 340 g.
- **The motor.** Its maker gives diameter, height, shaft and the pattern of its screws. The diameter of its base, 26 mm, the depth of its threads, 3 mm, and where its wires come out are guesses:
  measure them before you print the stator.
- **The air**: the blades were drawn for 55 W at the shaft at 25 000 turns a minute and 30 m/s in the tube. More than 55 W will not get into the air: at the hub the air leaves a blade with 0.66 of
  the speed at which it met it, and de Haller's rule asks for 0.72. That is arithmetic, not a measurement.
- **Inertia**: impeller, spinner, washer and nut have 1.63e-6 kg m2, by the drawings. That of the bell, 2.5e-6, stands in the package of the motor in `drive/` and is an estimate.
- **Heat of the motor board**: at full speed and in a room of 40 °C `nihilo` gets it to 78 °C, if 0.9 m/s of air pass along it. That is half of what
  [the drawings give](../../plan/blower/README.md#air-for-the-motor-board), and nobody has measured it. Without any it would pass the 105 °C that it bears after some minutes; from 90 °C on it takes itself back.
- **Heat of the motor**: 20 W at full speed, most of it a guess. Its bell comes to 25 to 80 K above the air, [by a sum with many guesses](../../plan/blower/README.md#how-warm-the-motor-gets). Above
  100 °C nothing is known of the wheel that sits on it: measure that first. Until then the program allows some 38 s of full speed from cold, and some 18 200 turns a minute after that.

**With the cup on a bag that is already empty no air flows, and nothing cools motor and board.** At full speed the motor may get too hot within a minute. So go on at a low speed, and switch off
when the bag stops shrinking. The motor board takes itself back when it gets warm itself; it does not feel the motor.

## What the scenarios play

Both boards with their own programs, the cells, the wires and the motor with its wheel, from the button to the speed: `first-press`, `levels` (8000, 12 000, 16 000 and 20 000 turns a minute),
`turbo` (held, as fast as it may) and `order-wire-breaks` (the motor board lets go by itself). What goes wrong on each board alone is played in `grip/` and `drive/`.
