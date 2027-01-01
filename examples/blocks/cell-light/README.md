# A light on a cell

A lithium cell that USB-C charges, its gauge, and a light that the program switches off when the cell is nearly empty. It is made of
two finished circuits of `registry/block`, `usb-c-5v` and `li-cell`, a regulator and a CH32V003.

    nihilo -C examples/blocks/cell-light fab

The whole `nihilo fab` passes (1 January 2027): three scenarios, and 342 attacks, of which 268 leave it unharmed and 69 disturb it until it has recovered. 5 were
not judged, for no scenario would notice a difference: a gauge at either end of what its datasheet allows and back (`cell.meter.deviation`, three attacks),
and a cell whose own protection opens early or late (`pouch.deviation`, two). The test of finished boards finds 78 % of 462 mistakes of assembly. One of five
devices costs 35.02 USD, cell included, without shipping and taxes.

**It has not been built.** And what one has to know:

- The cell is soldered in by its two leads, the plug cut off. Cut and solder one lead after the other, minus first: both in one cut short the cell. `+` and `-` are printed
  beside the holes. While 5 V are there nothing stops a cell the wrong way round or a pack of more volts.
- This cell has no thermistor, and the charger does not know how cold it is: its maker allows charging from 0 to 45 C only.
- No room was left for the printed names of 17 parts, R1, R2, R5, R7, C8 and others. The placement list and the pictures in `report/` have them.
