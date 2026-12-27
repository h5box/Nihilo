# A hand blower

A fan in a short tube on a handle: dust out of a keyboard, snow off a car, a breeze while one waits. A wheel of 52 mm on a motor 2306, three cells 18650, USB-C, one button and five lights.
66 x 73 x 169 mm. A bill makes its air faster where dust is, and a soft cup takes the air out of a storage bag. **Nobody has built it yet**, and nobody has measured what it blows.

    nihilo -C examples/blower check          # does every piece get to its place, does every screw find its thread
    nihilo -C examples/blower view --page    # the machine to turn and to take apart, one file for any browser
    nihilo -C examples/blower solids --words words.zh.csv    # what to print and to buy, and how it goes together, with pictures, in English and Chinese

x points to the right, y the way the air goes, z up; 0 is the middle of the foot. The printed pieces are in `skins/`; [plan/blower](../../plan/blower/README.md) draws them and says how to
print them.

## How it is made

- **In the tube**, one behind the other: guard, spinner, wheel, motor, stator, the round board of the motor, cone. The stator is the tube itself with eleven vanes; it slides into the shell from
  behind, and the guard closes it with a click.
- **In the handle** a tray holds the cells and the board of the handle. It goes in from below, and the foot closes it.
- The wires to the motor board run through the lowest vane, which is thicker and hollow.
- **The shell is printed leaned back by 35 degrees**, on the rear edge of its foot end, 170 mm high. All supports then end where foot, guard, stator or the ring of the outlet cover them, but
  for 0.4 cm2 of skin. `build/solids/print.md` lays it flat, for it looks at time and supports only; that needs 52 g of supports, many of them on skin that everybody sees.
  [plan/blower](../../plan/blower/README.md#how-they-are-printed) has the other pieces.
- Nine screws. Two of them can be seen, from below.
- What each piece must keep away from fingers is in [plan/blower](../../plan/blower/README.md#fingers), measured on the drawings.
- The tray keeps the strips on the cells apart with walls and has a floor of its own above the foot, so the foot pinches no wire. The sheet between cells and board is no option: the can of
  a cell is its minus.

## If it falls

The foot and the shell hold the rim of the tray between them all around. So the cells push against shell or foot themselves, and the two screws M2.5 only pull the foot, 6 g, after the shell. Each
has 5.6 mm of thread in the plastic. With half of 15 MPa between the layers of a print, an estimate, one holds some 330 N; the foot alone pulls with 120 N if a floor stops it with 2000 g. That
is arithmetic; nobody has dropped one.

## What is a guess

- **Weight.** `check` finds 328 g. Of that the cells are 141 g and the motor 32.5 g, by their makers. The printed pieces are counted full; with 15 % inside the shell weighs some 14 g less. The two
  boards, 5 g and 6 g, and the nut are estimates. Screws, wires and strips are not counted: some 12 g, an estimate.
- **The motor.** Its maker gives diameter, height, shaft and the pattern of its screws. The diameter of its base, 26 mm, the depth of its threads, 3 mm, and where its wires come out are guesses:
  measure them before you print the stator.
- **The air**: the blades were drawn for 55 W at the shaft at 25 000 turns a minute and 30 m/s in the tube. More than 55 W will not get into the air: at the hub the air leaves a blade with 0.66 of
  the speed at which it met it, and de Haller's rule asks for 0.72. That is arithmetic, not a measurement.
- **Inertia**: impeller, spinner and nut have 1.78e-6 kg m2, by the drawings. That of the bell, 2.5e-6, stands in the package of the motor in `drive/` and is an estimate.
- **Heat**: ASA was taken for all that stands in the warm air of the motor. How hot its base gets nobody has said.

In this source two solids still stand for the two boards.
