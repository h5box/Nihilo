# How to add a part

A part is a directory below `registry/`, or below `packages/` in a project of your own. What
may stand in it is described in docs/PACKAGES.md. This page says how to make one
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
            wrong/*.nhl   devices with a mistake; the first line names the codes that find it, and in quotes words
                          that one of the findings says, as in `// S003 "average current"`

`nihilo parts "transistor volts>=60V amps>=20A"` tells whether the registry has one already.

## Step by step

1. **Get the maker's datasheet** and keep it outside of the repository. No datasheet, no part.
   A copy made by somebody else has a datasheet of its own; one that is sold under the number of
   the original is refused.
2. **Choose the package.** Parts with one pin table and one model are one package with a catalog.
   Limits, currents and the height may differ from row to row: name the column where the number
   would stand (docs/PACKAGES.md, "Parameters and catalogs").
   Other pins or another behaviour: another package.
3. **Write the pins** from the datasheet's table, with their limits. The name is the one in the
   datasheet, the pad number too. Mind drawings that show the part from below.
4. **Draw the footprint** from the maker's land pattern, or from the drawing of the case. Never
   copy one from KiCad, EasyEDA, SnapMagic or Ultra Librarian: their licences do not allow it.
5. **Write the model** if a circuit relies on what the part does, or if something goes wrong when
   it is used wrongly. What it leaves out is said in the package.
6. **Say where to buy it**, in the package, and what it costs with the day on which it was read, in `registry/prices.csv`.
7. **Have pins and limits read again** by somebody who gets the datasheet and nothing else. Their tables are
   `test/pins.csv` and `test/limits.csv`. If the two disagree, the document decides, not the majority.
8. **Write the tests**: an example that the datasheet works out, its limits, and one mistake that a
   beginner makes.

A number that no document gives is an estimate. Say so where it stands, and why it is good enough.

## What parts cost

Prices change from day to day, and a part does not. In the package each new price would be another hash in `nihilo.lock`, so those of the
registry stand beside the packages, in `registry/prices.csv`:

    lcsc,maker,mpn,as_of,usd,note
    C5248080,HS,HS96L03W2C03,2026-12-23,1:2.2312 10:1.831 30:1.6176 70:1.4241 490:1.3331 980:1.2967,
    ,Feetech,STS3215-C018,2026-12-24,1:29.1,"27.25 EUR, at 1.0678 USD of the European Central Bank on 23 December"

`usd` is the price of one piece from so many pieces on, and `as_of` the day on which somebody read it; `report.json` and the order name it.
A part with a number at LCSC is looked up by that, every other one by maker and order number as the package writes them; `note` is for
people. A number stands there once.

A project may have such a table too, `packages/prices.csv`, for its own parts or with a later price for one of ours: its rows count
before those of the registry. A `price` in a package, or a column `usd` of its catalog, counts before both, which is enough for a part that
only one project has.

Of the rows of a catalog that fit a request the cheapest stands first, for the first is taken. When another becomes cheaper the order stays:
a device that is built again shall have the same part.

## Where the numbers may come from

The registry is public, so what stands in it has to be free to pass on. Numbers and formulas are facts; drawings, texts,
footprints and models are works of somebody. These are readings of the licences and terms by an engineer in December 2026, not by a lawyer.

| source | what is taken | what is not |
|---|---|---|
| the maker's datasheet | numbers, read and typed in | its text, drawings and tables |
| SPICE models of makers | nothing: a model of ours is fitted to the curves of the datasheet | TI's notice allows no reproduction |
| pages of a distributor | part number, case, price with its date, one page at a time | what its robots.txt excludes: ask for `robots.txt` before a program reads a page, and take a refusal for an answer |
| the assembler's part list | number, price and class, from the copies that the community publishes, for the rows that are used | the list as a whole |
| IPC-7351 | the formula for land patterns with its goals for toe, heel and side | the text of the standard |
| KiCad's libraries | a second opinion in a test on your machine | the files: CC-BY-SA 4.0, whose exception holds for designs and not for collections |
| EasyEDA, LCEDA, SnapMagic, Ultra Librarian | nothing | their terms forbid programs that read, or passing on; the test of the packages refuses their marks |

The angle in `cpl` belongs to the order number, not to the case: the assembler draws the same case in more than one way, and nobody
can work it out. A new part has no word behind its angle. `seen` is written after a person has looked at that number in the
assembler's preview, `alike` after a comparison with one that was seen.

## What the check wants to know

Some mistakes are found only if the package says what the circuit has to do:

- both ends of a capacitor that hangs between two pins, of a charge pump or of a driver for an upper transistor:
  `need decoupling BST to SW 100nF`. On ground it does nothing. A test asks for this at pins with such names;
- `standoff` of a clamp, the highest voltage at which it does nothing: C020 compares it with the full battery;
- `gate` in the rating of a field-effect transistor, how far it may stand from its source: S003 compares it with every step
  of a run; `base` in that of a bipolar one is the same for its base, pulled backwards against the emitter (the limits
  file has both as `gate`);
- `operating 3V..4.2V per cells` at the plus of a battery, so that a full one is known;
- `required` or `optional` at a pin whose name does not tell;
- `draws` at a supply pin: without it a regulator in front can only be warned about in a note.

## What audits have found

Sixteen of the first 54 packages, drawn by lot, were read again beside their documents. Pins, numbers and land patterns were
right. What was wrong, or nearly:

- **Limits, by a factor of ten.** All tests of all packages passed with them: hence `limits.csv`, and a device in `test/wrong/`
  some 10 % beyond the limit that matters most. Of a connector that is the current of a contact.
- **The same case with other pins**, SOT-23 above all. The pin table belongs to the part.
- **The case as the supplier names it.** One part with a thermal pad is listed as `SO-8`, its brother as `SOIC-8-EP`; flash memories
  in SOIC-8 are wider than EEPROMs. Body, pitch and span come from the maker's drawing.
- **A copy under the number of the original.** Compare maker and number with the page of the shop.
- **A limit that follows the supply** is written so, `over-supply 0.3V`, not as the 6.3 V that it is at 6 V.
- **`operating` of an input** is the maker's range, not the output and the dropout; C024 looks after the headroom. A dropout read
  without a load is none at full load.
- **A sentence that travelled** from one package to the next and is not true there.
- **A test with less than the least load** or without the capacitors that the maker asks for.
- 28 December 2026, whether a package lists a part that is not the first of its document and gives it the numbers of the first. Three did:
  THVD1450 beside the THVD1410, the THVD1410 beside the THVD1450, and SN65HVD231 beside the SN65HVD230. The 418 packages that can be written
  from the tables were written again, and nothing else of that kind was in them; of 155 catalogs no two rows have the same numbers but where
  only the packing, the leads or the shaft differ. Not looked at: the packages written by hand of which there is no table, beyond their catalogs.
- 28 December 2026, the numbers of models that no table of limits holds, of packages written by hand, those of released boards first. Fifty so far,
  each with the pages in the last lines of its `test/limits.csv` or `test/pins.csv`. Six numbers were off, none of them by enough to turn a verdict:
  the capacitance of the SMF5.0A, the current and the output resistance of the LMV331, the voltage between the wires of the THVD1450, the
  BSS138 at a gate of 2.75 V, and what the AP2112K lets into a short. Two more were right when they
  were read and are not any more: Texas Instruments has given the TPS563201 and the INA226 new editions with other currents, and both kinds may be on the shelf. One was wrong in what it does: the TPS3823 took either edge at WDI for a sign
  of life, where only one down counts, and came out of a reset during which it was fed, which the real one does not. The servo STS3215, whose numbers are a published fit, and the sounder were not looked at. In packages of many parts only the ones named there were read.

## What is not there

These stood on the list that the library began with, and are not in it. Where the table gives no reason none is on record: the
time went to other parts. "Rare" had fewer than 1000 pieces in stock at the
assembler on 21 December 2026.

| kind | missing | instead |
|---|---|---|
| resistors, capacitors | sizes 0402 and 0805 of resistors, 0402 and 1210 of capacitors, all of tantalum | 0603, 0805, 1206; `capacitor/`, `passive/electrolytic`, `passive/hybrid` |
| inductors | signal inductors, SWPA4030, SWPA6045, SWPA252012, the choke DLW21SN for USB | `inductor/fnr`, `inductor/fxl0630`, `inductor/act45b`, `inductor/dlw21sn` |
| protection | SMCJ58A, PRTR5V0U2X, a 1206 fuse for 1.1 A | `diode/tvs`, `diode/usblc6-2sc6`, `fuse/ptc-1210`, `fuse/ptc-1206` |
| light, trimmers | SK6812MINI-E, a green lamp in 0805, trimmer 3362P | `led/ws2812b`, `led/indicator`; none for the trimmer |
| isolation | 6N137S, ISO7741, ISO1050 (rare) | `isolator/ltv817s` for slow signals, `isolator/6n137m` for a fast one, `isolator/adum1201` for one each way, `isolator/iso1540` for I2C, `isolator/iso1042` for CAN |
| USB to serial | CH340C, CH340N, CP2102N, FT232RL | `comms/usb-serial`, a controller with USB of its own |
| supplies | TPS61088, MP2315, the adjustable AMS1117 | `power/tps55288`; `power/lmr33630`, `power/tps54202`; `power/lm317` |
| climate, light | AHT20, HDC1080 (rare), LPS22HH, SCD41 (rare), SGP41, VEML6040, LM75B | `sensor/sht40`, `sensor/shtc3`, `sensor/bmp388`, `sensor/scd40`, `sensor/sgp40`, `sensor/tmp112`; none for colours |
| distance | VL53L0X, VL53L1X, VL53L4CD, VL53L5CX: each needs a model of its own, and whether ST publishes all registers for it was not found out | `sensor/distance` on a cable, by sound to 4 m or by light to 80 cm; `sensor/reflective` for some millimetres |
| sound, touch | ES8311, ES7210 and any other codec, NS4168, MSM261DDB020, DRV2605L, the 3.5 mm socket PJ-320A | `amplifier/max98357a`, `sensor/ics43434`, `analog/pcm5100a` |
| radio, network | SX1262 and CC1101 as bare chips, nRF24L01+, PN532 (rare), MFRC522, L76K, EC800M, LAN8720A, LAN9252 | `radio/ra-01sh`, `radio/atgm336h`, `radio/esp-at`, `comms/w5500`; none for NFC and mobile networks |
| heaters | any: the datasheet of a pad of 5 V by SparkFun could not be read, and the page of the shop names neither tolerance nor highest temperature | a part of your own, with what your supplier states |
| plugs | XT60H-M, Micro-Fit 3.0 | `connector/amass` |
| motors, position | MP6540H (rare), TMC2226, MCF8316A (rare), TMC4671 (rare), TLE5012B, MA702, QMC6309, SS49E, ITR9606, BNO085 (rare) | `motor-driver/three-phase`, `motor-driver/trinamic`, `encoder/magnetic`, `sensor/magnetometer`, `sensor/hall`, `imu/bno055` |

## Trying it

    NIHILO_REGISTRY=registry nihilo -C registry/power/ap2112k/test sim    # while you write
    NIHILO_PACKAGES=power/ap2112k cargo test -p nihilo --test packages    # what is run for everybody

`NIHILO_REGISTRY` makes a finished program read the packages from the directory, so nothing has to
be built again. `NIHILO_PACKAGES` takes the packages that its words name, separated by commas and
in this order, or all whose path begins with a word that names none, such as `power/`; without it
every package has its turn. At its end the test says which ones took longer than 20 seconds. It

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
- puts every footprint alone on a board and measures it by the rules of the factory: pads, holes, the web of the
  solder mask, and 0.15 mm between the dot at pin 1 and the nearest pad;
- will ask of every `analog`, `passive` and `power-out` pin of a chip whether it may stay open: `required`,
  `optional`, or a `need` that names it. A compensation that was forgotten otherwise looks like a pin
  that is not used. Write it now; the test is still switched off (`-- --ignored` runs it), and older packages
  stand in `crates/nihilo/tests/packages/pins.txt`;
- refuses a part without maker, number, price, day or datasheet, a row of prices that no part has, numbers that nobody can order, and
  files with the mark of a library that may not be passed on.

## One whole package

`registry/display/oled-096/package.nhl`, as it stands there: a module with pins to solder, where to buy it and
its pin header, the footprint and the body that the enclosure is built around.

```
package "1.0.0"
brief "Small graphic display"
use passive

part Oled096 {
    class display
    screen 128 x 64
    brief "0.96 inch OLED module, 128 x 64, SSD1315 (SSD1306 compatible), I2C"
    pin 1 GND ground
    // The module maker prints 3.3 V as the limit; the controller on it works up
    // to 3.5 V and survives 4 V.
    pin 2 VCC power-in draws 32.3mA operating 3V..3.35V absolute -0.3V..4V  // draws: p10, display wholly on, internal charge pump
    // What the inputs bear is said of the SSD1306, with which the controller is compatible: revision 1.1, table 11-1, page 47.
    pin 3 SCL input supply VCC vih 0.8 vil 0.2 absolute -0.3V.. over-supply 0.3V
    // The maker guarantees a low level at 100 uA only. 300 ohm is an assumption
    // that still gives a valid low against the module's own pull-up.
    pin 4 SDA open-drain supply VCC vih 0.8 vil 0.2 absolute -0.3V.. over-supply 0.3V drive 300ohm
    port i2c I2C { sda SDA; scl SCL; address 0x3c; max 400kHz; pull-up 4.7k }
    rating { ambient -40C..70C }
    model {
        resistor pull_scl SCL VCC ohms 4.7k
        resistor pull_sda SDA VCC ohms 4.7k
    }
    stimulus ssd1306 0 0..1 bench 0..1 "1: fitted with the older controller; it counts from the next power-up"
    behavior "ssd1306.c" { symbol ssd1306; supply VCC on 1.6V off 1.5V }
    driver "oled.c" "oled.h"
    source {
        maker "HS"; mpn "HS96L03W2C03"; lcsc "C5248080"
        // Its polariser would not survive the oven.
        by-hand; fitting "The short ends of the pin header go through the module."
        datasheet "https://datasheet.lcsc.com/datasheet/pdf/4cfb1fe29ff7e4fbff30eb4e2a452c3a.pdf"
    }
    accessory "pin header 1x4, 2.54 mm" {
        maker "XFCN"; mpn "PZ254V-11-04P"; lcsc "C2691448"
        by-hand
        datasheet "https://datasheet.lcsc.com/datasheet/pdf/3b85a1cdf6ed945f2e278f00c1e42442.pdf"
    }
    footprint "OLED-0.96-4P" {
        pad 1 tht rect 1.7mm x 1.7mm at -3.81mm 12.46mm drill 1.1mm
        pad 2 tht circle 1.7mm x 1.7mm at -1.27mm 12.46mm drill 1.1mm
        pad 3 tht circle 1.7mm x 1.7mm at 1.27mm 12.46mm drill 1.1mm
        pad 4 tht circle 1.7mm x 1.7mm at 3.81mm 12.46mm drill 1.1mm
        hole 2.5mm at -11.65mm 11.9mm
        hole 2.5mm at 11.65mm 11.9mm
        hole 2.5mm at -11.65mm -11.9mm
        hole 2.5mm at 11.65mm -11.9mm
        // Only the header stands on the board. Low parts fit under the module.
        courtyard 10.7mm x 3mm at 0mm 12.46mm
        pin1 -5.4mm 12.46mm
    }
    // From the parts on its back, 1.5 mm above the board, to the tips of the pins.
    body 27.3mm x 27.8mm x 4mm at 0mm 0mm 1.5mm leads 4.1mm color "#0c1a2e"
    opening window 22.74mm x 11.86mm at 0mm 2.1mm 5.1mm
}
```

Beside it in `test/` lie a device with its firmware, `pins.csv` and `limits.csv`:

```
pad,name,kind
1,GND,ground
2,VCC,power-in
3,SCL,input
4,SDA,open-drain
```

```
part,what,pin,low,high,page
Oled096,absolute,VCC,,,-
Oled096,ambient,,-40C,70C,6
```

A `-` in place of the page says that the document names no such number, and a comment above it why the package
has one all the same.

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
- `volts`, `amps` and `peak-amps` are judged at the first element of the `model`, and at every other of its kind that stands between
  pins, where the part is a transistor, diode, LED, switch or relay. So a `load` for what the part takes itself comes last, also in a part with a
  model in C: the sums for the copper of a board follow the first element from pin to pin. Heat is judged for all of them together.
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
docs/PACKAGES.md. Cells with their price and weight are in `battery/cells`, what they lie in is
`battery/holder-18650`, `battery/coin-holder`, `battery/aa-holder` and `battery/aaa-holder`.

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
junction ambient esd-hbm esd-contact esd-bus standoff gate`. An end that is empty has no limit; one with `-`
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
