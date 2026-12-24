# Solver (`reader-sim`)

You know the solver. Finish the readings above the supply first and hand them over, then contract C12.

1. Elements in the order in which others need them: `bridge` (averaged in `fast`, switching in `exact`; two
   transistors in series with a gate driver that tells its duty become one), `pmsm` and `dcmotor` joined to a shaft
   (contract C6), `sense` and `opamp`, `npn`/`pnp`, `battery`. Names, terminals and parameters in `ElementKind` at
   once, so that packages can be written; the first working `bridge` and `pmsm` by the evening.
2. Each is compared with ngspice (switching bridge and motor as behavioural sources there), the averaged
   with the switching one: currents within 2 %, losses within 5 %.
3. Several circuits in one process, joined by cables with resistance and inductance (`runtime` steps them).
4. Speed: a 20 kHz current loop with averaged bridge must not cost more than its firmware. What stands still costs
   nothing.
5. Circuits of 100 to 400 parts, with blocks that hardly touch each other solved apart.
6. The remaining points of your own list.
