# Solder pen

> "A soldering iron that I plug into the charger of my laptop. Hot before I have found the solder, asleep when I lay it down, and if its program
> hangs it must not burn my table. Tips that one can buy anywhere, a small display, plus and minus."

A pen for tips of the TS100 kind at a USB-C charger of 65 W. It has never been built, and **its board and its case are not drawn yet.**

## What it does

| | |
|---|---|
| Heats | from 25 to 320 C in 18 s at 20 V, then holds it within 2 C (simulated, with a tip of 8.7 ohm) |
| Chooses | 20, 15, 12 or 9 V: the most of which this tip does not take more than the charger gives. It measures the tip before |
| Waits | 150 C after half a minute on the table, off two minutes later. Taking it up or pressing a button wakes it |
| Says | no tip, charger too weak, a broken switch, no sense of heat, cut off |

## What keeps it from burning something

Two transistors stand in a row between the charger and the tip. The firmware has one. The other belongs to a circuit that no program can speak to: it wants to
see the tip without voltage and below 460 C at least every 0.33 s. If it does not, a latch opens that transistor until the plug is pulled. So it ends

- a program that stands while it heats, and one that heats and heats,
- a switching transistor that no longer opens,
- a thermocouple or a heater that is broken, and an iron without a tip.

One thing it cannot see: a thermocouple that is **shorted** and says "as cool as the handle" for ever. That only the firmware notices: full heat for four seconds and
nothing gets warm, or 60 degrees less from one tenth of a second to the next. At each start the firmware tries both transistors, each alone.

## What is an estimate

- **25 uV for a degree of the thermocouple.** No maker tells it. All temperatures follow from it, those of the circuit, too: before it solders anything hold a
  thermometer to the tip.
- Where the contacts lie on the rod of the tip. Measure yours.
- Heat capacities and losses of the tip were fitted to the four heating times in Miniware's manual of the TS100, within 7 %.
