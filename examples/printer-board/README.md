# Printer board

> "The board for a small 3D printer: silent motors, a hot end, a heated bed, and it takes G-code from my computer. If a thermistor falls out or the
> program hangs, nothing may burn."

24 V from a supply that one buys ready-made, four motors, two heaters, two fans, three end switches, USB-C. It has never been built, and its board is
**not drawn yet.** It has no display and no card: a computer sends the G-code line by line, as OctoPrint or Pronterface do.

## What keeps it from burning something

Both heaters get their 24 V through one transistor, which belongs to a circuit beside the program:

- a pin has to move all the time, or that transistor opens within half a second,
- a nozzle above 283 C, a bed above 129 C, and a thermistor that is shorted or broken open it at once, whatever the program says.

What the circuit cannot see, the program does: a thermistor that has come out of its block and hangs in the air (heats and does not get warmer), one that says
too much, a driver that no longer answers, motor wires that are shorted. It stops everything then and says why until it is started again.

## What is an estimate

Heat capacities and losses of hot end and bed, the masses on the belts and the friction in `hw/main.nhl`. The motors are those of the drawing 17HS19-2004S1 of
STEPPERONLINE; the board gives them 0.77 A rms of their 2 A.
