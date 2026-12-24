# Current and heat (`power-physics`)

Boards that carry 20 A at 24 V and drive motors. You own `crates/nihilo-physics`.

1. **N sheets of copper** with vias between them as soon as `layers` has split the type; until then the
   formulas in new files. Every net with a stated or simulated current, not only supplies: drop, current
   density, heat, vias one by one.
2. **Losses** of transistors, inductors, shunts, connectors and cables from what the simulation measured or, where it
   averaged, from the formulas: conduction with its temperature, switching, gate, dead time, recovery.
   Heat into inner layers, through thermal pads and vias, into a heat sink or a housing.
3. **The hot loop**: its inductance from the layout, and what overshoot that means at the drain against the
   rating.
4. **Shunts**: the voltage between the taps against I times R from the solved field; more than 1 % is a finding.
5. **Distances by voltage**, together with `layers`: 0.65 mm bare and 0.3 mm under mask for 31 to 100 V.
6. **Pulses**: how long a short circuit may last before copper, bond wires or a transistor give up;
   temperature after a stall of some seconds, not only at rest.
7. The motor and the joint: winding, housing, structure as nodes that the board shares.

Each formula with its source and range; each solver against a referee: a closed solution, scikit-fem,
ngspice. A result that rests on an estimate says so.

Facts: `plan/facts/boards.md`, section 3; `plan/facts/robots.md`, sections 3.2 and 4.1.
