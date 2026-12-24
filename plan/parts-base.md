# Parts platform (`parts-base`)

Everybody who writes a part waits for you: five sessions at once. Deliver in small pieces, each as
soon as it is green, the first within ninety minutes.

## First

1. **Interfaces and classes.** All names of contract C2 in `Interface`, each role with its direction
   and whether it must be wired; classes `motor servo battery gear bearing cable relay crystal
   module` with their letters. Every crate compiles, `nihilo add` knows them.
2. **Catalog columns** may stand wherever a number stands: ratings, limits and levels of pins,
   parameters of `model`, size of the body. A family of transistors, regulators or amplifiers becomes
   one part with rows.
3. **Footprints.** `quad`, `sot` and `grid` beside `dual`, given by body, pitch, span and lead as the
   datasheet draws them; thermal pad with windows in the paste, vias and their drill. A footprint can
   live in a package of its own and be used by others. Lands by IPC-7351: with the smallest and largest
   span `L`, lead `T`, width `W`, tolerances F 0.1 and P 0.05, and the goals toe, heel, side (0.35 0.35
   0.03; at pitches up to 0.5 mm 0.35 0.35 -0.02; without leads 0.3 0 -0.04):
   `Smin = Lmin - 2 Tmax`, `Smax = Lmax - 2 Tmin`, `c = sqrt(CL^2 + 2 CT^2)` with the tolerances CL, CT,
   `Sr = Smax - ((Smax - Smin) - c) / 2`, `Z = Lmin + 2 toe + sqrt(CL^2 + F^2 + P^2)`,
   `G = Sr - 2 heel - sqrt(c^2 + F^2 + P^2)`, `X = Wmin + 2 side + sqrt(CW^2 + F^2 + P^2)`, Z and G rounded
   to 0.1, X to 0.05; pad from G to Z, X wide. This agrees with KiCad's SOIC-8, SOIC-16, LQFP-48, LQFP-64,
   TSSOP-20, QFN-24 and SOT-23-5 within 0.013 mm in place and 0.075 mm in size.
4. **Tests beside packages**, contract C1: `test/` is neither embedded nor hashed; one test program runs
   them all in parallel, `NIHILO_PACKAGES` picks some, so that GitHub can cut the work in pieces. It
   compares `pins.csv` with the package and refuses: a number without its document, a price without
   date, a copy that carries the number of the original, a file with a mark of KiCad or EasyEDA. Move the
   tests of today's packages there from `native/tests/models.rs` where that loses nothing.
5. **Off-board parts** with `supplier` and `mass`.
6. **`docs/PARTS.md`**: one page that says how to add a part, with one example of each kind. It comes
   with the first delivery and stays right; it is what outsiders will read, too.

## Then

- Group 1 of the list, `plan/lists/parts-base.txt`.
- `check` learns what the new interfaces need: a select line that is defined while the chip sleeps, the
  two terminating resistors of CAN and the bias of RS-485, a pull-up on a half-duplex wire, a gate that is
  held off until its driver lives, bootstrap capacitors, load capacitors of a crystal, current through
  the pins of a connector, unused inputs of logic, polarity of a battery. Each rule with a device that
  breaks it and one that does not.
- An agent finds parts by what they can do: `nihilo parts "transistor volts>=60V amps>=20A"` lists number,
  key values, price, stock class; the same through MCP.

## Proof

Swap two pins, mirror a footprint, change a limit by a factor of ten in a copy of every package: the
tests catch it, or the report says which of these they cannot catch.
