# How to add a part

A part is a directory below `registry/`, or below `packages/` in a project of your own. What
may stand in it is described in docs/LANGUAGE.md, "Packages". This page says how to make one
that can be trusted.

    registry/<group>/<name>/
        package.nhl       pins, footprint, ratings, where to buy it, which document says so
        *.csv             a catalog: one row per orderable number
        *.c *.h           a model, if it does anything; a driver, if firmware talks to it
        test/             not part of the package: neither in the program nor in its hash
            nihilo.toml   a project like any other
            main.nhl      a device whose scenarios show what the datasheet promises
            main.c        its firmware, if it has a controller
            pins.csv      the pin table, read by somebody who has not seen package.nhl
            limits.csv    the limits, read by the same person
            wrong/*.nhl   devices with a mistake; the first line names the codes that find it

`nihilo parts "transistor volts>=60V amps>=20A"` tells whether the registry has one already.

## Step by step

1. **Get the maker's datasheet** and keep it outside of the repository. No datasheet, no part.
   A copy made by somebody else has a datasheet of its own; one that is sold under the number of
   the original is refused.
2. **Choose the package.** Parts with one pin table and one model are one package with a catalog.
   Limits, currents and the height may differ from row to row: name the column where the number
   would stand (docs/LANGUAGE.md, "Parameters and catalogs").
   Other pins or another behaviour: another package.
3. **Write the pins** from the datasheet's table, with their limits. The name is the one in the
   datasheet, the pad number too. Mind drawings that show the part from below.
4. **Draw the footprint** from the maker's land pattern, or from the drawing of the case. Never
   copy one from KiCad, EasyEDA, SnapMagic or Ultra Librarian: their licences do not allow it.
5. **Write the model** if a circuit relies on what the part does, or if something goes wrong when
   it is used wrongly. What it leaves out is said in the package.
6. **Say where to buy it**, with the price and the day on which it was read.
7. **Have pins and limits read again** by somebody who gets the datasheet and nothing else. Their tables are
   `test/pins.csv` and `test/limits.csv`. If the two disagree, the document decides, not the majority.
8. **Write the tests**: an example that the datasheet works out, its limits, and one mistake that a
   beginner makes.

A number that no document gives is an estimate. Say so where it stands, and why it is good enough.

## Trying it

    NIHILO_REGISTRY=registry nihilo -C registry/power/ap2112k/test sim    # while you write
    NIHILO_PACKAGES=power/ap2112k cargo test -p nihilo --test packages    # what is run for everybody

`NIHILO_REGISTRY` makes a finished program read the packages from the directory, so nothing has to
be built again. `NIHILO_PACKAGES` takes the packages whose path begins with one of its words,
separated by commas; without it every package has its turn. The test

- compiles and checks the device in `test/` and plays all its scenarios twice, `fast` and `exact`.
  It has to be free of errors, and at least one scenario has to expect something;
- compiles every device in `test/wrong/`, and if nothing speaks against it plays it, too. Exactly
  the errors and warnings named in the first line have to be found, no more and no less;
- compares `pins.csv` with the package: pads, names and kinds. A part needs one if it has
  more than two pads, or two that are not alike, as a diode has;
- compares `limits.csv` with the package, number by number, if there is one. Different numbers are a
  mistake, and so is a number that only one of the two has. The packages in
  `crates/nihilo/tests/packages/open.txt` are older than that second rule: nothing is added to the
  list, and whoever fills the gaps of a package takes it out;
- refuses pads that run clockwise seen from above, a mark of pin 1 that lies beside another pad, and
  limits that contradict each other, such as a dissipation that the thermal resistance does not allow;
- refuses a part with a large land below its body that names `theta-ja` without `theta-jb`: how well the
  land hands the heat to the board decides how large the copper has to be. The packages in
  `crates/nihilo/tests/packages/tabs.txt` are older than that; that list, too, only gets shorter;
- asks of every `analog`, `passive` and `power-out` pin of a chip whether it may stay open: `required`,
  `optional`, or a `need` that names it. A compensation that was forgotten otherwise looks like a pin
  that is not used. Older packages stand in `crates/nihilo/tests/packages/pins.txt`, with the same rule;
- refuses a part without maker, number, price, day or datasheet, numbers that nobody can order, and
  files with the mark of a library that may not be passed on.

## A regulator: circuit elements only

`registry/power/ap2112k/test/main.nhl` puts the part between a laboratory supply and an electronic
load and turns their knobs:

```
use power/ap2112k
use world/bench-supply
use world/bench-load

device Ap2112k {
    net VIN 5V
    net VOUT 3.3V
    net GND ground
    reg: Ap2112k33
    reg.VIN -- VIN
    reg.EN -- VIN
    reg.GND -- GND
    reg.VOUT -- VOUT
    harness {
        supply: BenchSupply
        supply.P -- VIN
        supply.N -- GND
        VOUT -- load: BenchLoad -- GND
    }
}

scenario regulates for 100ms {
    at 20ms set load.amps 600mA over 1ms
    expect volts VOUT 3.2505V..3.3495V from 5ms
}
```

Its mistake, `test/wrong/no-enable.nhl`, begins with `// C001`: the enable input is left open.

## A family: diodes

`registry/diode/schottky` is one package with one row per order number. A word in the place of a
number is a column of the table, so each product has its own limits and its own model:

```
catalog "schottky.csv"
model { diode d A K is is n n rs rs cj cj bv bv }
rating { volts volts; amps amps; watts watts; junction junction }
```

A device takes `Schottky("SS34")`. Mind with diodes, and with other parts of several elements:

- `bv` lies above the voltage that the part may bear, by a fifth if the datasheet does not say how far,
  and is marked as an estimate. A model that breaks down right at its limit holds the voltage there, and nobody
  sees that it was exceeded.
- Two points of the forward curve, both the highest that the document allows, give `is` and `n`.
- `volts` and `amps` are judged at the first element of the `model`. Heat is judged for all of them together.
- Heat is an average over a second: a scenario with a pulse lasts one second, too.

## Footprints

Cases with rows of pads are written in one line, whose numbers are those of the land pattern:

```
footprint "LQFP-48" {
    quad 48 pitch 0.5mm span 8.5mm pad 1.2mm x 0.3mm
}
footprint "QFN-32" {
    quad 32 pitch 0.5mm span 4.9mm pad 0.75mm x 0.3mm
    thermal 33 3.45mm x 3.45mm vias
}
```

Pads that belong together, as those of a drain, are still told one by one. What hangs on a wire, a motor or a
battery, says `off-board`: it is ordered and simulated, but has no place on the board. The words are in
docs/LANGUAGE.md, "Packages".

## A sensor: a model in C and a driver

`registry/sensor/sht40` has a model that speaks its protocol bit by bit, and a driver in C that
runs on every controller. Its test is a device with a controller and a terminal; the firmware prints
what the driver reads, and the scenario sets the temperature of the air and expects the text.

## The pin table

```
pad,name,kind
1,SDA,open-drain
2,SCL,input
3,VDD,power-in
4,VSS,ground
```

The kinds are those of the language: `power-in power-out ground input output bidir open-drain
analog passive no-connect`. Names are compared without signs and case. A package with several parts
has the column `part` in front: `part,pad,name,kind`. Lines that begin with `#` are comments; the
first one names the document, its revision and the page.

## The table of limits

```
# LP5907, SNVS798Q, July 2025
part,what,pin,low,high,page
Lp590733,absolute,VIN,-0.3V,6V,4
Lp590733,operating,VIN,2.2V,5.5V,4
Lp590733,amps,,,250mA,4
Lp590733,theta-ja,,,193.4C/W,5
Lp590733,watts,,,,-
```

A limit ten times too large passes every test of a device that is right. So the numbers are read
twice, too, and compared. `what` is the word of the package. Of a pin: `absolute`, `over-supply`,
`operating`, `max`. Of the whole part, with `pin` left empty: `amps peak-amps volts watts theta-ja
junction ambient esd-hbm esd-contact`. An end that is empty has no limit; one with `-`
is an end that the document does not state although the package does. A line may name several
pins, `PA0 PA1`, or all that begin alike, `PA*`.

Each limit that the package states for the part needs its line. What the reader does not find in the
document stands there with both ends empty: that is no mistake, for the package may have derived the
number, but it has been looked for.

What all this finds has been tried: in a copy of every package two pins were exchanged, the footprint
mirrored and each limit multiplied by ten. It does not find a connector drawn from the wrong side, whose
contacts do not run around a case, nor an estimate that is wrong and marked as one. Look at a connector
in the preview, beside the real one. The two ends of a resistor may be exchanged without harm.

Of a thermal resistance the package takes the typical value where the document has two, and names the
other in a comment: the way of the heat is computed from it, and a part that cools worse than it does would be
a mistake of the calculation.

`part` is the name of the part, or a number of its catalog. Limits that are columns of a catalog are told by
number, of five products at least, or of all if there are fewer: the first, the last and some in between.

## Tools of the bench

| package | what it is |
|---|---|
| `world/bench-supply` | a source with the knob `volts`, 0 V to 30 V |
| `world/bench-source` | the same for signals, both ways, behind a resistance of its own |
| `world/adapter` | a power brick: gives up above its current, takes nothing back, and has a cable with inductance |
| `world/battery-pack` | a lithium battery of any size with leads; takes back what a motor returns |
| `world/bench-load` | draws `amps` from one end to the other |
| `world/terminal` | shows what firmware prints, sends text to it |
| `world/usb-host` | a USB-C port of a computer or a charger |

## Interfaces

A port joins pins to an interface, and its roles are named as the controller sees them. The table is
in docs/LANGUAGE.md: `spi` for chips on a board, `half` for servos on one wire, `can` between chip and
transceiver and `canbus` behind it, `bridge` between timer and gate driver, `phases` to the motor.
An SPI part has its select line in the port as `cs`; in a device it is wired with an `out` of its own.
