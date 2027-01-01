# Make a duck

![The duck](pictures/duckling.png)

Fourteen servos, a main board, a very small computer and {pieces} printed parts. It weighs some 2.8 kg, walks ahead, turns on the spot, and lies down by itself before it is switched off.

**Nobody has made one.** Every step was computed and tried in the simulator; nothing of it has been printed, no board has been built, no duck put together. If something is not as it is written: stop, do not force it, and say what you saw.

{board}

| | what | where |
|---|---|---|
| 1 | **Buy.** First one servo and a few screws; the rest after "one shank first" below | [What to buy](buy.html) |
| 2 | **Print.** One shank first, then everything: {beds} beds, some {hours} hours of one printer | [Printing](print.html) |
| 3 | **The main board.** A factory makes it; somebody who knows electronics writes its program once and tries it on the table{test} | [The board](board.html) |
| 4 | **Numbers for the servos, the card of the small computer.** Both before anything goes together: later no hand gets there | [First steps](first.html#1-numbers-and-middles), 1 and 2 |
| 5 | **Put it together.** {steps} steps on {pictures} pictures; it works on a telephone, and remembers what is ticked | [Steps](steps.html) |
| 6 | **Try the joints, put the legs right, press LEVEL, walk** | [First steps](first.html#3-are-all-fourteen-there), 3 to 7 |

## One shank first

It costs little, and says earliest whether the sizes are right:

1. Buy one servo, print three parts: [the spacer of the leg](print/LegSpacer.stl), [its left sheet](print/KneeToAnkleLeftSheet.stl), [its right sheet](print/KneeToAnkleRightSheet.stl). Less than two hours.
2. Measure how deep the screw holes in the case of the servo are. We reckoned with 5 mm, which its maker does not say, and some screws go in by just that. Less than 5 mm: do not buy the other screws yet, and say what you measured.
3. Put it together by the [steps](steps.html) "Spacer with its inserts" and "Left shank": four inserts, four screws M3x6, four M2x6.
4. All screws hold, the sheets lie flat, the disc still turns by hand: the sizes are right. Buy and print the rest.

## Take care

- **Batteries burn.** Only a pack of three cells with a protection of its own, only a charger of 12.6 V for lithium cells. Solder one wire of the battery at a time, with the other one covered.
- **The wrong way round destroys things.** Look twice how the small computer goes onto the board, and measure the servo cables when they come: see [the board](board.html) and [what to buy](buy.html).
- **Joints pinch.** No fingers in hips, knees and feet while it has a supply. The button on its back works at any time: within 0.1 seconds all joints are limp, so hold the duck first.

The skeleton is that of the public Open Duck Mini v2 (Apache-2.0); shells, main board, programs and these pages are new, under the same licence.
