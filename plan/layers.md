# Layers (`layers`)

Router, placer and heat wait for the split of `Layer`. It comes first, alone and fast.

1. **S0, contract C8**: `Face` for the side of a part, `Copper(u8)` for a layer of copper, in all crates.
   With two layers every file of the sample and of the test boards stays the same to the byte: that is
   the test. Hand over at once.
2. **Stack-ups and four layers** in everything that is written: Gerber with its attributes, drill,
   KiCad board, order, price, drawing, picture, rules for inner copper. The stack-ups are the factory's.
   Ground on layer 2, supply areas on layer 3, vias go through.
3. **Classes of nets** in the source: `amps`, `volts`, pairs with their ohms; width and gap follow from
   stack-up, copper and heating, and say why. Distances by voltage.
4. **Outlines**: circle, polygon with arcs, cut-outs and slots, mounting holes on a circle; case, jig,
   placement, pours and rules follow (about 37 files read width, height and corner today). The joint
   board is round with a hole in the middle.
5. Six layers. Thermal pads with vias on every layer. Copper of 2 oz outside.
6. Orders of several boards of a machine, each with its number of pieces, one table of prices.

Judge from the first hour on is KiCad, `crates/nihilo-fab/tests/kicad`: no finding of its own and the
same netlist. Reading back boards of four layers is not asked for; D005 stays.

Proof: a board with ESP32-C3-MINI-1 and one with a power stage, four layers, no finding of ours or of
KiCad's; prices compared with what the factory publishes, and an estimate called an estimate.

Facts: `plan/facts/boards.md`, sections 1 and 2.
