# A light on a cell

A lithium cell that USB-C charges, its gauge, and a light that the program switches off when the cell is nearly empty. It is made of
two finished circuits of `registry/block`, `usb-c-5v` and `li-cell`, a regulator and a CH32V003.

    nihilo -C examples/blocks/cell-light fab

It has not been built.

Draft: `nihilo fab` finds what it does not survive (R003): the cell plugged in the wrong way round, 9 V or 12 V in its place, and
the minus wire of the cell on 5 V. Each time the charger's pin for the cell gets less than -0.3 V or more than 5 V, for nothing stands
between the plug and the charger.
