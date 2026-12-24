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

Report at each delivery: how many parts are in the main line, which failed and why.
