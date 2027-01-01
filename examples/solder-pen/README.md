# Solder pen

> "A soldering iron that I plug into the charger of my laptop. Hot before I have found the solder, asleep when I lay it down, and if its program
> hangs it must not burn my table. Tips that one can buy anywhere, a small display, plus and minus."

A pen for tips of the TS100 kind, 22 x 105 x 21 mm without the tip, at a USB-C charger of 65 W. It has never been built. Its board is routed and its
case drawn; **the whole `nihilo fab` has not passed yet.**

## What it does

| | |
|---|---|
| Heats | from 25 to 320 C in 10.5 s with a short tip of 6.2 ohm, in 17.5 s with a long one of 8.7 ohm, both at 20 V; then holds it within 2 C (simulated) |
| Solders | a joint that takes 30 W pulls the tip down by 35 C; when it is gone the tip gets 6 C too hot, a long one 13 C (simulated) |
| Chooses | 20, 15, 12 or 9 V: the most of which this tip does not take more than the charger gives. It measures the tip before |
| Waits | 150 C after half a minute on the table, off two minutes later. Taking it up or pressing a button wakes it; ten seconds after it began to wait it is ready again within 4 s (simulated) |
| Says | no tip, charger too weak, a broken switch, no sense of heat, cut off |

## What keeps it from burning something

Two switches stand in a row between the charger and the tip. The firmware has one, a transistor. The other, an electronic fuse that opens by itself at 4 A, belongs to a circuit that no program can speak to: it wants to
see the tip without voltage and below 460 C at least every 0.33 s. If it does not, a latch opens that fuse until the plug is pulled. So it ends

- a program that stands while it heats, and one that heats and heats,
- a switching transistor that no longer opens,
- a thermocouple or a heater that is broken, and an iron without a tip.

However it ends, less than 10 mA go through the tip from then on, less than a milliwatt, and from 300 C it is below 50 C after two and a half minutes (simulated, in air of 25 C).

One thing it cannot see: a thermocouple that is **shorted** and says "as cool as the handle" for ever. That only the firmware notices: full heat for four seconds and
nothing gets warm, or 60 degrees less from one tenth of a second to the next. At each start the firmware tries both switches, each alone.

**Not judged:** the switch of the cut-off shorted, which nobody is told before the next start, and then a short from the input to the output of the comparator, too. The simulation
was too slow for that pair, and `nihilo faults` gave it up.

## What is an estimate

- **25 uV for a degree of the thermocouple.** No maker tells it. All temperatures follow from it, those of the circuit, too: before it solders anything hold a
  thermometer to the tip.
- Where the contacts lie on the rod of the tip: measured in a picture that PINE64 has published, half a millimetre more or less. Hold yours to the board first.
- The clips are made for fuses. Their maker tells 20 milliohm for a contact, and no current; 85 C is the most that they bear, and how warm the tip makes them nobody
  has computed.
- Heat capacities and losses of the tip were fitted to the four heating times in Miniware's manual of the TS100, within 7 %. Those of a short tip are
  less by its weight.
