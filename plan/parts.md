# How to add parts (all part sessions)

Four sessions add what a robot is made of; `parts-base` builds the ground under them and writes
`docs/PARTS.md`, which takes the place of this page once it is there. Until then docs/LANGUAGE.md,
"Packages", and the packages in `registry/` are the pattern.

**Order of work.** First the parts of the demonstrators (marked A, B, C in the list), then whole families, then
single parts. Begin with what needs nothing new; the platform's words (catalog columns for ratings, `quad`,
tests beside packages, `spi`, `can` ..) arrive within hours, the elements of the solver later. The shared models
that others need come before the parts that only you need. Hand over every two hours whatever is green, ten
parts or thirty.

**A family is one package** with a catalog, not one package per number. A model is shared by
all that behave alike; what differs is a column.

**Where the numbers come from.** The maker's datasheet, revision and page named in the package. Fetch it
with an honest client, keep it outside of the repository. If the maker's page refuses, take the copy
that the distributor links. No datasheet, no part. Prices and stock: the list, or one page of the
distributor at a time. Nothing from EasyEDA, SnapMagic, Ultra Librarian; no text, drawing or SPICE model
of a datasheet.

**Two readers.** The pin table is read twice: once by you, once by a fresh agent (one at a time, several
parts per question) that gets the datasheet and nothing of your result; it writes `test/pins.csv`. If the
two disagree, the drawing decides, not the majority. KiCad's symbol is a third voice where there is one.
Mind drawings seen from below, and the same package with another pin-out.

**What a part must do in simulation**: what a circuit around it relies on, and what goes wrong when it is
used wrongly - start-up and its thresholds, currents asleep and awake, limits with a fault in plain words,
wrong order of supplies, bus protocol with its errors. Not: every register that no driver touches. What is
left out stands in the package.

**Tests**: a worked example of the datasheet, the limits, one mistake that a beginner makes. A part that
firmware talks to has a driver in C that any chip can use through `hal.h` and `hal_*.h`.

**Honesty**: `cpl` angles are `alike` or compared, never `seen`; an estimate is called one; a price has a date.

## What the first audit found (24 December, 16 of the first 54 parts drawn by lot)

Pins, order numbers and land patterns: no mistake. These were wrong, and are rules from now on:

1. **The placing angle belongs to the order number, not to the case.** The assembler draws the same SOT-23-5 in two
   ways and XH2 other than XH3. A connector whose holes fit both ways shows no misfit in the preview, and its contacts end
   up in reverse order. Nobody can work the angle out, so it stays without a mark until a person has seen it in the preview,
   and `alike` is only for what has been compared. Connectors and everything that fits in two ways get a `look-for`.
   **Do not fetch drawings of the assembler's library (EasyEDA, LCEDA) by any script**: its terms forbid it and its
   robots.txt shuts us out; see `facts/library.md`. The tool that was announced here will not come.
2. **Limits are entered twice, too.** Limits wrong by ten went through all the tests of all packages. The second reader
   who writes `pins.csv` also writes `test/limits.csv`, from the datasheet alone:

       # LP5907, SNVS798Q, July 2025
       part,what,pin,low,high,page
       Lp590733,absolute,VIN,-0.3V,6V,4
       Lp590733,operating,VIN,2.2V,5.5V,4
       Lp590733,amps,,,250mA,4
       Lp590733,theta-ja,,,193.4C/W,5

   `what` is a word of the language (`absolute operating max amps peak-amps volts watts theta-ja junction ambient
   esd-hbm`), `part` the name of the part or, in a catalog, an order number; of a long catalog the first, the last and
   three in between. The test of the packages compares them (`parts-base` adds that; write the files now). New
   packages bring it from now on, the others are completed before the parts marked `later` begin.
3. **One mistake must be caught for the limit that matters most**: `test/wrong/` holds a device some 10 % beyond it.
   For a connector that is the current of a contact.
4. **What the maker demands, the package demands.** A capacitor between two pins (charge pump, bootstrap) makes both
   pins `required`. A demand on kind, series resistance or largest value of a capacitor is written down (the
   words for `need` come from `parts-base`), or stands as a sentence in the package until then.
5. **A limit that follows the supply is written so**: `supply VIN` and `over-supply 0.3V`, not 6.3 V.
6. **`operating` of an input is the maker's range**, not output plus dropout: C024 looks after the headroom.
   A dropout read at no load is none at full load; if there is only a graph, read the graph.
7. **No sentence travels from package to package.** "Full load" is said where the load is full. A number is the one on
   the page named beside it; what is derived (watts from theta-ja) says so and names the board that the
   number holds for, or that the maker names none.
8. **Tests load the part as the datasheet asks**: at least the minimum load, the capacitors that the maker names.

Report at each delivery: how many parts are in the main line, which failed and why.
