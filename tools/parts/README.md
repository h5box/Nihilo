# From a table to a package: the work of one who takes over

docs/PACKAGES.md ("From a table to a package") says what the tables hold, docs/PARTS.md where numbers, prices and angles may come
from, `looked-up.md` what the items beyond the form mean. This is the order in which the work goes, and what waits.

## One part

1. **Is it there already?** Search its order number and its LCSC number in `registry/`: a part may be a row in the catalog of another
   package. The test `packages` says so as well, only later.
2. **The table.** `plan/reading/agreed/<family>/<NAME>/` is what two readers agree on, and nobody corrects it by hand. A cell that they left open is
   looked up in the same document and goes into `looked-up.csv`, a line each:

       family/NAME,table,which rows,column=value column=value,page,once

   `old->new` in place of a value replaces one, `+ item=delay` adds a row, `part=all->NUMBER` narrows a row to one number and
   `part=all->none` takes it away, `|` stands for a blank in a cell, and `once` says that one person alone has read it, which the package then says too.
   A row for `all` counts before one for a single number.
3. **The shop.** A table of your own, `number,maker,lcsc,cpl,basic,as_of,usd,supplier,mpn`. Only numbers that stand in it are tried if one of the part does.
   A price has the day on which it was read; without one the package is written and told as having none. Write `cpl` only if somebody has
   looked at the angle; the program marks its own as `guessed`.
4. **Write.**

       python3 tools/parts/parts.py check plan/reading/agreed/<family>/<NAME> --shop shop.csv
       python3 tools/parts/parts.py write plan/reading/agreed/<family>/<NAME> --to /somewhere/new --shop shop.csv

   Write beside the registry and copy what is good: the directory of the package to `registry/<group>/<name>`, its rows of `prices.csv` into
   `registry/prices.csv`, which is sorted by the number of LCSC and has the rest behind it.
5. **Read it against the document**: the pins, the land pattern with its first pad, the body (its long side has to lie along the long side of the pads of a case without legs: readers
   and drawings do not agree on what is across), the limits, each `assumes`. For the first part of a new family or a new model all of it,
   by hand.
6. **Try it** in a copy of its `test/`, with a program that is built already:

       NIHILO_REGISTRY=registry nihilo check
       NIHILO_REGISTRY=registry nihilo sim            # and with --exact
       # each of test/wrong/*.nhl in the place of main.nhl has to give the code of its first line

   A red one is no reason to widen a tolerance. Either the table is wrong, or the model does not fit the part, and then it waits.
7. **Before it is handed over**

       python3 tools/parts/test_parts.py
       python3 plan/reading/test_facts.py
       bash tools/locks.sh target/release/nihilo      # with NIHILO_REGISTRY: a changed model changes the locks of the examples
       cargo test --release --locked -p nihilo --test packages -- --skip devices_do
       NIHILO_PACKAGES=group/name,group/name cargo test --release --locked -p nihilo --test packages devices_do
       cargo test --release --locked -p nihilo-check --test rules

   and if `registry/model`, a motor driver or an encoder changed `-p nihilo-native --test krc --test moteus`; for what stands at a plug against static
   `-p nihilo-lab --lib packages_that_are_advised`.

## Another family, or another shape of an old one

A family is a file with `build` and `bench`, named in `FAMILIES` of `parts.py`; `stepper.py` is a short one. It needs an example with invented
numbers in `examples/` and a test in `test_parts.py` that says what it refuses. What a writer cannot do it refuses with `Missing` and the
reason: never a package that is nearly right. The bench compares the model with the table or a formula, not with the model.

## Whether a table is right: `witness.py`

Two readers may make the same mistake. `witness.py` looks whether each number stands on the page that the table names:

    python3 tools/parts/witness.py DIRECTORY_OF_DOCUMENTS [plan/reading/agreed/<family>/<NAME> ..]

Put the documents into one directory, under any name: they are found by the SHA-256 in `source.csv`, and a newer revision of a document is not
found, which is right, for its pages are others. It needs `pdftotext`. No document comes into this repository. Each line is a number that it did not see, with
its page and the other pages where it stands. Most are drawn, or computed by the reader; look at the page and decide. Lines with `strange` in
the place of the table need no document: numbers of one part that contradict each other, such as a least above its typical. Read those of a part before its
package is written. A wrong cell is corrected in `looked-up.csv` with `old->new` and its page.

## What waits

State of 1 January 2027: 1159 tables, of which the program writes 809 and refuses 350. `parts.py check plan/reading/agreed` prints the reason for each.

| tables | why they wait |
|---|---|
| 278 | no model for their pins or their way of working, or a number that the form wants and nobody has given |
| 54 | a cell on which the readers did not agree (`open`) |
| 18 | 17 of families that have no writer, `bus-sensor` (10), `angle-sensor` (5) and `pump` (2); AP2553, whose row in `looked-up.csv` fits nothing any more (its package is there) |

Of the 350 most are connectors (31), step-down converters (18), electronic fuses (14), motors, fans and cells (13 each), MOSFETs and linear regulators (12 each), load switches
and chargers (11 each). Shapes that several of them share, so that one piece of work brings more than one part:

- electronic fuses with more pins than input, output, enable and limit: NIS5420, TPS16412, TPS1663, TPS25984, TPS26600, TPS2662, TPS26636;
- linear regulators with a second supply, a soft start or a flag: TPS74401, TPS7A85, LM1085; switches such as LM73100, TPS27S100, TPS4H160-Q1;
- switches between two supplies with other pins: TPS2113A, TPS2121;
- converters with a network at COMP of which the document does not give both steepnesses: AP64350, AP64500, TPS61085; without a pin FB: TPS62743, TPS62802, TPS62840;
- protectors for five cells or more: BQ771815, BQ77905; chargers that also feed the device: BQ24072, BQ25185;
- Hall switches that drive their output both ways: DRV5011, DRV5012, SM351LT (`model/hall/sleeper.c` can do it, the writer does not know it yet);
- RS-485 that finds its direction by itself: MAX13487E, THVD1406. With `RE` high they do not hear themselves while they send, and what passes characters
  on in the simulator cannot keep them from it;
- brushless motors with three wires and no Hall sensors (AK10-9, AK60-6, AK80-9), gearmotors with an encoder on six wires (Pololu 25D, 37D, MICRO-HPCB-12V);
- connectors for the edge of a board whose row stands upright in the drawing (`first` is missing): 430450-6, S-PHDSS, SJ1-3523N, UJC-HP-3-SMT-TR, USB4085, USB4135, WAGO-2060. Look in the
  drawing which end contact 1 is when the opening looks down, and add `first` as `left` or `right`;
- cells without a resistance (INR18650-M35A, LS14500, US18650VTC6, CR2032) wait for another reading and are not estimated.

Of the 809 that it writes 81 are not in the registry:

| packages | why |
|---|---|
| 21 | another package has the number already, often one made by hand |
| 30 | red in their own test, or a shape that a land pattern cannot have yet, and not understood: `battery/bq25100`, `power/` `ap63300` `b0505s-2wr3` `b0505s-3wr2` `b0505xt-1wr3` `ib0505ls-1wr3` `its4141n` `lm5166` `mp2307` `tps22916` `tps25924`, `connector/` `10118194` `b-zr` `bm28b-20` `pj-102` `usb4105` (slots, rings), `diode/` `bas40-04` `pds5100` `pmeg10020elr` `rclamp0524p`, `switch/evqp7`, `transistor/` `fmmt617` `mjd44h11` and seven of Infineon |
| 30 | no price: most of the connectors, `battery/cn3065`, `crystal/7m-txc`, `diode/bzt52c`, `gate-driver/ucc27301a`, `power/ht7333-a`; or never tried: `connector/` `436500-4` `msd-1-a`, `motor-driver/drv8220`, `power/b0505s-1wr3` and the five connectors that were read last |
