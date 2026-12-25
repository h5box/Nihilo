# Structure (`solids`)

Parts that carry load: brackets, links, housings, gears. New crate `nihilo-solid`; `nihilo-mech` is
yours as well.

1. **Two hours of trial**: the crate `arris` (MIT/Apache-2.0, Rust without `unsafe`, first released in
   September 2026) behind an interface of our own. A bracket with four holes and fillets, a link with a
   bearing seat cut from the second side, a motor flange. It passes if all volumes agree with closed formulas
   to 1e-6, OpenCASCADE reads the STEP as one valid solid of the same volume, and two runs give the
   same bytes. Otherwise today's kernel of stacked slabs grows by what is missing. Decide, write it down,
   go on.
2. **Shapes in the source** that an agent gets right: declarative, every feature has a name, no picking of
   faces by number; interfaces come from packages: bearing 6811, flange of a servo, face of a motor,
   threaded insert M3, nut trap. An error names the feature.
3. **Three ways to make it**, each with the rules of its maker and a price: printed, milled, cut and bent
   from sheet. STEP and STL.
4. **Mass, centre, inertia** exactly, from the solid and the parts in it: `dynamics` needs them.
5. **Cycloidal gear** 15:1 for machine B, printed, with 6811 bearings; profile, eccentric, rollers, tolerance
   of the printer; backlash and strength by formula; then a planetary stage and a belt.
6. **Strength**: beams, bolts, bearing seats, teeth with a stated safety factor; loads come from the scenarios.
   Judge: closed formulas, scikit-fem.
7. **Assembly**: fits, screws that can be reached, order of steps, parts list.

First for the others: the frame of machine A's box and the housing of B, by the morning.

Facts: `plan/facts/boards.md`, section 4; `plan/facts/robots.md`, section 5.

State on 24 December: 1 to 7 are done, and the platforms: Windows, macOS and Linux on ARM build and try the program in
`.github/workflows/platform.yml`, and all write the same bytes but for the slashes of two paths, which 9479bbea repairs. A
machine has its links as solids (`body`), and `solids` writes them as one STEP file with a sheet for whoever builds it. The rows 8, 9, 28, 29, 33, 38, 40, 92, 94, 103,
106, 153, 163 and 179 of the blind reviews are done, and `check` turns every joint through its range (J027). Open: prices of links, bearings and screws, the stiffness of a whole arm, preload of bearings.
